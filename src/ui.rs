//! Drawing. The field is Braille, two dots across and four down to a
//! character, each line in its own colour and each head a bright dot.
//! Power-ups are single letters on a coloured tile: green ones help whoever
//! takes them, red ones trouble everyone else, blue ones change the field.
//! The panel on the right keeps the score.

use crate::app::{App, COLOR_NAMES, Kind, Overlay, PACES, PANEL, Role, SETUP_ROWS, SLOTS, Screen, Steering, TITLE_ITEMS, key_name};
use crate::curve::{Fx, Game, Item, Phase, Who, auto_target};
use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

pub const INK: [(u8, u8, u8); SLOTS] = [(240, 76, 66), (96, 222, 92), (84, 150, 255), (246, 214, 64), (246, 122, 214), (72, 222, 226)];
const BG: Color = Color::Rgb(12, 14, 22);
const FIELD_BG: Color = Color::Rgb(8, 9, 15);
const EDGE: Color = Color::Rgb(70, 78, 104);
const TEXT: Color = Color::Rgb(214, 218, 228);
const DIM: Color = Color::Rgb(124, 130, 150);
const ACCENT: Color = Color::Rgb(250, 196, 80);

pub fn ink(i: u8) -> Color {
    let (r, g, b) = INK[i as usize % SLOTS];
    Color::Rgb(r, g, b)
}

fn bright(i: u8) -> Color {
    let (r, g, b) = INK[i as usize % SLOTS];
    let up = |v: u8| (v as u16 + (255 - v as u16) * 6 / 10) as u8;
    Color::Rgb(up(r), up(g), up(b))
}

fn faded(i: u8, k: f32) -> Color {
    let (r, g, b) = INK[i as usize % SLOTS];
    let m = |v: u8, base: u8| (v as f32 * k + base as f32 * (1.0 - k)) as u8;
    Color::Rgb(m(r, 8), m(g, 9), m(b, 15))
}

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.term = (area.width, area.height);
    f.render_widget(Block::default().style(Style::default().bg(BG).fg(TEXT)), area);
    if area.width < 60 || area.height < 16 {
        let t = Paragraph::new(format!("Curlicue needs a window of 80x24 or more (this one is {}x{}).", area.width, area.height)).wrap(Wrap { trim: true });
        f.render_widget(t, area);
        return;
    }
    match app.screen {
        Screen::Title => draw_title(f, app, area),
        Screen::Setup => draw_setup(f, app, area),
        Screen::Browse => draw_browse(f, app, area),
        Screen::Lobby => draw_lobby(f, app, area),
        Screen::Play | Screen::Results => draw_play(f, app, area),
    }
    match app.overlay {
        Overlay::Help => draw_help(f, area),
        Overlay::Menu => draw_menu(f, app, area),
        Overlay::None => {}
    }
}

fn center(f: &mut Frame, area: Rect, y: u16, line: Line) {
    if y >= area.y + area.height {
        return;
    }
    let w = (line.width() as u16).min(area.width);
    f.render_widget(Paragraph::new(line), Rect::new(area.x + (area.width - w) / 2, y, w, 1));
}

fn status(f: &mut Frame, app: &App, area: Rect) {
    if app.msg.is_empty() {
        return;
    }
    let r = Rect::new(area.x + 1, area.y + area.height - 2, area.width.saturating_sub(2), 2);
    f.render_widget(Paragraph::new(app.msg.as_str()).style(Style::default().fg(ACCENT)).wrap(Wrap { trim: true }), r);
}

/// Sets one Braille dot in a buffer cell, keeping the dots already there.
fn dot(buf: &mut Buffer, x: u16, y: u16, sub: (u16, u16), color: Color) {
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let Some(cell) = buf.cell_mut((x, y)) else { return };
    let cur = cell.symbol().chars().next().map(|c| c as u32).filter(|c| (0x2800..=0x28FF).contains(c)).map(|c| c - 0x2800).unwrap_or(0);
    let bits = cur | BITS[sub.0 as usize][sub.1 as usize];
    cell.set_char(char::from_u32(0x2800 + bits).unwrap_or(' '));
    cell.set_fg(color);
}

