//! Keymap cell encoding/decoding and a simple remap target list.

#[derive(Clone, Debug)]
pub struct ActionChoice {
    pub label: String,
    pub code: [u8; 4],
}

fn key(usage: u8) -> [u8; 4] {
    [0, 0, 0, usage]
}

fn modifier(bit: u8) -> [u8; 4] {
    [0, bit, 0, 0]
}

fn usage_name(usage: u8) -> String {
    match usage {
        0x04..=0x1D => ((b'A' + (usage - 0x04)) as char).to_string(),
        0x1E..=0x26 => ((b'1' + (usage - 0x1E)) as char).to_string(),
        0x27 => "0".to_owned(),
        0x28 => "Enter".to_owned(),
        0x29 => "Esc".to_owned(),
        0x2A => "Backspace".to_owned(),
        0x2B => "Tab".to_owned(),
        0x2C => "Space".to_owned(),
        0x2D => "-".to_owned(),
        0x2E => "=".to_owned(),
        0x2F => "[".to_owned(),
        0x30 => "]".to_owned(),
        0x31 => "\\".to_owned(),
        0x33 => ";".to_owned(),
        0x34 => "'".to_owned(),
        0x35 => "`".to_owned(),
        0x36 => ",".to_owned(),
        0x37 => ".".to_owned(),
        0x38 => "/".to_owned(),
        0x39 => "CapsLock".to_owned(),
        0x3A..=0x45 => format!("F{}", usage - 0x39),
        0x46 => "PrtSc".to_owned(),
        0x47 => "ScrollLock".to_owned(),
        0x48 => "Pause".to_owned(),
        0x49 => "Insert".to_owned(),
        0x4A => "Home".to_owned(),
        0x4B => "PgUp".to_owned(),
        0x4C => "Delete".to_owned(),
        0x4D => "End".to_owned(),
        0x4E => "PgDn".to_owned(),
        0x4F => "Right".to_owned(),
        0x50 => "Left".to_owned(),
        0x51 => "Down".to_owned(),
        0x52 => "Up".to_owned(),
        0x53 => "NumLock".to_owned(),
        0x65 => "Menu".to_owned(),
        _ => format!("HID 0x{usage:02X}"),
    }
}

pub fn describe(code: [u8; 4]) -> String {
    if code == [0, 0, 0, 0] {
        return "Disabled".to_owned();
    }
    if code == [0x0D, 0, 0, 0] {
        return "Fn (vendor)".to_owned();
    }
    if code == [0x0D, 1, 0, 0] {
        return "Fn2 (vendor)".to_owned();
    }
    match code[0] {
        0 => {
            let mods = code[1];
            let usage = code[3];
            let mod_names: Vec<&str> = [
                (0x01, "LCtrl"),
                (0x02, "LShift"),
                (0x04, "LAlt"),
                (0x08, "LWin"),
                (0x10, "RCtrl"),
                (0x20, "RShift"),
                (0x40, "RAlt"),
                (0x80, "RWin"),
            ]
            .iter()
            .filter(|(bit, _)| mods & bit != 0)
            .map(|(_, name)| *name)
            .collect();
            if usage != 0 {
                let mut text = format!("Key {}", usage_name(usage));
                if !mod_names.is_empty() {
                    text.push_str(&format!(" + {}", mod_names.join(" + ")));
                }
                text
            } else if !mod_names.is_empty() {
                mod_names.join(" + ")
            } else {
                format!("Mods 0x{mods:02X}")
            }
        }
        2 => {
            let usage = ((code[2] as u16) << 8) | code[3] as u16;
            format!("Consumer 0x{usage:03X}")
        }
        3 => format!(
            "Macro {} ({}, count {})",
            code[3] + 1,
            if code[1] == 1 { "play once" } else { "mode?" },
            code[2]
        ),
        other => format!("Raw {other:02X} {} {} {}", code[1], code[2], code[3]),
    }
}

pub fn common_actions() -> Vec<ActionChoice> {
    let mut actions = vec![
        ActionChoice {
            label: "Disabled".to_owned(),
            code: [0, 0, 0, 0],
        },
        ActionChoice {
            label: "Fn (vendor)".to_owned(),
            code: [0x0D, 0, 0, 0],
        },
        ActionChoice {
            label: "Macro 1 (play once)".to_owned(),
            code: [3, 1, 1, 0],
        },
    ];
    for (usage, label) in [
        (0x29, "Esc"),
        (0x2B, "Tab"),
        (0x2A, "Backspace"),
        (0x28, "Enter"),
        (0x2C, "Space"),
        (0x39, "CapsLock"),
        (0x4B, "PgUp"),
        (0x4E, "PgDn"),
        (0x4C, "Delete"),
        (0x49, "Insert"),
        (0x4A, "Home"),
        (0x4D, "End"),
        (0x52, "Up"),
        (0x51, "Down"),
        (0x50, "Left"),
        (0x4F, "Right"),
    ] {
        actions.push(ActionChoice {
            label: label.to_owned(),
            code: key(usage),
        });
    }
    for (index, letter) in (b'A'..=b'Z').enumerate() {
        actions.push(ActionChoice {
            label: (letter as char).to_string(),
            code: key(0x04 + index as u8),
        });
    }
    for (index, digit) in (b'1'..=b'9')
        .into_iter()
        .chain(std::iter::once(b'0'))
        .enumerate()
    {
        actions.push(ActionChoice {
            label: (digit as char).to_string(),
            code: key(0x1E + index as u8),
        });
    }
    for index in 1..=12u8 {
        actions.push(ActionChoice {
            label: format!("F{index}"),
            code: key(0x39 + index),
        });
    }
    for (label, bit) in [
        ("Left Ctrl", 0x01),
        ("Left Shift", 0x02),
        ("Left Alt", 0x04),
        ("Left Win", 0x08),
        ("Right Ctrl", 0x10),
        ("Right Shift", 0x20),
        ("Right Alt", 0x40),
        ("Right Win", 0x80),
    ] {
        actions.push(ActionChoice {
            label: label.to_owned(),
            code: modifier(bit),
        });
    }
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_keyboard_and_macro_actions() {
        assert_eq!(describe([0, 0, 0, 0x04]), "Key A");
        assert_eq!(describe([0, 2, 0, 0x04]), "Key A + LShift");
        assert_eq!(describe([3, 1, 1, 0]), "Macro 1 (play once, count 1)");
        assert_eq!(describe([0x0D, 0, 0, 0]), "Fn (vendor)");
    }

    #[test]
    fn common_actions_include_core_keys() {
        let actions = common_actions();
        assert!(actions.iter().any(|action| action.label == "A"));
        assert!(actions.iter().any(|action| action.label == "F12"));
        assert!(actions.iter().any(|action| action.label == "Left Ctrl"));
    }
}
