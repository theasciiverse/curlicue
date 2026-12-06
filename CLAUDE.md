# Curlicue

Our own one-keyboard party game, after the 1995 classic where every
player steers a line that never stops (its name is never used here):
two keys each, trails with gaps, touch any line or wall and you are out,
everyone still alive scores, last line takes the round, first to the
target two clear wins. Rust + Ratatui, MIT, repo theasciiverse/curlicue
(created private; going public is David's step). Job 5 ("A one-keyboard
party game", job 19 of 2026-11-16) of `~/code/ASSIGNMENTS-2026-12-06-backlog.md`.

**Name:** Curlicue (id `curlicue`) is a working name chosen by Claude on
2026-12-06; David has the last word. Checked: a web search found no game
called Curlicue (the nearest is Curlicor, a Processing toy that draws
curlicue fractals). Not checked: Steam, itch.io, trademark registers.

## Status

- 2026-12-06: 0.1.0 built in one session on rover. 2 to 6 lines at one
  keyboard (default pairs ← →, X C, O P, B N, R T, K L, chosen to stay
  put on QWERTY, QWERTZ and AZERTY; rebindable), gamepads (one line
  each, A joins on the setup screen), computer players (easy, normal,
  hard), nine power-ups as an option, target score (auto: ten a rival,
  win by two), pace, LAN and ticket play over iroh, sound, demo.
  Played by the demo and a LAN smoke test in tmux; not yet played by a
  person.

## Steering: hold or tap

A line must turn while its key is held, which needs key releases.
`main.rs` pushes the kitty keyboard protocol (REPORT_EVENT_TYPES) when
the terminal supports it; Windows consoles report releases anyway. Where
neither holds (plain xterm, tmux, GNOME Terminal), steering falls back
to taps: tap left curls left until a tap right straightens it
(`app::tap`). Auto mode switches to holding the first time a release
arrives. `--hold` / `--tap` and the setup row override it.

## Layout

- `src/curve.rs`: the rules: a dot grid (2x4 dots a cell), fixed 60 Hz
  ticks, lines as 4-connected dot runs (no diagonal slipping through),
  pen up and down for gaps (about 5 dots), crash scoring, power-ups
  (`Item`, `Fx`), wrap, wipe, `auto_target`, `match_winner`.
- `src/ai.rs`: plans (straight, or a turn held for some ticks then
  straight), each run ahead on the grid with other heads' paths as
  walls; longest life, then most room, then power-up taste. Levels
  differ in look-ahead and how often they replan; easy dithers.
- `src/app.rs`: screens, seats (`Kind`), key handling (held set and
  taps), the match loop (fixed step), the network glue.
- `src/ui.rs`: drawing: Braille field, heads bright, power-up tiles,
  countdown arrows and key labels, the panel, title spiral (a clothoid).
- `src/net.rs`, `src/lan.rs`: from Grid Prix (iroh, LAN beacon on UDP
  31463, tickets prefixed `curlicue`). `src/proto.rs`: the host sends a
  `Round` at each new round and a `Frame` 30 times a second (heads,
  dots drawn since the last frame, power-ups, events); a guest sends
  `Steer` when its steering changes. A guest who leaves mid-match is
  replaced by a normal computer player.
- `src/store.rs`: `$XDG_STATE_HOME/curlicue` (settings.txt,
  session.log); `None` under `cfg(test)`.
- `src/audio.rs`: rodio, all sound synthesised; never opened in tests.

## Rules for this repo

House rules in `~/code/asciiverse-CLAUDE.md` and `~/code/games-CLAUDE.md`:
no em or en dashes anywhere; commit as `David <sandquist@gmail.com>` with
the Co-Authored-By line; builds and tests under `systemd-run --user
--scope -p MemoryMax=4G`; sound off in tests; 0.x.0 until done.

## Release

`.github/workflows/release.yml` (Rust 1.93.1, Linux gnu x86_64 and
aarch64, macOS on macos-15 and macos-15-intel, Windows x86_64 and
aarch64). Default branch `asciiverse`. Preview: `asciiverse/record-preview.sh`.
Catalog drafts: `asciiverse/curlicue.toml` and `.md`, copied to
`hub/catalog/`.

## Next

- Play-testing by people: speed, turn radius, gap size and rate, AI
  strength per level (normal still runs into its own line now and then).
- Several guests at one remote keyboard (a guest steers one line now).
- Field size for LAN games: the host's terminal decides it; a guest
  with a smaller window sees it clipped.
