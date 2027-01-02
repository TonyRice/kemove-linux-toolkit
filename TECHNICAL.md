# Kemove technical notes

This document contains build instructions, architecture, protocol references,
and developer-facing details. For a simple user guide see [README.md](README.md).

## Repository layout

| Path | Purpose |
|---|---|
| `src/` | Native Rust/GTK4 application (`kemove`) |
| `dist/` | Desktop entry for the native app |
| `python/` | Python reference CLI, package, tests, and research tools |
| `app/` | Vendor keyboard XML layouts; vendor binaries are ignored |
| `evidence/` | Local captures/dumps; small canonical fixtures are tracked |
| `designs/`, `presets/` | Lighting/music assets |
| `docs/` | Device notes, research notes, and plans |
| `archive/` | Old one-off experiments |
| `packaging/` | udev rules |

## Native app architecture

The native app is a Relm4 + libadwaita application modeled after the local
`wwan-gui` and `thunderman` projects.

| File | Responsibility |
|---|---|
| `src/main.rs` | Entry point, `--hidden`, `--probe`, startup handling |
| `src/app.rs` | Relm4 window, sidebar pages, state, actions, logs |
| `src/device.rs` | HID discovery and G5KB report transport |
| `src/lighting.rs` | 128-byte lighting block parsing/editing |
| `src/keymap.rs` | Keymap action encoding, decoding, common remap targets |
| `src/macros.rs` | Text-macro payload builder and key-event encoding |
| `src/layout.rs` | Vendor XML keyboard-layout parser (embedded layouts) |
| `src/keyboard.rs` | Animated Cairo keyboard preview and hit testing |
| `src/audio.rs` | PipeWire/PulseAudio monitor capture and FFT bands |
| `src/music.rs` | Music frame rendering and real-time `0x08` streaming |
| `src/logging.rs` | Persistent application log |
| `src/settings.rs` | `~/.config/kemove/settings.json` |
| `src/startup.rs` | systemd user unit and XDG autostart fallback |
| `src/tray.rs` | `ksni` top-bar indicator |

### Build dependencies

Ubuntu/Debian:

```bash
sudo apt install build-essential pkg-config \
  libgtk-4-dev libadwaita-1-dev libglib2.0-dev \
  libwayland-dev libxkbcommon-dev libudev-dev libhidapi-dev \
  libpulse-dev
```

Fedora:

```bash
sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel \
  glib2-devel wayland-devel libxkbcommon-devel systemd-devel \
  hidapi-devel pulseaudio-libs-devel
```

Arch:

```bash
sudo pacman -S --needed base-devel pkgconf gtk4 libadwaita glib2 \
  wayland libxkbcommon hidapi libpulse
```

Build/test:

```bash
cargo build --release
cargo test
```

The release binary is `target/release/kemove`. `./install.sh` builds and
installs the user-local binary, desktop entry, and udev rule. `./uninstall.sh`
removes them and preserves `~/.config/kemove` unless `--purge` is given.

## Device profiles

The app identifies keyboards by VID/PID and product string. Composite
interface duplicates are deduplicated by HID path; product strings are taken
from the sibling interface when one interface reports an empty string.

| Profile | USB identity | Notes |
|---|---|---|
| K61SE | `258A:010C` | Verified baseline |
| K87-1980 | `258A:010C` | K87 layout and side-light support |
| K87SE-1980 | `258A:0164` | Profile present; less verification |

### Transport

Management interface is interface 1. The G5KB transport uses a 520-byte feature
report with report id `0x06`:

```text
06 | op | sub | 00 | chunks | index | size_lo | size_hi | body...
```

Common operations:

| Block | Read | Write | Size |
|---|---|---|---|
| Lighting | `0x84` | `0x04` | 128 bytes |
| Colour | `0x8A` | `0x0A` | 420 bytes |
| Keymap layer 0 | `0x83` | `0x03` | 504 bytes |
| Macro buffer | `0x85` | `0x05` | variable |
| Real-time frame | — | `0x08` | 378 bytes |

Lighting writes can make the keyboard briefly re-enumerate; both the Python and
Rust tools retry device discovery/readback.

### K87 details

- Keymap layer 0 is 504 bytes (126 four-byte cells), matching K61SE.
- K87 key indices differ from K61SE: Esc is cell 0, Fn 59, Menu 65, Right Ctrl
  83.
- Colour block is 420 bytes, but each 21-byte record contains seven RGB triples
  (a palette), unlike K61SE's single-colour records.
- Side-light fields in the lighting block:
  - `0x0E`: flag/state
  - `0x12`: mode; `1` with flag `1` gives a solid strip, `3` is another mode
  - `0x13`: colour index; `0` red, `2` blue (full mapping still being measured)
- Side-light is a separate hardware zone and is not controlled by the `0x08`
  real-time frame.
- The K87 music frame uses RGB wire order; K61SE uses GRB.
- K87 supports 18 columns × 6 rows; K61SE uses 14 × 5.

More protocol details are in [PROTOCOL.md](PROTOCOL.md) and
[docs/DEVICES.md](docs/DEVICES.md).

## Native app data and paths

| Path | Purpose |
|---|---|
| `~/.local/bin/kemove` | Installed binary |
| `~/.local/share/applications/kemove.desktop` | App-menu entry |
| `~/.config/kemove/settings.json` | User settings |
| `~/.config/kemove/kemove.log` | Persistent log |
| `~/.config/systemd/user/kemove.service` | Login startup service |
| `~/.config/autostart/kemove.desktop` | XDG autostart fallback |
| `/etc/udev/rules.d/70-kemove-input.rules` | Input/hidraw access rule |

The app can be launched hidden with `kemove --hidden` or `--tray`. The
**Settings -> Start at login** switch creates/enables the systemd user service
(or XDG autostart where systemd is unavailable). The tray indicator is
icon-only.

## Logging

The Rust app writes timestamped lines to:

```text
~/.config/kemove/kemove.log
```

and also to stderr when launched from a terminal. The Logs page reads the same
file. `kemove --probe` writes the result/error there as well.

## Python reference toolkit

All Python code and research utilities live under `python/`:

- `python/k61se_*.py` — runtime/reverse-engineering tools
- `python/kemove/` — profiles, discovery, layout/lighting/snapshot codecs
- `python/tests/` — Python tests
- `python/research/` — capture/dump/review scripts

Run package modules from the repository root with:

```bash
PYTHONPATH=python python3 -m kemove.probe
PYTHONPATH=python python3 -m kemove.lighting_cli read --profile k87-1980
```

Run Python tests:

```bash
PYTHONPATH=python python3 -m unittest discover -s python/tests
```

See [python/README.md](python/README.md) for the full Python command reference
and [PROTOCOL.md](PROTOCOL.md) for protocol/reverse-engineering details.

## Current limitations

- K87 is still provisional for some write paths; always keep a baseline/restore.
- K87 side-light colour/mode names are only partially mapped.
- The native keymap editor currently remaps layer 0 with a common action list.
- The Macros page writes one new text macro at a time and verifies readback;
  it does not yet edit existing macro events or manage multiple macros.
- Profiles are not yet in the native UI.
- The 2.4G receiver transport is not implemented in the Rust app yet.
- The Python tools remain the reference implementation for protocol research.