// ---- the title ----

const FONT: [(char, [&str; 5]); 6] = [
    ('C', [" ###", "#   ", "#   ", "#   ", " ###"]),
    ('U', ["#  #", "#  #", "#  #", "#  #", " ## "]),
    ('R', ["### ", "#  #", "### ", "# # ", "#  #"]),
    ('L', ["#   ", "#   ", "#   ", "#   ", "####"]),
    ('I', ["###", " # ", " # ", " # ", "###"]),
    ('E', ["####", "#   ", "### ", "#   ", "####"]),
];

/// The name in big letters, each letter in the next line's colour.
fn logo(buf: &mut Buffer, area: Rect, top: u16) {
    let word = "CURLICUE";
    let glyphs: Vec<&[&str; 5]> = word.chars().filter_map(|c| FONT.iter().find(|(k, _)| *k == c).map(|(_, g)| g)).collect();
    let width: u16 = glyphs.iter().map(|g| g[0].len() as u16 * 2 + 2).sum::<u16>() - 2;
    let mut x = area.x + area.width.saturating_sub(width) / 2;
    for (k, g) in glyphs.iter().enumerate() {
        let color = ink(k as u8 % SLOTS as u8);
        for (row, line) in g.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch == '#' {
                    for dx in 0..2 {
                        if let Some(c) = buf.cell_mut((x + col as u16 * 2 + dx, top + row as u16)) {
                            c.set_char('█').set_fg(color);
                        }
                    }
                }
            }
        }
        x += g[0].len() as u16 * 2 + 2;
    }
}

/// A clothoid, the curve a line draws when it turns ever tighter: it
/// grows from the middle out to both curls, in every line's colour.
fn spiral(buf: &mut Buffer, area: Rect, t: f32, mid_row: u16) {
    let (w, h) = (area.width as f32 * 2.0, area.height as f32 * 4.0);
    let scale = (w / 52.0).max(1.0);
    let steps = ((t * 260.0) as usize).min(800);
    let (cx, cy) = (w * 0.5, (mid_row - area.y) as f32 * 4.0 + 2.0);
    let (rc, rs) = ((-0.785f32).cos(), (-0.785f32).sin());
    let (mut x, mut y) = (0.0f32, 0.0f32);
    for n in 0..steps {
        let ang = 0.0006 * (n * n) as f32;
        let (dx, dy) = (ang.cos(), ang.sin());
        x += (dx * rc - dy * rs) * scale * 0.5;
        y += (dx * rs + dy * rc) * scale * 0.5;
        let k = ((n / 70) % SLOTS) as u8;
        for (px, py) in [(cx + x, cy + y), (cx - x, cy - y)] {
            if px < 0.0 || py < 0.0 || px >= w || py >= h {
                continue;
            }
            let (ux, uy) = (px as u16, py as u16);
            dot(buf, area.x + ux / 2, area.y + uy / 4, (ux % 2, uy % 4), faded(k, 0.45));
        }
    }
}

fn draw_title(f: &mut Frame, app: &App, area: Rect) {
    let top = area.y + area.height.saturating_sub(18) / 2;
    spiral(f.buffer_mut(), area, app.title_t, top + 13);
    logo(f.buffer_mut(), area, top);
    center(f, area, top + 6, Line::styled("Two keys each. Never stop. Don't touch the lines.", Style::default().fg(DIM)));
    for (i, it) in TITLE_ITEMS.iter().enumerate() {
        let st = if i == app.title_sel { Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD) } else { Style::default().fg(TEXT).bg(BG) };
        center(f, area, top + 8 + i as u16, Line::styled(format!("  {it:<34}  "), st));
    }
    center(f, area, top + 9 + TITLE_ITEMS.len() as u16, Line::styled("↑ ↓ and Enter, or a gamepad", Style::default().fg(DIM).bg(BG)));
    status(f, app, area);
}

// ---- the setup ----

