<p align="center"><a href="https://asciiverse.sh"><img src="https://asciiverse.sh/img/logo.png" alt="Asciiverse: where text comes alive" width="396"></a></p>

> Part of [Asciiverse](https://asciiverse.sh), a free collection of over 400 terminal games and programs, old and new, installed and launched by one small client, [av](https://asciiverse.sh/get-av.html). To play this one: `av install curlicue`

# Curlicue

**TWO KEYS EACH. NEVER STOP. DON'T TOUCH THE LINES!**

Six friends, one keyboard, one dark field. On "go" every line sets off
and none of them will ever stop again. All you can do is turn: Red curls
with the arrows, Green with X and C, Blue with O and P, and so on round
the keyboard. Every line leaves a trail, and every trail is a wall. Run
into a wall, a rival or your own tail and you are out, and everyone still
curling scores a point. The last line standing takes the round.

Now and then a line lifts its pen for a moment and leaves a gap. That gap
is a door. Slip through it and you are safe in the space beyond, while
the one who was chasing you finds out the hard way that the door has
closed.

Turn on the power-ups and little tiles pop up on the field. Green ones are
for whoever takes them: **zoom** off at speed, **dawdle** to thread a
needle, or turn into a **ghost** that drives through lines for a while.
Red ones are for everyone else: hurry them, slow them, **swap their
keys** so left is right, or **square their corners** so every press is a
sharp right angle. Blue ones change the whole field: a **clean slate**
wipes every line away, and **open walls** let lines run off one side and
back in on the other.

Play first to ten points a rival (or pick your own target), and win by
two.

- **Two to six players at one keyboard**, with key pairs that keep apart
  on QWERTY, QWERTZ and AZERTY, and new keys for anyone who wants them
- **Gamepads**: each pad steers a line of its own; press A on the setup
  screen to join
- **Computer players** at three strengths, for one player or to fill the
  field
- **The local network**: host a game and friends at other computers join
  from the lobby, or by an invite ticket
- Smooth curves in Braille, and sound made in the game itself

## Controls

- **Red** ← →, **Green** X C, **Blue** O P, **Yellow** B N, **Pink** R T,
  **Cyan** K L; on the setup screen, Enter on a line takes new keys
- **Gamepad**: d-pad, shoulder buttons or the left stick; A joins
- **Space**: pause; **Esc**: menu; **?**: how to play

Holding a key turns a line in terminals that say when a key is let go
(kitty, WezTerm, foot, Ghostty, recent Alacritty and iTerm2, and every
Windows console). Elsewhere lines steer by taps: tap left and the line
curls left until you tap right, which straightens it. The setup screen
says which, and `--hold` and `--tap` choose for yourself.

## Options

- `--play`: straight into a match with the last setup
- `--demo`: watch six computer players
- `--host`, `--join`, `--join TICKET`: play over the local network
- `--mute`: no sound

## Where things are kept

Settings and the session log are in `$XDG_STATE_HOME/curlicue`
(`~/.local/state/curlicue`). `CURLICUE_LOG=debug` logs every key and a
snapshot of the field each second.

## History

In 1995 two Czech programmers wrote a game for one keyboard and up to six friends, made for crowding round: two keys each, everyone elbow to elbow, while their lines curled across the screen until only one was left. Curlicue brings that crowd to the terminal, where a line of Braille dots curls as smoothly as a pen on paper. It is named for the loops you draw when you are trying very hard not to hit anything.

## Building

Rust 1.88 or newer: `cargo build --release`. On Linux, sound needs ALSA
(`libasound2-dev`) and gamepads need udev (`libudev-dev`).
`cargo build --release --no-default-features` leaves gamepads out.

## Credits

- Curlicue: Asciiverse
- In the spirit of a classic one-keyboard party game from 1995
- License: MIT
