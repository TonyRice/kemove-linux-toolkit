# KEMOVE Linux toolkit

A native Rust/GTK4 control app and reference Python/research toolkit for KEMOVE
keyboards (K61SE, K87-1980, K87SE-1980).

The K61SE (`258A:010C`) is the verified target; K87-1980 (`258A:010C`) and
K87SE-1980 (`258A:0164`) are provisional profiles. The protocol is documented
in `PROTOCOL.md` and `docs/DEVICES.md`.

Close the vendor app before running a lighting, keymap, or music writer. One
writer at a time: the app keeps re-asserting its own state and fights host-side
tools.

## Native app (Rust / GTK4)

The `kemove` binary is a native GTK4/libadwaita app modeled after the local
`wwan-gui` and `thunderman` projects.

Current native foundation:

- Relm4 + libadwaita dark window with a sidebar: Overview, Lighting, Music,
  Settings, and Logs pages
- profile-based HID discovery for K61SE, K87-1980, and K87SE-1980
- lighting editor: effect, brightness, speed, rainbow flag, K87 side-light
  controls, and captured lighting restore
- Cairo keyboard preview with real K61SE/K87 key geometry and a live
  lighting-mode colour preview
- click-to-select keymap editor: choose a key, pick an action, write with
  readback, and restore the captured keymap baseline
- native live music visualiser: system-audio capture, FFT, 18-band visualiser
  designs, palettes, and real-time `0x08` frame streaming
- login-startup toggle using a systemd user service, with XDG autostart fallback
- top-bar tray indicator (`ksni`) and hide-to-tray behavior
- persistent `~/.config/kemove/settings.json`
- persistent log at `~/.config/kemove/kemove.log`

Automatic install and uninstall:

```bash
./install.sh            # installs build deps if needed, builds, installs app + udev rule
./uninstall.sh          # removes app, autostart, and udev rule; keeps settings
./uninstall.sh --purge  # also removes ~/.config/kemove
```

The installer is for Ubuntu/Debian, Fedora, and Arch. It builds the release
binary, installs `~/.local/bin/kemove` and the app-menu entry, and installs the
KEMOVE udev rule via sudo. Replug the keyboard once after installation.

The **Settings -> Start at login** switch installs
`~/.config/systemd/user/kemove.service` (or XDG autostart when systemd is
unavailable).

Read-only native probe:

```bash
~/.local/bin/kemove --probe
```

If the app reports no keyboard after a replug, run the probe and check that the
KEMOVE udev rule is installed. If the app-menu entry does not appear
immediately, run `update-desktop-database ~/.local/share/applications` or log
out and back in once.

Run Rust tests:

```bash
cargo test
```

## Repository layout

| Directory | Purpose |
|---|---|
| `src/` | Native Rust/GTK4 application (`kemove`) |
| `dist/` | Desktop entry for the native app |
| `python/` | Python reference CLI, package, tests, and research tools |
| `app/` | Vendor keyboard XML layouts (vendor binaries are ignored) |
| `evidence/` | Local captures/dumps; small canonical fixtures are tracked |
| `designs/`, `presets/` | Lighting/music assets |
| `docs/` | Device notes, research notes, and plans |
| `archive/` | Old one-off experiments |
| `packaging/` | udev rules |

## Python and research tools

The Python utilities moved to `python/`. See [python/README.md](python/README.md)
for the Python CLI, probes, tests, and capture tools.

Quick read-only examples from the repository root:

```bash
PYTHONPATH=python python3 -m kemove.probe
PYTHONPATH=python python3 -m kemove.lighting_cli read --profile k87-1980
python3 python/kemove_keymap.py --read
python3 python/kemove_music_live.py --profile k87-1980 --seconds 30 --force
```

The Python live visualiser is still available as a reference; the native
`kemove` app includes its own Rust implementation.

## Documentation

- [PROTOCOL.md](PROTOCOL.md) — K61SE/K87 protocol details
- [docs/DEVICES.md](docs/DEVICES.md) — device profiles and K87 findings
- [docs/plans/2026-11-25-rust-core-toolkit.md](docs/plans/2026-11-25-rust-core-toolkit.md) — Rust migration plan