fn draw_setup(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![];
    let head = match &app.role {
        Role::Host { .. } => "HOST A GAME: players on your network can take the open seats",
        _ => "WHO IS PLAYING",
    };
    lines.push(Line::styled(head, Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)));
    lines.push(Line::raw(""));
    for i in 0..SLOTS {
        let sel = app.setup_sel == i;
        let p = &app.players[i];
        let on = p.kind != Kind::Off;
        let binding = app.binding.filter(|b| b.0 == i);
        let label = match binding {
            Some((_, None)) => "press the key to turn left...".to_string(),
            Some((_, Some(l))) => format!("left {}, now the key to turn right...", key_name(l)),
            None => app.kind_label(i),
        };
        let st = if sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(if on { TEXT } else { DIM }) };
        lines.push(Line::from(vec![
            Span::styled(if sel { "▶ " } else { "  " }, Style::default().fg(ACCENT)),
            Span::styled("━━━ ", Style::default().fg(if on { ink(i as u8) } else { faded(i as u8, 0.3) })),
            Span::styled(format!(" {:<8}", COLOR_NAMES[i]), Style::default().fg(if on { ink(i as u8) } else { DIM }).add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {label:<40}"), st),
        ]));
    }
    lines.push(Line::raw(""));
    let n = app.active().len();
    for (k, name) in SETUP_ROWS.iter().enumerate() {
        let row = SLOTS + k;
        let sel = app.setup_sel == row;
        let value = match k {
            0 => {
                if app.target == 0 {
                    format!("{} points (ten a rival)", auto_target(n))
                } else {
                    format!("{} points", app.target)
                }
            }
            1 => if app.powerups { "on" } else { "off" }.to_string(),
            2 => PACES[app.pace].1.to_string(),
            3 => match app.steering {
                Steering::Auto => format!("auto ({})", if app.holding() { "hold keys" } else { "tap keys" }),
                s => s.name().to_string(),
            },
            _ => String::new(),
        };
        let st = if sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(TEXT) };
        if k == SETUP_ROWS.len() - 1 {
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![Span::styled(if sel { "▶ " } else { "  " }, Style::default().fg(ACCENT)), Span::styled("  START  ", st.add_modifier(Modifier::BOLD))]));
        } else {
            lines.push(Line::from(vec![
                Span::styled(if sel { "▶ " } else { "  " }, Style::default().fg(ACCENT)),
                Span::styled(format!("{name:<13}"), Style::default().fg(DIM)),
                Span::styled(format!(" {value:<34}"), st),
            ]));
        }
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("↑ ↓ pick   ← → change   Enter on a line: new keys   Space: start", Style::default().fg(DIM)));
    let mut more = "A gamepad joins with A.   ?: how to play   Esc: back".to_string();
    if app.hosting() {
        more.push_str("   Tab: invite ticket");
    }
    lines.push(Line::styled(more, Style::default().fg(DIM)));
    if !app.holding() {
        for l in [
            "This terminal does not report key releases, so lines steer by taps:",
            "tap left to curl left, tap right to straighten. Kitty, WezTerm, foot,",
            "Ghostty and Windows terminals let you hold keys instead.",
        ] {
            lines.push(Line::styled(l, Style::default().fg(DIM)));
        }
    }
    f.render_widget(Paragraph::new(lines), Rect::new(area.x + 2, area.y + 1, area.width.saturating_sub(4), area.height.saturating_sub(3)));
    status(f, app, area);
}

fn draw_browse(f: &mut Frame, app: &App, area: Rect) {
    let hosts = app.listener.as_ref().map(|l| l.hosts()).unwrap_or_default();
    let mut lines = vec![Line::styled("JOIN A GAME", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)), Line::raw("")];
    if hosts.is_empty() {
        lines.push(Line::styled("Looking for games on your network...", Style::default().fg(DIM)));
    }
    for (i, h) in hosts.iter().enumerate() {
        let sel = i == app.browse_sel && app.ticket.is_empty();
        let st = if sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(TEXT) };
        let what = if h.beacon.in_game { "playing" } else { "in the lobby" };
        lines.push(Line::styled(format!(" {}'s game: {} player(s), {what} ", h.beacon.name, h.beacon.players), st));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled("Or type or paste an invite ticket and press Enter:", Style::default().fg(DIM)));
    let room = area.width.saturating_sub(8) as usize;
    let shown: String = if app.ticket.chars().count() > room { format!("…{}", app.ticket.chars().skip(app.ticket.chars().count() - room + 1).collect::<String>()) } else { app.ticket.clone() };
    lines.push(Line::styled(format!(" {shown}▏"), Style::default().fg(TEXT)));
    lines.push(Line::raw(""));
    lines.push(Line::styled("↑ ↓ pick, Enter joins, Esc goes back", Style::default().fg(DIM)));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), Rect::new(area.x + 2, area.y + 1, area.width.saturating_sub(4), area.height.saturating_sub(2)));
    status(f, app, area);
}

