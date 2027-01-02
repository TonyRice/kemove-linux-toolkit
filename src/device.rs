//! KEMOVE HID discovery and the G5KB report protocol.

use std::collections::{HashMap, HashSet};
use std::ffi::CString;
use std::thread::sleep;
use std::time::Duration;

use hidapi::{HidApi, HidDevice};

use crate::lighting::{self, LightingState};
use crate::macros;

pub const REPORT_ID: u8 = 0x06;
pub const REPORT_LEN: usize = 520;
pub const KEYMAP_SIZE: usize = 504;

#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub key: &'static str,
    pub name: &'static str,
    pub vendor_id: u16,
    pub product_id: u16,
    pub product_contains: &'static [&'static str],
    pub side_light: bool,
}

pub const K61SE: Profile = Profile {
    key: "k61se",
    name: "KEMOVE K61SE",
    vendor_id: 0x258A,
    product_id: 0x010C,
    product_contains: &["k61se"],
    side_light: false,
};

pub const K87: Profile = Profile {
    key: "k87-1980",
    name: "KEMOVE K87-1980",
    vendor_id: 0x258A,
    product_id: 0x010C,
    product_contains: &["k87-1980"],
    side_light: true,
};

pub const K87SE: Profile = Profile {
    key: "k87se-1980",
    name: "KEMOVE K87SE-1980",
    vendor_id: 0x258A,
    product_id: 0x0164,
    product_contains: &["k87se-1980"],
    side_light: false,
};

pub const PROFILES: &[Profile] = &[K61SE, K87, K87SE];

#[derive(Clone, Debug)]
pub struct DeviceState {
    pub profile: Profile,
    pub product: String,
    pub path: String,
    pub lighting_raw: Vec<u8>,
    pub lighting: LightingState,
    pub colour_raw: Vec<u8>,
    pub keymap_raw: Vec<u8>,
}

fn path_prefix(path: &str) -> String {
    path.rsplit_once(':')
        .map(|(prefix, _)| prefix.to_owned())
        .unwrap_or_else(|| path.to_owned())
}

fn matches(profile: &Profile, info: &hidapi::DeviceInfo, product: &str) -> bool {
    if info.vendor_id() != profile.vendor_id
        || info.product_id() != profile.product_id
        || info.interface_number() != 1
    {
        return false;
    }
    let product = product.to_lowercase();
    profile
        .product_contains
        .iter()
        .all(|term| product.contains(term))
}

pub fn profile_by_key(key: &str) -> Option<Profile> {
    PROFILES.iter().copied().find(|profile| profile.key == key)
}

fn open_selected(
    profile_key: Option<&str>,
) -> Result<(HidApi, HidDevice, Profile, String, String), String> {
    let api = HidApi::new().map_err(|err| format!("initialising hidapi: {err}"))?;
    let wanted = profile_key.and_then(profile_by_key);
    if profile_key.is_some() && wanted.is_none() {
        return Err(format!(
            "unknown device profile: {}",
            profile_key.unwrap_or("")
        ));
    }

    // Composite interfaces can briefly report an empty product string after
    // re-enumeration.  The sibling interface has the same USB path prefix and
    // usually keeps the product string, so use it as a fallback.
    let mut family_products: HashMap<String, String> = HashMap::new();
    for info in api.device_list() {
        if let Some(product) = info.product_string() {
            if !product.is_empty() {
                family_products.insert(
                    path_prefix(&info.path().to_string_lossy()),
                    product.to_owned(),
                );
            }
        }
    }

    let mut found: Vec<(Profile, String, String)> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for info in api.device_list() {
        let path = info.path().to_string_lossy().into_owned();
        // hidapi can expose the same composite interface more than once for
        // different HID top-level collections.  The path is the device node we
        // would open, so deduplicate on it before judging ambiguity.
        if !seen_paths.insert(path.clone()) {
            continue;
        }
        let direct = info.product_string().unwrap_or("").to_owned();
        let product = if direct.is_empty() {
            family_products
                .get(&path_prefix(&path))
                .cloned()
                .unwrap_or_default()
        } else {
            direct
        };
        for profile in PROFILES {
            if wanted.map(|p| p.key == profile.key).unwrap_or(true)
                && matches(profile, &info, &product)
            {
                found.push((profile.clone(), product.clone(), path.clone()));
            }
        }
    }
    if found.is_empty() {
        return Err(match wanted {
            Some(profile) => format!("{} not found", profile.name),
            None => "no recognised KEMOVE keyboard found".to_owned(),
        });
    }
    if found.len() > 1 {
        let names: Vec<_> = found
            .iter()
            .map(|(profile, product, _)| format!("{} ({})", profile.name, product))
            .collect();
        return Err(format!(
            "multiple recognised keyboards found: {}; select a profile",
            names.join(", ")
        ));
    }

    let (profile, product, path) = found.remove(0);
    let c_path = CString::new(path.clone()).map_err(|_| "device path contains NUL".to_owned())?;
    let dev = api
        .open_path(&c_path)
        .map_err(|err| format!("opening {}: {err}", profile.name))?;
    Ok((api, dev, profile, product, path))
}

