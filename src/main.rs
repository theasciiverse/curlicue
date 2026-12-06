//! Curlicue: lines that never stop, two keys each, last one curling wins.

mod ai;
mod app;
mod audio;
mod curve;
mod input;
mod lan;
mod net;
mod proto;
mod store;
mod ui;

use app::{App, Start, Steering};
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags};
use ratatui::crossterm::{execute, terminal};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

const FRAME: Duration = Duration::from_millis(16);
const SNAPSHOT_EVERY: Duration = Duration::from_secs(1);

const HELP: &str = "curlicue [options]

Two to six lines that never stop, two keys each, at one keyboard, with
gamepads, against computer players, or over the local network. Touch a
wall or a line and you are out; the last one curling takes the round.
In the game, ? shows how to play.

  --play            straight into a match with the last setup
  --demo            watch six computer players (any key ends it)
  --host            host a game (players on your network find it)
  --join            look for games on the local network
  --join TICKET     join a host by its invite ticket
  --hold            steer by holding keys (when the terminal reports
                    key releases; found out by itself otherwise)
  --tap             steer by taps: tap to curl, tap the other way to
                    straighten
  --seed N          start the random numbers from N
  --mute            no sound
  --version

Settings and the session log are in $XDG_STATE_HOME/curlicue
(~/.local/state/curlicue); log level from CURLICUE_LOG (default info).";

/// Session log in the state folder; the terminal is the game's.
fn init_logging() -> Option<PathBuf> {
    let path = store::state_dir()?.join("session.log");
    let file = std::fs::File::create(&path).ok()?;
    env_logger::Builder::new()
        .filter_level(log::LevelFilter::Info)
        .parse_env("CURLICUE_LOG")
        .target(env_logger::Target::Pipe(Box::new(file)))
        .format(|buf, rec| writeln!(buf, "{} {:<5} {}", buf.timestamp_millis(), rec.level(), rec.args()))
        .init();
    Some(path)
}

struct Args {
    start: Start,
    mute: bool,
    ticket: Option<String>,
    seed: Option<u64>,
    steering: Option<Steering>,
}

fn parse_args() -> Result<Option<Args>, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut a = Args { start: Start::Title, mute: false, ticket: None, seed: None, steering: None };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(None);
            }
            "--version" => {
                println!("{}", app::version_string());
                return Ok(None);
            }
            "--play" => a.start = Start::Play,
            "--demo" => a.start = Start::Demo,
            "--host" => a.start = Start::Host,
            "--mute" => a.mute = true,
            "--hold" => a.steering = Some(Steering::Hold),
            "--tap" => a.steering = Some(Steering::Tap),
            "--join" => match args.get(i + 1).filter(|v| !v.starts_with("--")) {
                Some(t) => {
                    net::decode_ticket(t)?;
                    a.ticket = Some(t.clone());
                    a.start = Start::Join;
                    i += 1;
                }
                None => a.start = Start::Browse,
            },
            "--seed" => {
                let v = args.get(i + 1).ok_or("--seed needs a number")?;
                a.seed = Some(v.parse().map_err(|_| format!("--seed {v}: not a number"))?);
                i += 1;
            }
            other => return Err(format!("unknown option {other} (try --help)")),
        }
        i += 1;
    }
    Ok(Some(a))
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("curlicue: {e}");
            return ExitCode::from(2);
        }
    };
    let log_path = init_logging();
    log::info!("{} starting", app::version_string());
    // open audio before the alternate screen, so any ALSA chatter lands above it
    let audio = audio::Audio::new(args.mute);
    log::info!("audio available {} muted {}", audio.available(), audio.muted);
    let seed = args.seed.unwrap_or_else(|| SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1));
    let mut input = input::Input::new();
    input.open_pad();
    let mut term = ratatui::init();
    // Key releases make held keys steer. Windows consoles always report
    // them; elsewhere the kitty keyboard protocol does, where the terminal
    // speaks it.
    let enhanced = terminal::supports_keyboard_enhancement().unwrap_or(false);
    if enhanced {
        let _ = execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_EVENT_TYPES)
        );
    }
    let releases = enhanced || cfg!(windows);
    log::info!("keyboard enhancement {enhanced}, key releases expected {releases}");
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let mut app = App::new(args.start, audio, args.ticket, seed, args.steering, releases);
    app.pad_count = input.pad_names.len();
    let result = run(&mut term, &mut app, &mut input);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    if enhanced {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
    ratatui::restore();
    app.save_settings();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log::error!("{e}");
            eprintln!("curlicue: {e}");
            if let Some(p) = log_path {
                eprintln!("session log: {}", p.display());
            }
            ExitCode::FAILURE
        }
    }
}

fn run(terminal: &mut ratatui::DefaultTerminal, app: &mut App, input: &mut input::Input) -> io::Result<()> {
    let mut snapshot = Instant::now();
    let mut evs = Vec::new();
    loop {
        let start = Instant::now();
        input.poll_pad(&mut evs);
        while event::poll(Duration::ZERO)? {
            if let Some(e) = input.from_terminal(event::read()?) {
                evs.push(e);
            }
        }
        for e in evs.drain(..) {
            app.on_event(e);
        }
        app.tick();
        if app.exit {
            log::info!("quit");
            return Ok(());
        }
        terminal.draw(|f| ui::draw(f, app))?;
        if snapshot.elapsed() >= SNAPSHOT_EVERY {
            snapshot = Instant::now();
            log::debug!("snapshot {}", app.snapshot());
        }
        let spent = start.elapsed();
        if spent < FRAME {
            let _ = event::poll(FRAME - spent)?;
        }
    }
}