fn draw_lobby(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = vec![Line::styled("WAITING FOR THE HOST", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)), Line::raw("")];
    match &app.lobby {
        Some((seats, target, powerups)) => {
            lines.push(Line::styled(format!("First to {target} points, power-ups {}", if *powerups { "on" } else { "off" }), Style::default().fg(TEXT)));
            lines.push(Line::raw(""));
            for s in seats {
                lines.push(Line::from(vec![
                    Span::styled(" ━━━ ", Style::default().fg(ink(s.color))),
                    Span::styled(format!("{:<15}", s.name), Style::default().fg(ink(s.color)).add_modifier(Modifier::BOLD)),
                    Span::styled(format!(" {}", s.what), Style::default().fg(DIM)),
                ]));
            }
            lines.push(Line::raw(""));
            lines.push(Line::styled("You steer with ← → (or a gamepad). The host starts the match. Esc leaves.", Style::default().fg(DIM)));
        }
        None => lines.push(Line::styled("Reaching the host...", Style::default().fg(DIM))),
    }
    f.render_widget(Paragraph::new(lines), Rect::new(area.x + 2, area.y + 1, area.width.saturating_sub(4), area.height.saturating_sub(2)));
    status(f, app, area);
}

// ---- the field ----

fn draw_field(buf: &mut Buffer, inner: Rect, g: &Game, colors: &[u8], fade: f32, phase_t: f32) {
    for y in inner.y..inner.y + inner.height {
        for x in inner.x..inner.x + inner.width {
            if let Some(c) = buf.cell_mut((x, y)) {
                c.set_char(' ').set_bg(FIELD_BG);
            }
        }
    }
    let cw = (g.w / 2).min(inner.width as i32);
    let ch = (g.h / 4).min(inner.height as i32);
    for cy in 0..ch {
        for cx in 0..cw {
            let mut bits = 0u32;
            let mut owner = 0u8;
            for dy in 0..4 {
                for dx in 0..2 {
                    let o = g.grid[((cy * 4 + dy) * g.w + cx * 2 + dx) as usize];
                    if o != 0 {
                        const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
                        bits |= BITS[dx as usize][dy as usize];
                        owner = o;
                    }
                }
            }
            if bits != 0
                && let Some(c) = buf.cell_mut((inner.x + cx as u16, inner.y + cy as u16))
            {
                let col = colors.get(owner as usize - 1).copied().unwrap_or(0);
                c.set_char(char::from_u32(0x2800 + bits).unwrap_or(' ')).set_fg(if fade < 1.0 { faded(col, fade) } else { ink(col) });
            }
        }
    }
    for d in &g.drops {
        let (cx, cy) = ((d.x / 2.0) as u16, (d.y / 4.0) as u16);
        if (cx as i32) < cw
            && (cy as i32) < ch
            && let Some(c) = buf.cell_mut((inner.x + cx, inner.y + cy))
        {
            let bg = match d.item.who() {
                Who::Me => Color::Rgb(40, 150, 60),
                Who::Them => Color::Rgb(190, 50, 50),
                Who::All => Color::Rgb(50, 90, 200),
            };
            c.set_char(d.item.glyph()).set_fg(Color::White).set_bg(bg).modifier.insert(Modifier::BOLD);
        }
    }
    let countdown = matches!(g.phase, Phase::Countdown(_));
    for (i, w) in g.worms.iter().enumerate() {
        let col = colors.get(i).copied().unwrap_or(0);
        if countdown {
            // a dotted arrow ahead of each line, so everyone finds theirs
            for k in (2..12).step_by(2) {
                let (x, y) = (w.x + w.ang.cos() * k as f32, w.y + w.ang.sin() * k as f32);
                if x >= 0.0 && y >= 0.0 && (x as i32) < g.w && (y as i32) < g.h {
                    let (xu, yu) = (x as u16, y as u16);
                    if ((xu / 2) as i32) < cw && ((yu / 4) as i32) < ch {
                        dot(buf, inner.x + xu / 2, inner.y + yu / 4, (xu % 2, yu % 4), faded(col, 0.6));
                    }
                }
            }
        }
        if !w.alive && !countdown {
            continue;
        }
        let (xu, yu) = (w.x.max(0.0) as u16, w.y.max(0.0) as u16);
        if ((xu / 2) as i32) >= cw || ((yu / 4) as i32) >= ch {
            continue;
        }
        let blink = w.has(Fx::Ghost) && (phase_t * 8.0) as i32 % 2 == 0;
        let color = if blink { Color::Rgb(90, 90, 110) } else { bright(col) };
        dot(buf, inner.x + xu / 2, inner.y + yu / 4, (xu % 2, yu % 4), color);
        if let Some(c) = buf.cell_mut((inner.x + xu / 2, inner.y + yu / 4)) {
            c.modifier.insert(Modifier::BOLD);
        }
    }
}

