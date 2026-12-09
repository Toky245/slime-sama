<div align="center">

# slime-sama

**A slime companion for your Linux terminal and desktop.**
It fixes your typos, answers back in Japanese, reacts to what you do, and eats your windows.

![Rust](https://img.shields.io/badge/Rust-2024-orange?logo=rust)
![Linux](https://img.shields.io/badge/Linux-Wayland%20%7C%20X11-blue?logo=linux&logoColor=white)
![License](https://img.shields.io/badge/license-MIT-green)

**[Website and live demo: slime-sama.vercel.app](https://slime-sama.vercel.app/)**

![The desktop slime is held over a terminal window, eats it, then gives it back](assets/demo.gif)

</div>

---

slime-sama comes in two parts that talk to each other:

- **In the terminal**, a slime pops up next to your prompt. It suggests the command you meant to type, celebrates your commits, panics at `rm -rf` and gets grumpy when you keep failing. In kitty and Ghostty it is animated.
- **On the desktop**, a slime lives on top of your windows. Grab it, throw it, poke it, and feed it your windows.

Every line comes in Japanese, with romaji and a French or English translation picked from your locale:

```
$ blorp
  んー……？そんなコマンド、ないよぉ？
  nn…? sonna komando, nai yoo?
  "Hmm…? That command doesn't exist, y'know?"
```

The slime is drawn from a set of 29 transparent PNG faces that you provide. The expected file names are listed in
[assets/slime/README.md](assets/slime/README.md).

## Features

### Terminal companion

| When | Face |
|---|---|
| Typo: it suggests the right command / you accept / you refuse | proud / ok / sulking |
| Unknown command (1-2, 3-5, 6-9, 10+ mistakes today) | puzzled, dizzy / annoyed, sulking / angry / screaming |
| You type `thanks`, `merci`, `arigato`, `slime`, `rimuru`… | in love |
| New terminal: morning / afternoon / evening / night | waving / happy / calm / sleepy |
| First terminal of the day: Friday / weekend / Valentine's Day | vibing / hat / in love |
| New terminal, rarely (1 in 30) | random surprise |
| `git commit` / `--amend` / `git push` / `push --force` | delighted / embarrassed / ok / electrified |
| `rm -rf` / `kill -9`, `killall`, `pkill` | jaw dropped / squashed |
| System upgrade (`apt upgrade`, `pacman -Syu`…) | serene |
| Quitting vim / `man` / `cat` / `sudo` (sometimes) | sparkling / moustache / cat / king |
| Back from `ssh` | flying |
| Command longer than 30 s: success / failure | impressed / angry |
| Ctrl-C after more than 10 s | frozen |
| 3 failures in a row | booing |
| 2 hours in the same terminal | sleepy |

Typos are never fixed silently: `Enter` runs the suggestion, `n` cancels.

### Desktop slime

It drops from the top of the screen, then mostly minds its own business: breathing, dancing, sulking, flying around, falling asleep when ignored. All 29 faces are used, each with several lines.

| You… | It… |
|---|---|
| **hover it** | turns your cursor into a hand, and sometimes notices you looking |
| **click it** | reacts: poke too often and it gets annoyed, angry, then turns its back on you |
| **drag it** | gets grabbed (closed hand); shake it and it gets dizzy, release while moving to throw it |
| **right-click it** | waves goodbye and leaves |
| **hold it still over a window** | asks 「これ、食べていい？」 *(can I eat it?)*; release it and it sucks the window in |
| **click it while it's full** | spits the window back out, right where it was |
| **take a screenshot** | strikes a pose: king, hat, sparkles |
| **run commands in the terminal** | hops along and mirrors the terminal slime's face |
| **run low on battery, plug in, overload the CPU** | notices |

#### Predator mode

On **Hyprland**, the window shrinks and slides into the slime while it inflates and trembles. Later it grows back out of the slime to its exact original place; tiled windows are re-tiled. The slime gets bigger with every meal (3 windows max) and burps them back after a minute or so.

On **KDE Plasma 6**, eaten windows are minimized through a KWin script and restored the same way.

Swallowed windows are always given back when the slime leaves: right-click, Ctrl-C, `SIGTERM`, end of session. If it is ever killed with `SIGKILL`, run `hyprctl dispatch togglespecialworkspace slime` (Hyprland) or use the taskbar (KDE).

## Installation

Requirements: Rust 1.88+, and a font with Japanese glyphs (e.g. Noto Sans CJK) for the speech bubbles.

```bash
git clone https://github.com/Toky245/slime-sama
cd slime-sama
cargo install --path .

# your 29 faces (see assets/slime/README.md)
mkdir -p ~/.local/share/slime-sama/slime
cp /path/to/your/faces/*.png ~/.local/share/slime-sama/slime/
```

### Terminal

```bash
echo 'eval "$(slime-sama init zsh)"' >> ~/.zshrc
```

zsh gets every reaction. bash gets typo correction and greetings: `eval "$(slime-sama init bash)"`.

It works best in kitty, where the slime is fully animated. Ghostty is animated too; other terminals show a still image.

### Desktop

```bash
slime-sama desktop &
```

To start it with your session:

- **Hyprland**: add `exec-once = slime-sama desktop` to `hyprland.conf`
- **KDE / GNOME**: create `~/.config/autostart/slime-sama.desktop`

  ```ini
  [Desktop Entry]
  Type=Application
  Name=slime-sama
  Exec=slime-sama desktop
  ```

## Usage

```
slime-sama init [zsh|bash]   print the shell integration
slime-sama show [face]       show a face (random if omitted)
slime-sama desktop           run the desktop slime
```

| Environment variable | Effect |
|---|---|
| `SLIME_SAMA_DIR` | data folder (default `~/.local/share/slime-sama`, faces in `slime/`) |
| `SLIME_SAMA_BACKEND=x11` | force the X11 backend for the desktop slime |

## Compatibility

| Desktop | Desktop slime | Predator mode |
|---|---|---|
| Hyprland | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> Wayland layer-shell | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> animated |
| KDE Plasma 6 | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> Wayland layer-shell | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> minimize / restore |
| Sway and other wlroots compositors | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> Wayland layer-shell | <img src="assets/no.svg" width="16" height="16" alt="No"> |
| GNOME | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> through XWayland | <img src="assets/no.svg" width="16" height="16" alt="No"> |
| X11 sessions | <img src="assets/yes.svg" width="16" height="16" alt="Yes"> | <img src="assets/no.svg" width="16" height="16" alt="No"> |

Known limitations:

- Wayland does not let applications read global key presses, so the desktop slime reacts to terminal commands, not to every keystroke.
- The desktop slime lives on a single monitor.
- On HiDPI screens it is rendered at scale 1 and may look slightly soft.

## How it works

```
src/
├── main.rs          terminal companion: shell hooks, reactions, layout
├── anim.rs          squash-and-stretch animation (kitty graphics protocol)
└── desktop/
    ├── mod.rs       the pet: behavior, moods, physics, rendering
    ├── draw.rs      software rendering: sprites, speech bubbles, text
    ├── senses.rs    screenshots, battery, CPU load, terminal socket
    ├── eat.rs       Predator mode (hyprctl / KWin scripting)
    ├── wayland.rs   layer-shell backend (smithay-client-toolkit)
    └── x11.rs       X11 backend (x11rb)
```

- The pet's behavior does not depend on the display. Both backends draw a transparent full-screen surface whose input region is just the slime, so clicks pass through everywhere else.
- The terminal slime notifies the desktop slime through a Unix datagram socket in `$XDG_RUNTIME_DIR`.
- No daemon, no network, no root: everything the desktop slime senses comes from files any user can read.

## Development

```bash
cargo test
cargo run -- show heureux
SLIME_SAMA_BACKEND=x11 cargo run -- desktop
```

## License

[MIT](LICENSE)
