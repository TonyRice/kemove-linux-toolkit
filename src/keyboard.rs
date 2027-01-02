//! Cairo-drawn keyboard preview.

use std::cell::RefCell;
use std::rc::Rc;

use relm4::gtk;
use relm4::gtk::cairo;
use relm4::gtk::prelude::*;

use crate::layout::{self, Layout};

#[derive(Default)]
pub struct KeyboardPreview {
    profile: Option<String>,
    mode: u8,
    brightness: u8,
    rainbow: bool,
    layout: Option<Layout>,
    selected: Option<usize>,
    phase: f64,
}

impl KeyboardPreview {
    pub fn update(
        &mut self,
        profile: Option<&str>,
        mode: u8,
        brightness: Option<u8>,
        rainbow: Option<bool>,
    ) {
        if self.profile.as_deref() != profile {
            self.profile = profile.map(str::to_owned);
            self.layout = profile.and_then(layout::load);
        }
        self.mode = mode;
        self.brightness = brightness.unwrap_or(3);
        self.rainbow = rainbow.unwrap_or(false);
    }

    pub fn set_selected(&mut self, index: Option<usize>) {
        self.selected = index;
    }

    fn advance(&mut self, dt: f64) {
        self.phase = (self.phase + dt) % 1000.0;
    }

    pub fn key_label(&self, index: usize) -> String {
        self.layout
            .as_ref()
            .and_then(|layout| layout.keys.iter().find(|key| key.index == index))
            .map(|key| key.name.clone())
            .unwrap_or_else(|| format!("key {index}"))
    }

    pub fn hit_test(&self, x: f64, y: f64, width: i32, height: i32) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        let pad = 18.0;
        let scale = ((width as f64 - 2.0 * pad) / layout.width as f64)
            .min((height as f64 - 2.0 * pad) / layout.height as f64)
            .max(0.01);
        let ox = (width as f64 - layout.width as f64 * scale) / 2.0;
        let oy = (height as f64 - layout.height as f64 * scale) / 2.0;
        for key in layout.keys.iter().rev() {
            let kx = ox + key.rect[0] as f64 * scale;
            let ky = oy + key.rect[1] as f64 * scale;
            let kw = key.rect[2] as f64 * scale;
            let kh = key.rect[3] as f64 * scale;
            if x >= kx && x <= kx + kw && y >= ky && y <= ky + kh {
                return Some(key.index);
            }
        }
        None
    }
}

fn rounded_rect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    let _ = cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    let _ = cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    let _ = cr.arc(
        x + r,
        y + h - r,
        r,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    let _ = cr.arc(
        x + r,
        y + r,
        r,
        std::f64::consts::PI,
        3.0 * std::f64::consts::FRAC_PI_2,
    );
    cr.close_path();
}

fn rainbow(t: f64) -> (f64, f64, f64) {
    let h = (t.rem_euclid(1.0) * 6.0) as i32;
    let f = t.rem_euclid(1.0) * 6.0 - h as f64;
    let (r, g, b) = match h % 6 {
        0 => (1.0, f, 0.0),
        1 => (1.0 - f, 1.0, 0.0),
        2 => (0.0, 1.0, f),
        3 => (0.0, 1.0 - f, 1.0),
        4 => (f, 0.0, 1.0),
        _ => (1.0, 0.0, 1.0 - f),
    };
    (r, g, b)
}

pub fn draw(preview: &KeyboardPreview, cr: &cairo::Context, width: i32, height: i32) {
    let (w, h) = (width as f64, height as f64);
    cr.set_source_rgb(0.045, 0.050, 0.065);
    let _ = cr.paint();
    rounded_rect(cr, 4.0, 4.0, (w - 8.0).max(0.0), (h - 8.0).max(0.0), 16.0);
    cr.set_source_rgba(0.070, 0.080, 0.105, 1.0);
    let _ = cr.fill_preserve();
    cr.set_source_rgba(0.16, 0.20, 0.27, 0.9);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
    let Some(layout) = &preview.layout else {
        cr.set_source_rgb(0.65, 0.69, 0.78);
        cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(16.0);
        let _ = cr.move_to(24.0, 40.0);
        let _ = cr.show_text("No keyboard layout loaded");
        return;
    };
    let pad = 18.0;
    let scale = ((w - 2.0 * pad) / layout.width as f64)
        .min((h - 2.0 * pad) / layout.height as f64)
        .max(0.01);
    let ox = (w - layout.width as f64 * scale) / 2.0;
    let oy = (h - layout.height as f64 * scale) / 2.0;
    let pulse = if preview.mode == 2 {
        0.82 + 0.18 * (preview.phase * std::f64::consts::TAU).sin()
    } else {
        1.0
    };
    let level = (preview.brightness as f64 / 5.0).clamp(0.15, 1.0) * pulse;

    for key in &layout.keys {
        let x = ox + key.rect[0] as f64 * scale;
        let y = oy + key.rect[1] as f64 * scale;
        let kw = key.rect[2] as f64 * scale;
        let kh = key.rect[3] as f64 * scale;
        let (r, g, b) = if preview.mode == 0 {
            (0.12, 0.14, 0.17)
        } else if preview.rainbow || matches!(preview.mode, 3 | 5 | 8..=13 | 16 | 17) {
            rainbow(
                (key.rect[0] as f64 / layout.width as f64
                    + key.rect[1] as f64 / layout.height as f64 * 0.4)
                    % 1.0,
            )
        } else {
            (0.95, 0.52, 0.18)
        };
        let selected = preview.selected == Some(key.index);
        if selected {
            rounded_rect(cr, x - 2.0, y - 2.0, kw + 4.0, kh + 4.0, 0.18 * kh);
            cr.set_source_rgba(0.2, 0.88, 0.48, 0.35);
            let _ = cr.fill();
        }
        rounded_rect(cr, x, y, kw, kh, 0.15 * kh);
        cr.set_source_rgba(r * level, g * level, b * level, 0.95);
        let _ = cr.fill_preserve();
        if selected {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
            cr.set_line_width(2.0);
        } else {
            cr.set_source_rgba(0.45, 0.50, 0.62, 0.55);
            cr.set_line_width(1.0);
        }
        let _ = cr.stroke();

        if kh > 13.0 && kw > 16.0 {
            cr.set_source_rgba(0.94, 0.96, 1.0, 0.85);
            cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
            cr.set_font_size((kh * 0.28).clamp(7.0, 12.0));
            let label = if key.name.len() > 9 && key.name.chars().all(|c| c.is_ascii_alphabetic()) {
                &key.name[..9]
            } else {
                key.name.as_str()
            };
            let extents = cr.text_extents(label).ok();
            let tx = x + (kw - extents.map(|e| e.width()).unwrap_or(0.0)) / 2.0;
            let ty = y + kh / 2.0 + 4.0;
            let _ = cr.move_to(tx.max(x + 2.0), ty);
            let _ = cr.show_text(label);
        }
    }
}

pub fn make_widget(preview: Rc<RefCell<KeyboardPreview>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(760);
    area.set_content_height(280);
    area.set_hexpand(true);
    area.set_vexpand(false);
    let state = preview.clone();
    area.set_draw_func(move |_area, cr, width, height| {
        let preview = state.borrow();
        draw(&preview, cr, width, height);
    });
    area
}

pub fn start_animation(preview: Rc<RefCell<KeyboardPreview>>, area: gtk::DrawingArea) {
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
        preview.borrow_mut().advance(0.08);
        area.queue_draw();
        gtk::glib::ControlFlow::Continue
    });
}