fn draw_play(f: &mut Frame, app: &mut App, area: Rect) {
    let Some(m) = &app.m else { return };
    let g = &m.game;
    let colors: Vec<u8> = m.seats.iter().map(|s| s.color).collect();
    let fw = (g.w / 2) as u16 + 2;
    let fh = (g.h / 4) as u16 + 2;
    let field = Rect::new(area.x, area.y, fw.min(area.width.saturating_sub(PANEL)), fh.min(area.height));
    let wrap = g.wrap_t > 0.0;
    let edge = if wrap { Color::Rgb(70, 110, 230) } else { EDGE };
    let block = Block::default().borders(Borders::ALL).border_style(Style::default().fg(edge)).border_type(if wrap { ratatui::widgets::BorderType::Double } else { ratatui::widgets::BorderType::Plain });
    let inner = block.inner(field);
    f.render_widget(block, field);
    let results = app.screen == Screen::Results;
    draw_field(f.buffer_mut(), inner, g, &colors, if results { 0.45 } else { 1.0 }, app.title_t);

    // the keys beside each human line while the countdown runs
    if let Phase::Countdown(_) = g.phase {
        for (gi, &slot) in m.slot_of.iter().enumerate() {
            let label = match (&app.role, app.players[slot].kind) {
                (Role::Guest { seat: Some(s) }, _) if *s as usize == slot => "you".to_string(),
                (Role::Guest { .. }, _) => continue,
                (_, Kind::Keys) => format!("{} {}", key_name(app.players[slot].keys.0), key_name(app.players[slot].keys.1)),
                (_, Kind::Pad(n)) => format!("pad {}", n + 1),
                _ => continue,
            };
            let w = &g.worms[gi];
            let behind = (w.x - w.ang.cos() * 6.0, w.y - w.ang.sin() * 6.0);
            let lx = (behind.0 / 2.0).clamp(0.0, (inner.width.saturating_sub(label.len() as u16 + 1)) as f32) as u16;
            let ly = (behind.1 / 4.0).clamp(0.0, inner.height.saturating_sub(1) as f32) as u16;
            f.render_widget(Paragraph::new(Span::styled(label, Style::default().fg(Color::Black).bg(ink(colors[gi])).add_modifier(Modifier::BOLD))), Rect::new(inner.x + lx, inner.y + ly, 8.min(inner.width), 1));
        }
    }
    let banner = match g.phase {
        Phase::Countdown(t) => Some((format!(" ROUND {} ", m.round), if t > 0.7 { format!("{}", (t / 0.7).ceil() as i32 - 1) } else { "GO!".to_string() }, ACCENT)),
        Phase::Over(w, _) if !results => {
            let (who, col) = match w {
                Some(w) => (format!(" {} TAKES THE ROUND ", m.seats[w as usize].name.to_uppercase()), ink(colors[w as usize])),
                None => (" NOBODY LEFT STANDING ".to_string(), ACCENT),
            };
            Some((who, String::new(), col))
        }
        _ => None,
    };
    if let Some((a, b, col)) = banner {
        let y = inner.y + inner.height / 2 - 1;
        center(f, inner, y, Line::styled(a, Style::default().fg(Color::Black).bg(col).add_modifier(Modifier::BOLD)));
        if !b.is_empty() {
            center(f, inner, y + 2, Line::styled(format!(" {b} "), Style::default().fg(col).bg(FIELD_BG).add_modifier(Modifier::BOLD)));
        }
    }
    if app.paused {
        center(f, inner, inner.y + inner.height / 2, Line::styled(" PAUSED: Space plays on ", Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD)));
    }
    let panel = Rect::new(field.x + field.width + 1, area.y, area.width.saturating_sub(field.width + 1), area.height);
    draw_panel(f, app, panel);
    if results {
        draw_results(f, app, inner);
    }
}

