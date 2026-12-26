//! Native live music visualiser for the KEMOVE main LED matrix.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::audio::{self, Snapshot, BANDS};
use crate::device::{self, Profile};

pub const FRAME_BYTES: usize = 378;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Design {
    Bars,
    Mirror,
    Peak,
    Pulse,
    Psychedelic,
}

pub const DESIGNS: &[(&str, Design)] = &[
    ("Bars", Design::Bars),
    ("Mirror", Design::Mirror),
    ("Peak", Design::Peak),
    ("Pulse", Design::Pulse),
    ("Psychedelic", Design::Psychedelic),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Palette {
    App,
    Rainbow,
    Fire,
    Ice,
}

pub const PALETTES: &[(&str, Palette)] = &[
    ("App", Palette::App),
    ("Rainbow", Palette::Rainbow),
    ("Fire", Palette::Fire),
    ("Ice", Palette::Ice),
];

const APP_STOPS: [[u8; 3]; 14] = [
    [0, 195, 255],
    [0, 199, 255],
    [0, 208, 255],
    [0, 221, 255],
    [0, 242, 255],
    [0, 255, 233],
    [0, 255, 178],
    [0, 255, 64],
    [94, 255, 0],
    [208, 255, 0],
    [255, 238, 0],
    [255, 204, 0],
    [255, 187, 0],
    [255, 149, 0],
];
const RAINBOW_STOPS: [[u8; 3]; 4] = [[0, 255, 255], [0, 255, 0], [255, 255, 0], [255, 128, 0]];
const FIRE_STOPS: [[u8; 3]; 3] = [[255, 0, 0], [255, 128, 0], [255, 255, 0]];
const ICE_STOPS: [[u8; 3]; 3] = [[0, 0, 255], [0, 255, 255], [255, 255, 255]];

fn sample(stops: &[[u8; 3]], t: f32) -> [u8; 3] {
    if stops.is_empty() {
        return [0, 0, 0];
    }
    if stops.len() == 1 {
        return stops[0];
    }
    let t = t.rem_euclid(1.0) * (stops.len() - 1) as f32;
    let index = (t as usize).min(stops.len() - 2);
    let fraction = t - index as f32;
    let a = stops[index];
    let b = stops[index + 1];
    [0, 1, 2].map(|channel| {
        (a[channel] as f32 + (b[channel] as f32 - a[channel] as f32) * fraction) as u8
    })
}

fn sample_palette(palette: Palette, t: f32) -> [u8; 3] {
    let stops: &[[u8; 3]] = match palette {
        Palette::App => &APP_STOPS,
        Palette::Rainbow => &RAINBOW_STOPS,
        Palette::Fire => &FIRE_STOPS,
        Palette::Ice => &ICE_STOPS,
    };
    sample(stops, t)
}

fn geometry(profile: Profile) -> (usize, usize, usize, bool) {
    if profile.key == "k61se" {
        (14, 5, 1, false) // cols, rows, cell base, rgb order
    } else {
        (18, 6, 0, true)
    }
}

fn put(frame: &mut [u8], cell: usize, rgb: [u8; 3], rgb_order: bool) {
    let offset = cell * 3;
    if offset + 3 > frame.len() {
        return;
    }
    let bytes = if rgb_order {
        rgb
    } else {
        [rgb[1], rgb[0], rgb[2]]
    };
    frame[offset..offset + 3].copy_from_slice(&bytes);
}

fn level(snapshot: &Snapshot, col: usize, cols: usize) -> f32 {
    let source = if cols <= 1 {
        0
    } else {
        col * (BANDS - 1) / (cols - 1)
    };
    snapshot.bands[source.min(BANDS - 1)]
}

fn render(
    profile: Profile,
    design: Design,
    palette: Palette,
    snapshot: &Snapshot,
    phase: f32,
    peaks: &mut [f32; BANDS],
) -> Vec<u8> {
    let (cols, rows, base, rgb_order) = geometry(profile);
    let mut frame = vec![0u8; FRAME_BYTES];
    let bass = snapshot.bass;

    match design {
        Design::Pulse => {
            if bass <= 0.0 {
                return frame;
            }
            for col in 0..cols {
                for row in 0..rows {
                    let mut rgb = sample_palette(palette, col as f32 / (cols - 1) as f32);
                    for channel in &mut rgb {
                        *channel = (*channel as f32 * (0.6 + 0.4 * bass)) as u8;
                    }
                    put(&mut frame, base + 6 * col + row, rgb, rgb_order);
                }
            }
        }
        Design::Psychedelic => {
            if snapshot.bands.iter().cloned().fold(0.0f32, f32::max) <= 0.01 {
                return frame;
            }
            let level = snapshot.bands.iter().sum::<f32>() / BANDS as f32;
            let energy = snapshot.bands.iter().cloned().fold(0.0f32, f32::max);
            for col in 0..cols {
                let x = (col as f32 - (cols - 1) as f32 / 2.0) / (cols as f32 / 2.0);
                for row in 0..rows {
                    let y = (row as f32 - (rows - 1) as f32 / 2.0) / (rows as f32 / 2.0);
                    let v = (x * 4.0 + phase).sin()
                        + (y * 3.0 - phase * 0.8).sin()
                        + ((x + y) * 5.0 + phase * 1.2).sin();
                    let color_t = (v / 6.0 + 0.5 + phase * 0.05) % 1.0;
                    let mut rgb = sample_palette(palette, color_t);
                    let intensity = (0.2 + 0.8 * (0.5 * level + 0.5 * energy)).min(1.0);
                    for channel in &mut rgb {
                        *channel = (*channel as f32 * intensity) as u8;
                    }
                    put(&mut frame, base + 6 * col + row, rgb, rgb_order);
                }
            }
        }
        Design::Bars | Design::Mirror | Design::Peak => {
            let mut display = [0f32; 18];
            if design == Design::Mirror {
                let centre = (cols - 1) as f32 / 2.0;
                for col in 0..cols {
                    let distance = (col as f32 - centre).abs().round() as usize;
                    let band = distance.min(cols / 2 - 1);
                    display[col] = level(snapshot, band * 2, cols).max(level(
                        snapshot,
                        (band * 2 + 1).min(cols - 1),
                        cols,
                    ));
                }
            } else {
                for col in 0..cols {
                    display[col] = level(snapshot, col, cols);
                }
            }
            for col in 0..cols {
                let value = display[col];
                let height = (value * rows as f32).round() as usize;
                let top = rows.saturating_sub(height);
                for row in top..rows {
                    let mut rgb = sample_palette(palette, col as f32 / (cols - 1) as f32);
                    let shade = if height > 1 {
                        1.0 - 0.5 * ((row - top) as f32 / (height - 1) as f32)
                    } else {
                        1.0
                    };
                    for channel in &mut rgb {
                        *channel = (*channel as f32 * shade) as u8;
                    }
                    put(&mut frame, base + 6 * col + row, rgb, rgb_order);
                }
                if design == Design::Peak {
                    let peak = peaks[col];
                    if value > peak {
                        peaks[col] = value;
                    } else {
                        peaks[col] = (peak - 0.025).max(0.0);
                    }
                    let peak_row = rows.saturating_sub((peaks[col] * rows as f32).round() as usize);
                    if peaks[col] > 0.04 && peak_row < rows {
                        put(
                            &mut frame,
                            base + 6 * col + peak_row,
                            [255, 255, 255],
                            rgb_order,
                        );
                    }
                }
            }
        }
    }
    frame
}

pub fn run(
    profile_key: Option<&'static str>,
    design: Design,
    palette: Palette,
    stop: Arc<AtomicBool>,
    started: impl FnOnce() + Send,
) -> Result<(), String> {
    let mut handle = device::open(profile_key)?;
    let profile = handle.profile;
    let baseline = handle.read_lighting()?;
    let audio = audio::Audio::start();
    let mut peaks = [0f32; BANDS];
    let mut started: Option<Box<dyn FnOnce() + Send>> = Some(Box::new(started));
    let start = Instant::now();

    let result = (|| loop {
        if stop.load(Ordering::Relaxed) {
            break Ok(());
        }
        if let Some(error) = audio.error() {
            return Err(error);
        }
        let snapshot = audio.snapshot(1.0);
        let frame = render(
            profile,
            design,
            palette,
            &snapshot,
            start.elapsed().as_secs_f32(),
            &mut peaks,
        );
        if handle.write_realtime(&frame).is_err() {
            match device::open(Some(profile.key)) {
                Ok(replacement) => handle = replacement,
                Err(open_error) => return Err(format!("music write failed: {open_error}")),
            }
        } else if let Some(callback) = started.take() {
            callback();
        }
        sleep(Duration::from_millis(40));
    })();

    drop(audio);
    drop(handle);
    let restore = device::write_lighting(profile_key, &baseline);
    match (result, restore) {
        (Ok(()), Ok(_)) => Ok(()),
        (Err(error), _) => Err(error),
        (Ok(()), Err(error)) => Err(format!("lighting restore failed: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{K61SE, K87};

    #[test]
    fn k87_fire_bars_use_rgb_wire_order() {
        let snapshot = Snapshot {
            bands: [1.0; BANDS],
            bass: 1.0,
        };
        let mut peaks = [0.0; BANDS];
        let frame = render(K87, Design::Bars, Palette::Fire, &snapshot, 0.0, &mut peaks);
        assert_eq!(frame.len(), FRAME_BYTES);
        assert_eq!(&frame[0..3], &[255, 0, 0]);
    }

    #[test]
    fn k61se_fire_bars_use_grb_wire_order() {
        let snapshot = Snapshot {
            bands: [1.0; BANDS],
            bass: 1.0,
        };
        let mut peaks = [0.0; BANDS];
        let frame = render(
            K61SE,
            Design::Bars,
            Palette::Fire,
            &snapshot,
            0.0,
            &mut peaks,
        );
        // cell 1 (base 1) is the first lit cell on the K61SE
        assert_eq!(&frame[3..6], &[0, 255, 0]);
    }

    #[test]
    fn silence_renders_dark() {
        let snapshot = Snapshot::default();
        let mut peaks = [0.0; BANDS];
        let frame = render(
            K87,
            Design::Psychedelic,
            Palette::Rainbow,
            &snapshot,
            0.0,
            &mut peaks,
        );
        assert!(frame.iter().all(|value| *value == 0));
    }
}