fn open_selected_retry(
    profile_key: Option<&str>,
) -> Result<(HidApi, HidDevice, Profile, String, String), String> {
    let mut last = String::new();
    for _ in 0..24 {
        match open_selected(profile_key) {
            Ok(found) => return Ok(found),
            Err(err) => last = err,
        }
        sleep(Duration::from_millis(250));
    }
    Err(format!("keyboard did not reappear: {last}"))
}

fn read_block(dev: &HidDevice, op: u8, size: usize) -> Result<Vec<u8>, String> {
    let mut req = [0u8; REPORT_LEN];
    req[0] = REPORT_ID;
    req[1] = 0x80 | op;
    req[2] = 0;
    req[3] = 0;
    req[4] = 1;
    req[5] = 0;
    req[6] = (size & 0xFF) as u8;
    req[7] = (size >> 8) as u8;
    dev.send_feature_report(&req)
        .map_err(|err| format!("read request 0x{:02X}: {err}", op))?;
    sleep(Duration::from_millis(30));
    let mut buf = [0u8; REPORT_LEN];
    buf[0] = REPORT_ID;
    let n = dev
        .get_feature_report(&mut buf)
        .map_err(|err| format!("read reply 0x{:02X}: {err}", op))?;
    if n < 8 + size {
        return Err(format!("short reply to 0x{op:02X}: {n} bytes"));
    }
    if buf[0] == REPORT_ID && (buf[1] & 0x7F) == op {
        Ok(buf[8..8 + size].to_vec())
    } else if (buf[0] & 0x7F) == op {
        Ok(buf[7..7 + size].to_vec())
    } else {
        Err(format!(
            "unexpected reply to 0x{op:02X}: {}",
            buf[..16]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ))
    }
}

fn write_block(dev: &HidDevice, op: u8, body: &[u8]) -> Result<(), String> {
    if body.len() > REPORT_LEN - 8 {
        return Err(format!("block too large: {} bytes", body.len()));
    }
    let mut out = [0u8; REPORT_LEN];
    out[0] = REPORT_ID;
    out[1] = op;
    out[2] = 0;
    out[3] = 0;
    out[4] = 1;
    out[5] = 0;
    out[6] = (body.len() & 0xFF) as u8;
    out[7] = (body.len() >> 8) as u8;
    out[8..8 + body.len()].copy_from_slice(body);
    dev.send_feature_report(&out)
        .map_err(|err| format!("write 0x{op:02X}: {err}"))?;
    Ok(())
}

fn read_lighting_with_retry(dev: &HidDevice) -> Result<Vec<u8>, String> {
    let mut last = String::new();
    for _ in 0..20 {
        match read_block(dev, 0x04, lighting::LIGHTING_SIZE) {
            Ok(body) => return Ok(body),
            Err(err) => last = err,
        }
        sleep(Duration::from_millis(250));
    }
    Err(last)
}

pub struct DeviceHandle {
    _api: HidApi,
    pub dev: HidDevice,
    pub profile: Profile,
}

impl DeviceHandle {
    pub fn read_lighting(&self) -> Result<Vec<u8>, String> {
        read_lighting_with_retry(&self.dev)
    }

    pub fn write_realtime(&self, frame: &[u8]) -> Result<(), String> {
        write_block(&self.dev, 0x08, frame)
    }
}