fn fx_tags(w: &crate::curve::Worm) -> String {
    let mut s = String::new();
    for (k, _) in &w.fx {
        s.push_str(match k {
            Fx::Fast => "»",
            Fx::Slow => "«",
            Fx::Ghost => "?",
            Fx::Flip => "↔",
            Fx::Square => "┘",
        });
    }
    s
}

fn draw_panel(f: &mut Frame, app: &App, r: Rect) {
    let Some(m) = &app.m else { return };
    let g = &m.game;
    let mut lines = vec![
        Line::styled("C U R L I C U E", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Line::styled(format!("Round {}, first to {}", m.round, m.target), Style::default().fg(DIM)),
        Line::raw(""),
    ];
    let mut order: Vec<usize> = (0..g.worms.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(g.worms[i].score));
    for i in order {
        let w = &g.worms[i];
        let s = &m.seats[i];
        let col = ink(s.color);
        let mark = if w.alive { "━" } else { "x" };
        let gained = if w.gained > 0 { format!("+{}", w.gained) } else { String::new() };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark}{mark} "), Style::default().fg(if w.alive { col } else { DIM })),
            Span::styled(format!("{:<10}", s.name.chars().take(10).collect::<String>()), Style::default().fg(col).add_modifier(Modifier::BOLD)),
            Span::styled(format!("{:>3}", w.score), Style::default().fg(TEXT).add_modifier(Modifier::BOLD)),
            Span::styled(format!(" {gained:<3}"), Style::default().fg(DIM)),
            Span::styled(fx_tags(w), Style::default().fg(ACCENT)),
        ]));
    }
    lines.push(Line::raw(""));
    if g.wrap_t > 0.0 {
        lines.push(Line::styled(format!("Walls open: {:.0}s", g.wrap_t.ceil()), Style::default().fg(Color::Rgb(110, 150, 255))));
    }
    for (t, c) in &app.ticker {
        lines.push(Line::styled(t.clone(), Style::default().fg(c.map(ink).unwrap_or(TEXT))));
    }
    let used = lines.len() as u16;
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), Rect::new(r.x, r.y + 1, r.width, r.height.saturating_sub(4)));
    let _ = used;
    let hint = if app.demo {
        "any key: title"
    } else if app.guest() {
        "← →: steer  Esc: menu"
    } else {
        "Space: pause  Esc: menu"
    };
    f.render_widget(Paragraph::new(Span::styled(hint, Style::default().fg(DIM))), Rect::new(r.x, r.y + r.height.saturating_sub(2), r.width, 1));
}

