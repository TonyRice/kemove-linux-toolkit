use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const UNIT_NAME: &str = "kemove.service";

pub(crate) fn config_home() -> PathBuf {
    if let Some(value) = env::var_os("XDG_CONFIG_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".config"))
        .unwrap_or_else(|| PathBuf::from(".config"))
}

pub fn xdg_autostart_path() -> PathBuf {
    config_home().join("autostart").join("kemove.desktop")
}

pub fn systemd_unit_path() -> PathBuf {
    config_home().join("systemd").join("user").join(UNIT_NAME)
}

fn systemd_user_dir() -> PathBuf {
    config_home().join("systemd").join("user")
}

fn systemd_available() -> bool {
    (Path::new("/usr/bin/systemctl").is_file() || Path::new("/bin/systemctl").is_file())
        && Path::new("/run/systemd/system").is_dir()
}

fn current_executable() -> String {
    env::current_exe()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|_| {
            env::var_os("HOME")
                .map(|home| {
                    PathBuf::from(home)
                        .join(".local/bin/kemove")
                        .to_string_lossy()
                        .into_owned()
                })
                .unwrap_or_else(|| "kemove".to_owned())
        })
}

fn quote_exec_path(path: &str) -> String {
    let safe = !path.is_empty()
        && path
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "/._-+".contains(ch));
    if safe {
        path.to_owned()
    } else {
        format!(
            "\"{}\"",
            path.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('$', "\\$")
                .replace('`', "\\`")
        )
    }
}

fn quote_systemd_exec(path: &str) -> String {
    let safe = !path.is_empty()
        && path
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "/._-+".contains(ch));
    if safe {
        path.to_owned()
    } else {
        format!(
            "\"{}\"",
            path.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('%', "%%")
        )
    }
}

pub fn xdg_autostart_entry(executable: &str) -> String {
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Name=Kemove\n\
Comment=Control KEMOVE keyboard lighting and keymaps\n\
Exec={} --hidden\n\
Icon=input-keyboard\n\
Terminal=false\n\
Categories=Utility;\n\
Keywords=kemove;k87;k61se;keyboard;keymap;lighting;rgb;\n\
NoDisplay=true\n\
X-GNOME-Autostart-enabled=true\n\
X-GNOME-Autostart-Delay=2\n",
        quote_exec_path(executable)
    )
}

pub fn systemd_unit_entry(executable: &str) -> String {
    format!(
        "[Unit]\n\
Description=Kemove keyboard control\n\
After=graphical-session.target\n\
PartOf=graphical-session.target\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart={} --hidden\n\
Restart=on-failure\n\
RestartSec=3\n\
\n\
[Install]\n\
WantedBy=graphical-session.target\n",
        quote_systemd_exec(executable)
    )
}

fn systemd_enabled_link_exists() -> bool {
    let dir = systemd_user_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".wants") {
            let link = entry.path().join(UNIT_NAME);
            if fs::symlink_metadata(link).is_ok() {
                return true;
            }
        }
    }
    false
}

pub fn is_enabled() -> bool {
    if systemd_available() {
        systemd_enabled_link_exists()
    } else {
        xdg_autostart_path().is_file()
    }
}

fn run_systemctl(args: &[&str]) -> Result<(), String> {
    let output = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .map_err(|err| format!("running systemctl --user {}: {err}", args.join(" ")))?;
    if output.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(format!(
            "systemctl --user {} failed: {}",
            args.join(" "),
            if detail.is_empty() {
                format!("exit status {:?}", output.status.code())
            } else {
                detail
            }
        ))
    }
}

fn remove_file_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("removing {}: {err}", path.display())),
    }
}

fn set_enabled_systemd(enabled: bool) -> Result<(), String> {
    let xdg_path = xdg_autostart_path();
    if enabled {
        let unit_path = systemd_unit_path();
        if let Some(parent) = unit_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("creating {}: {err}", parent.display()))?;
        }
        fs::write(&unit_path, systemd_unit_entry(&current_executable()))
            .map_err(|err| format!("writing {}: {err}", unit_path.display()))?;
        let _ = fs::set_permissions(&unit_path, fs::Permissions::from_mode(0o644));
        remove_file_if_present(&xdg_path)?;
        run_systemctl(&["daemon-reload"])?;
        run_systemctl(&["enable", UNIT_NAME])?;
        Ok(())
    } else {
        if systemd_enabled_link_exists() {
            run_systemctl(&["disable", UNIT_NAME])?;
        }
        remove_file_if_present(&xdg_path)?;
        Ok(())
    }
}

fn set_enabled_xdg(enabled: bool) -> Result<(), String> {
    let path = xdg_autostart_path();
    if enabled {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("creating {}: {err}", parent.display()))?;
        }
        fs::write(&path, xdg_autostart_entry(&current_executable()))
            .map_err(|err| format!("writing {}: {err}", path.display()))?;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o644));
    } else {
        remove_file_if_present(&path)?;
    }
    Ok(())
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if systemd_available() {
        set_enabled_systemd(enabled)
    } else {
        set_enabled_xdg(enabled)
    }
}

pub fn backend_label() -> &'static str {
    if systemd_available() {
        "systemd user service (kemove.service)"
    } else {
        "XDG autostart (~/.config/autostart/kemove.desktop)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemd_unit_starts_hidden() {
        let entry = systemd_unit_entry("/usr/local/bin/kemove");
        assert!(entry.contains("ExecStart=/usr/local/bin/kemove --hidden\n"));
        assert!(entry.contains("After=graphical-session.target\n"));
        assert!(entry.contains("WantedBy=graphical-session.target\n"));
        assert!(entry.contains("Restart=on-failure\n"));
    }

    #[test]
    fn xdg_entry_starts_hidden() {
        let entry = xdg_autostart_entry("/usr/local/bin/kemove");
        assert!(entry.contains("Exec=/usr/local/bin/kemove --hidden\n"));
        assert!(entry.contains("X-GNOME-Autostart-enabled=true\n"));
    }
}