pub fn open(profile_key: Option<&str>) -> Result<DeviceHandle, String> {
    let (api, dev, profile, _product, _path) = open_selected_retry(profile_key)?;
    Ok(DeviceHandle {
        _api: api,
        dev,
        profile,
    })
}

fn read_state_once(profile_key: Option<&str>) -> Result<DeviceState, String> {
    let (_api, dev, profile, product, path) = open_selected_retry(profile_key)?;
    let lighting_raw = read_block(&dev, 0x04, lighting::LIGHTING_SIZE)?;
    let lighting = lighting::parse(&lighting_raw)?;
    let colour_raw = read_block(&dev, 0x0A, lighting::COLOUR_SIZE).unwrap_or_default();
    let keymap_raw = read_block(&dev, 0x03, KEYMAP_SIZE)?;
    Ok(DeviceState {
        profile,
        product,
        path,
        lighting_raw,
        lighting,
        colour_raw,
        keymap_raw,
    })
}

pub fn read_state(profile_key: Option<&str>) -> Result<DeviceState, String> {
    let mut last = String::new();
    for _ in 0..12 {
        match read_state_once(profile_key) {
            Ok(state) => return Ok(state),
            Err(err) => last = err,
        }
        sleep(Duration::from_millis(250));
    }
    Err(last)
}

pub fn write_lighting(profile_key: Option<&str>, body: &[u8]) -> Result<DeviceState, String> {
    let (_api, dev, _profile, _product, _path) = open_selected_retry(profile_key)?;
    write_block(&dev, 0x04, body)?;
    sleep(Duration::from_millis(100));
    drop(dev);
    let (_api2, dev2, profile2, product2, path2) = open_selected_retry(profile_key)?;
    let lighting_raw = read_lighting_with_retry(&dev2)?;
    let lighting = lighting::parse(&lighting_raw)?;
    let colour_raw = read_block(&dev2, 0x0A, lighting::COLOUR_SIZE).unwrap_or_default();
    let keymap_raw = read_block(&dev2, 0x03, KEYMAP_SIZE).unwrap_or_default();
    Ok(DeviceState {
        keymap_raw,
        profile: profile2,
        product: product2,
        path: path2,
        lighting_raw,
        lighting,
        colour_raw,
    })
}

pub fn set_brightness(profile_key: Option<&str>, delta: i8) -> Result<DeviceState, String> {
    let (_api, dev, profile, product, path) = open_selected_retry(profile_key)?;
    let before = read_lighting_with_retry(&dev)?;
    let state = lighting::parse(&before)?;
    let brightness = state.brightness.unwrap_or(3);
    let value = if delta >= 0 {
        (brightness + delta as u8).min(5)
    } else {
        brightness.saturating_sub((-delta) as u8).max(1)
    };
    let after = lighting::edit(&before, None, Some(value), None, None, None, None, None)?;
    write_block(&dev, 0x04, &after)?;
    sleep(Duration::from_millis(100));
    drop(dev);
    let (_api2, dev2, _profile2, _product2, _path2) = open_selected_retry(profile_key)?;
    let lighting_raw = read_lighting_with_retry(&dev2)?;
    let lighting = lighting::parse(&lighting_raw)?;
    let colour_raw = read_block(&dev2, 0x0A, lighting::COLOUR_SIZE).unwrap_or_default();
    let keymap_raw = read_block(&dev2, 0x03, KEYMAP_SIZE).unwrap_or_default();
    Ok(DeviceState {
        profile,
        product,
        path,
        lighting_raw,
        lighting,
        colour_raw,
        keymap_raw,
    })
}

pub fn set_side(
    profile_key: Option<&str>,
    flag: u8,
    mode: u8,
    colour: u8,
) -> Result<DeviceState, String> {
    let (_api, dev, profile, product, path) = open_selected_retry(profile_key)?;
    if !profile.side_light {
        return Err(format!("{} has no side-light zone", profile.name));
    }
    let before = read_lighting_with_retry(&dev)?;
    let after = lighting::edit(
        &before,
        None,
        None,
        None,
        None,
        Some(flag),
        Some(mode),
        Some(colour),
    )?;
    write_block(&dev, 0x04, &after)?;
    sleep(Duration::from_millis(100));
    drop(dev);
    let (_api2, dev2, _, _, _) = open_selected_retry(profile_key)?;
    let lighting_raw = read_lighting_with_retry(&dev2)?;
    let lighting = lighting::parse(&lighting_raw)?;
    let colour_raw = read_block(&dev2, 0x0A, lighting::COLOUR_SIZE).unwrap_or_default();
    let keymap_raw = read_block(&dev2, 0x03, KEYMAP_SIZE).unwrap_or_default();
    Ok(DeviceState {
        profile,
        product,
        path,
        lighting_raw,
        lighting,
        colour_raw,
        keymap_raw,
    })
}