fn draw_results(f: &mut Frame, app: &App, inner: Rect) {
    let Some(m) = &app.m else { return };
    let Some(ch) = m.champion else { return };
    let g = &m.game;
    let seat = &m.seats[ch as usize];
    let mut lines = vec![
        Line::raw(""),
        Line::styled(format!("{} CURLS ON TO WIN!", seat.name.to_uppercase()), Style::default().fg(ink(seat.color)).add_modifier(Modifier::BOLD)),
        Line::styled(format!("after {} rounds", m.round), Style::default().fg(DIM)),
        Line::raw(""),
    ];
    let mut order: Vec<usize> = (0..g.worms.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(g.worms[i].score));
    for (place, i) in order.into_iter().enumerate() {
        let s = &m.seats[i];
        lines.push(Line::from(vec![
            Span::styled(format!("{}. ", place + 1), Style::default().fg(DIM)),
            Span::styled(format!("{:<14}", s.name), Style::default().fg(ink(s.color)).add_modifier(Modifier::BOLD)),
            Span::styled(format!("{:>4}", g.worms[i].score), Style::default().fg(TEXT)),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::styled(
        if app.demo {
            "another match in a moment"
        } else if app.guest() {
            "the host starts the next one; Esc leaves"
        } else {
            "Enter: again   Esc: setup"
        },
        Style::default().fg(DIM),
    ));
    let w = 40.min(inner.width);
    let h = (lines.len() as u16 + 3).min(inner.height);
    let r = Rect::new(inner.x + (inner.width - w) / 2, inner.y + (inner.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    f.render_widget(
        Paragraph::new(lines).centered().block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(ink(seat.color)))).style(Style::default().bg(BG)),
        r,
    );
}

fn draw_help(f: &mut Frame, area: Rect) {
    let h1 = Style::default().fg(ACCENT).add_modifier(Modifier::BOLD);
    let tile = |who: Who, g: char| {
        let bg = match who {
            Who::Me => Color::Rgb(40, 150, 60),
            Who::Them => Color::Rgb(190, 50, 50),
            Who::All => Color::Rgb(50, 90, 200),
        };
        Span::styled(format!("{g}"), Style::default().fg(Color::White).bg(bg).add_modifier(Modifier::BOLD))
    };
    let mut text = vec![
        Line::styled("HOW TO PLAY", h1),
        Line::raw(""),
        Line::raw("Your line never stops. Two keys turn it left and right; it draws as it goes,"),
        Line::raw("with a gap now and then. Touch a wall or any line and you are out, and"),
        Line::raw("everyone still curling scores a point. Last one left takes the round. First"),
        Line::raw("to the target, two points clear, wins the match. Slip through the gaps!"),
        Line::raw(""),
        Line::styled("POWER-UPS  green: for you   red: for everyone else   blue: for the field", h1),
    ];
    let items = Item::ALL;
    for pair in items.chunks(3) {
        let mut spans = vec![Span::raw(" ")];
        for it in pair {
            spans.push(tile(it.who(), it.glyph()));
            spans.push(Span::raw(format!(" {:<22}", it.name())));
        }
        text.push(Line::from(spans));
    }
    text.extend([
        Line::raw(""),
        Line::styled("KEYS", h1),
        Line::raw("  Red ← →  Green X C  Blue O P  Yellow B N  Pink R T  Cyan K L"),
        Line::raw("  (change them on the setup screen: Enter on a line)"),
        Line::raw("  Gamepads: d-pad, shoulder buttons or stick. A joins on the setup screen."),
        Line::raw("  Space: pause   Esc: menu   ?: this help"),
        Line::raw(""),
        Line::styled("Any key to go back", Style::default().fg(DIM)),
    ]);
    let w = 82.min(area.width);
    let h = (text.len() as u16 + 2).min(area.height);
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(text).block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(ACCENT))).style(Style::default().bg(BG).fg(TEXT)), r);
}

fn draw_menu(f: &mut Frame, app: &App, area: Rect) {
    let items = app.menu_items();
    let w = 30.min(area.width);
    let h = (items.len() as u16 + 2).min(area.height);
    let r = Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h);
    f.render_widget(Clear, r);
    let lines: Vec<Line> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let st = if i == app.menu_sel { Style::default().fg(Color::Black).bg(ACCENT) } else { Style::default().fg(TEXT) };
            Line::styled(format!(" {it:<26}"), st)
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(ACCENT))).style(Style::default().bg(BG)), r);
}
