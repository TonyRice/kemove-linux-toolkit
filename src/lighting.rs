//! Lighting-block parsing and editing for the KEMOVE G5KB family.

pub const LIGHTING_SIZE: usize = 128;
pub const COLOUR_SIZE: usize = 420;
pub const MODE_OFFSET: usize = 0x0A;
pub const SIDE_FLAG_OFFSET: usize = 0x0E;
pub const SIDE_MODE_OFFSET: usize = 0x12;
pub const SIDE_COLOUR_OFFSET: usize = 0x13;
pub const PARAMS_OFF: usize = 0x3A;
pub const PARAMS_END: usize = 0x7E;
pub const TRAILER: [u8; 2] = [0x5A, 0xA5];

#[derive(Clone, Debug, Default)]
pub struct LightingState {
    pub mode: u8,
    pub brightness: Option<u8>,
    pub speed: Option<u8>,
    pub rainbow: Option<bool>,
    pub side_flag: u8,
    pub side_mode: u8,
    pub side_colour: u8,
}

impl LightingState {
    pub fn describe(&self) -> String {
        let bright = self
            .brightness
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_owned());
        let speed = self
            .speed
            .map(|value| value.to_string())
            .unwrap_or_else(|| "-".to_owned());
        let rainbow = self
            .rainbow
            .map(|value| if value { "on" } else { "off" })
            .unwrap_or("-");
        format!(
            "mode 0x{:02X} · brightness {} · speed {} · rainbow {}",
            self.mode, bright, speed, rainbow
        )
    }

    pub fn side_describe(&self) -> String {
        format!(
            "flag {} · mode {} · colour {}",
            self.side_flag, self.side_mode, self.side_colour
        )
    }
}

fn slot_offset(mode: u8) -> Option<usize> {
    if !(1..=34).contains(&mode) {
        return None;
    }
    let offset = PARAMS_OFF + (mode as usize - 1) * 2;
    (offset + 1 < PARAMS_END).then_some(offset)
}

pub fn parse(body: &[u8]) -> Result<LightingState, String> {
    if body.len() != LIGHTING_SIZE {
        return Err(format!(
            "lighting block must be {LIGHTING_SIZE} bytes, got {}",
            body.len()
        ));
    }
    if body[PARAMS_END..PARAMS_END + 2] != TRAILER {
        return Err("lighting block is missing the 5a a5 trailer".to_owned());
    }
    let mode = body[MODE_OFFSET];
    let (brightness, speed, rainbow) = match slot_offset(mode) {
        Some(offset) => {
            let brightness = body[offset];
            let speed_byte = body[offset + 1];
            (
                Some(brightness),
                Some((speed_byte >> 4) & 0x0F),
                Some((speed_byte & 0x0F) == 0x07),
            )
        }
        None => (None, None, None),
    };
    Ok(LightingState {
        mode,
        brightness,
        speed,
        rainbow,
        side_flag: body[SIDE_FLAG_OFFSET],
        side_mode: body[SIDE_MODE_OFFSET],
        side_colour: body[SIDE_COLOUR_OFFSET],
    })
}

pub fn edit(
    body: &[u8],
    mode: Option<u8>,
    brightness: Option<u8>,
    speed: Option<u8>,
    rainbow: Option<bool>,
    side_flag: Option<u8>,
    side_mode: Option<u8>,
    side_colour: Option<u8>,
) -> Result<Vec<u8>, String> {
    if body.len() != LIGHTING_SIZE {
        return Err(format!(
            "lighting block must be {LIGHTING_SIZE} bytes, got {}",
            body.len()
        ));
    }
    let mut out = body.to_vec();
    if let Some(value) = mode {
        out[MODE_OFFSET] = value;
    }
    if let Some(value) = side_flag {
        if value > 1 {
            return Err(format!("side flag must be 0 or 1, got {value}"));
        }
        out[SIDE_FLAG_OFFSET] = value;
    }
    if let Some(value) = side_mode {
        out[SIDE_MODE_OFFSET] = value;
    }
    if let Some(value) = side_colour {
        out[SIDE_COLOUR_OFFSET] = value;
    }
    let mode = out[MODE_OFFSET];
    if let Some(offset) = slot_offset(mode) {
        if let Some(value) = brightness {
            if value > 9 {
                return Err(format!("brightness out of range: {value}"));
            }
            out[offset] = value;
        }
        if let Some(value) = speed {
            if !(1..=5).contains(&value) {
                return Err(format!("speed out of range: {value}"));
            }
            out[offset + 1] = (value << 4) | (out[offset + 1] & 0x0F);
        }
        if let Some(value) = rainbow {
            out[offset + 1] = (out[offset + 1] & 0xF0) | if value { 0x07 } else { 0x00 };
        }
    } else if brightness.is_some() || speed.is_some() || rainbow.is_some() {
        return Err(format!("mode 0x{mode:02X} has no parameter slot"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<u8> {
        let mut body = vec![0u8; LIGHTING_SIZE];
        body[MODE_OFFSET] = 0x08;
        body[0x3A + 2 * 7] = 4;
        body[0x3A + 2 * 7 + 1] = 0x37;
        body[SIDE_FLAG_OFFSET] = 1;
        body[SIDE_MODE_OFFSET] = 3;
        body[SIDE_COLOUR_OFFSET] = 2;
        body[PARAMS_END..PARAMS_END + 2].copy_from_slice(&TRAILER);
        body
    }

    #[test]
    fn parses_k87_state() {
        let state = parse(&fixture()).unwrap();
        assert_eq!(state.mode, 0x08);
        assert_eq!(state.brightness, Some(4));
        assert_eq!(state.speed, Some(3));
        assert_eq!(state.rainbow, Some(true));
        assert_eq!(state.side_mode, 3);
        assert_eq!(state.side_colour, 2);
    }

    #[test]
    fn edits_side_and_brightness() {
        let edited = edit(
            &fixture(),
            None,
            Some(3),
            None,
            None,
            Some(0),
            Some(1),
            Some(4),
        )
        .unwrap();
        assert_eq!(edited[0x48], 3);
        assert_eq!(edited[SIDE_FLAG_OFFSET], 0);
        assert_eq!(edited[SIDE_MODE_OFFSET], 1);
        assert_eq!(edited[SIDE_COLOUR_OFFSET], 4);
    }
}