#[allow(dead_code)]
pub fn apply_lighting(
    profile_key: Option<&str>,
    mode: Option<u8>,
    brightness: Option<u8>,
    speed: Option<u8>,
    rainbow: Option<bool>,
    side_flag: Option<u8>,
    side_mode: Option<u8>,
    side_colour: Option<u8>,
) -> Result<DeviceState, String> {
    let (_api, dev, profile, product, path) = open_selected_retry(profile_key)?;
    let before = read_lighting_with_retry(&dev)?;
    let after = lighting::edit(
        &before,
        mode,
        brightness,
        speed,
        rainbow,
        side_flag,
        side_mode,
        side_colour,
    )?;
    write_block(&dev, 0x04, &after)?;
    sleep(Duration::from_millis(100));
    drop(dev);
    let (_api2, dev2, _, _, _) = open_selected_retry(profile_key)?;
    let lighting_raw = read_lighting_with_retry(&dev2)?;
    let lighting = lighting::parse(&lighting_raw)?;
    let colour_raw = read_block(&dev2, 0x0A, lighting::COLOUR_SIZE).unwrap_or_default();
    let keymap_raw = read_block(&dev2, 0x03, KEYMAP_SIZE).unwrap_or_default();
    Ok(DeviceState {
        profile,
        product,
        path,
        lighting_raw,
        lighting,
        colour_raw,
        keymap_raw,
    })
}

pub fn write_macro(
    profile_key: Option<&str>,
    name: &str,
    text: &str,
) -> Result<DeviceState, String> {
    let body = macros::build_macro(name, text, macros::DEFAULT_DELAY, macros::DEFAULT_TAP_DELAY)?;
    let (_api, dev, _profile, _product, _path) = open_selected_retry(profile_key)?;
    write_block(&dev, 0x05, &body)?;
    sleep(Duration::from_millis(120));
    drop(dev);
    let (_api2, dev2, _profile2, _product2, _path2) = open_selected_retry(profile_key)?;
    let back = read_block(&dev2, 0x05, body.len())?;
    if back != body {
        return Err("macro readback does not match the body written".to_owned());
    }
    drop(dev2);
    read_state(profile_key)
}

pub fn write_keymap(profile_key: Option<&str>, body: &[u8]) -> Result<DeviceState, String> {
    if body.len() != KEYMAP_SIZE {
        return Err(format!("keymap body must be {KEYMAP_SIZE} bytes"));
    }
    let (_api, dev, _profile, _product, _path) = open_selected_retry(profile_key)?;
    write_block(&dev, 0x03, body)?;
    sleep(Duration::from_millis(100));
    drop(dev);
    read_state(profile_key)
}

pub fn set_keymap_cell(
    profile_key: Option<&str>,
    index: usize,
    code: [u8; 4],
) -> Result<DeviceState, String> {
    let (_api, dev, _profile, _product, _path) = open_selected_retry(profile_key)?;
    let mut body = read_block(&dev, 0x03, KEYMAP_SIZE)?;
    let offset = index * 4;
    if offset + 4 > body.len() {
        return Err(format!("key index {index} is outside the keymap"));
    }
    body[offset..offset + 4].copy_from_slice(&code);
    write_block(&dev, 0x03, &body)?;
    sleep(Duration::from_millis(100));
    drop(dev);
    read_state(profile_key)
}

#[allow(dead_code)]
pub fn read_keymap(profile_key: Option<&str>) -> Result<Vec<u8>, String> {
    let (_api, dev, _profile, _product, _path) = open_selected(profile_key)?;
    read_block(&dev, 0x03, KEYMAP_SIZE)
}
