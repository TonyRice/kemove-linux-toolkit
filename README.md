# Kemove

A native Linux app for KEMOVE keyboards.

Kemove gives you a clean GTK4 control panel for lighting, key remapping, and a
live music-reactive visualiser, without needing the Windows vendor app or a web
wrapper.

## Supported keyboards

- **KEMOVE K61SE** — verified
- **KEMOVE K87-1980** — supported, with side-light and music controls
- **KEMOVE K87SE-1980** — profile present, less hardware verification

## Features

- **Lighting** — effect tile grid, brightness, speed, and the rainbow flag
- **Side light** — K87 side-strip controls
- **Key remapping** — click a key in the keyboard preview and choose its action
- **Macros** — write a text macro to the keyboard and bind Macro 1 to a key
- **Music visualiser** — drive the keyboard from the system speaker mix, with
  design and palette tiles
- **Profiles and restore** — keep a captured baseline for lighting and keymap
  rollback
- **Desktop integration** — tray icon, hide-to-tray, app menu entry, and
  start-at-login
- **Logging** — persistent diagnostics at `~/.config/kemove/kemove.log`

## Install

```bash
git clone https://github.com/TonyRice/kemove-linux-toolkit.git
cd kemove-linux-toolkit
./install.sh
```

The installer handles Ubuntu/Debian, Fedora, and Arch dependencies, builds the
app, installs the executable and app-menu entry, and sets up the keyboard udev
rule.

Replug the keyboard once after installation. Then launch **Kemove** from your
application menu, or run:

```bash
~/.local/bin/kemove
```

## Using Kemove

- **Overview** — keyboard preview and lighting summary; click a key to edit it
- **Lighting** — effect, brightness, speed, and rainbow controls
- **Music** — start/stop the live audio visualiser and choose a design/palette
- **Settings** — start at login and startup behavior
- **Logs** — recent application and device activity

Close the vendor app before changing lighting, keymaps, or starting music. Only
one application should write to the keyboard at a time.

## Uninstall

```bash
./uninstall.sh
```

This removes the app, startup entries, and udev rule while keeping your
settings. To also remove `~/.config/kemove`:

```bash
./uninstall.sh --purge
```

## Troubleshooting

### The keyboard is not detected

Check the udev rule and probe the device:

```bash
~/.local/bin/kemove --probe
```

Replug the keyboard after installing or updating the udev rule.

### The app is missing from the menu

Refresh the desktop database or log out and back in:

```bash
update-desktop-database ~/.local/share/applications
```

### Something is not working

Check the log:

```bash
tail -n 100 ~/.config/kemove/kemove.log
```

Or launch the app from a terminal to see messages directly:

```bash
~/.local/bin/kemove
```

### Stop the microphone/audio visualiser

Press **Stop music** in the Music page, or quit the app. The original lighting
state is restored when the visualiser stops.

## More documentation

- [TECHNICAL.md](TECHNICAL.md) — build details, architecture, protocols, developer notes, and Python toolkit
- [PROTOCOL.md](PROTOCOL.md) — reverse-engineered keyboard protocol
- [docs/DEVICES.md](docs/DEVICES.md) — device findings and profile notes
- [python/README.md](python/README.md) — Python CLI and research tools
