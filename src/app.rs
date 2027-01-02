use crate::device::{self, DeviceState};
use crate::keyboard::{self, KeyboardPreview};
use crate::keymap::{self, ActionChoice};
use crate::logging;
use crate::music::{self, DESIGNS, PALETTES};
use crate::settings::{self, Settings};
use crate::startup;
use crate::tray::{self, KemoveTray, TrayStatus};

use relm4::adw;
use relm4::adw::prelude::*;
use relm4::gtk;
use relm4::prelude::*;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const MODE_OPTIONS: &[(u8, &str)] = &[
    (0, "Off"),
    (1, "Solid"),
    (2, "Pulsing"),
    (3, "Rotating"),
    (4, "Typing feedback"),
    (5, "Rainbow pixel"),
    (7, "Typing whole"),
    (8, "Rainbow pulse / rotate"),
    (9, "Rainbow candy"),
    (10, "Rainbow snake"),
    (11, "Rainbow wave"),
    (12, "Typing single"),
    (13, "Wave pulse"),
    (15, "Spinning"),
    (16, "Wave 2"),
    (17, "Pulse 2"),
    (20, "User light"),
];

#[derive(Debug)]
pub enum Msg {
    Refresh,
    WorkerResult(Result<DeviceState, String>, String),
    Brightness(i8),
    SideColour(u8),
    RestoreBaseline,
    SelectKey(usize),
    ApplyKeyAction(usize),
    RestoreKeymap,
    SetMode(u8),
    SetBrightnessLevel(u8),
    SetSpeedLevel(u8),
    SetRainbow(bool),
    WriteMacro(String, String),
    StartMusic,
    StopMusic,
    MusicFinished(Result<(), String>),
    MusicPlaying,
    SetMusicDesign(usize),
    SetMusicPalette(usize),
    AutostartToggled(bool),
    StartMinimizedToggled(bool),
    ShowWindow(Option<String>),
    HideToTray,
    Quit,
    Tick,
}

pub struct AppWidgets {
    device_label: gtk::Label,
    keyboard_area: gtk::DrawingArea,
    preview: Rc<RefCell<KeyboardPreview>>,
    selected_label: gtk::Label,
    action_dropdown: gtk::DropDown,
    apply_key_button: gtk::Button,
    restore_keymap_button: gtk::Button,
    lighting_label: gtk::Label,
    side_label: gtk::Label,
    status_label: gtk::Label,
    status_pill: gtk::Label,
    busy_spinner: gtk::Spinner,
    busy_label: gtk::Label,
    refresh_button: gtk::Button,
    side_buttons: Vec<gtk::Button>,
    effect_buttons: Vec<(u8, gtk::Button)>,
    brightness_dropdown: gtk::DropDown,
    speed_dropdown: gtk::DropDown,
    rainbow_switch: adw::SwitchRow,
    music_status_label: gtk::Label,
    music_start_button: gtk::Button,
    music_stop_button: gtk::Button,
    music_design_buttons: Vec<(usize, gtk::Button)>,
    music_palette_buttons: Vec<(usize, gtk::Button)>,
    macro_status_label: gtk::Label,
    autostart_switch: adw::SwitchRow,
    start_minimized_switch: adw::SwitchRow,
    syncing: Rc<Cell<bool>>,
    log_buffer: gtk::TextBuffer,
}

struct MusicSession {
    stop: Arc<AtomicBool>,
    join: JoinHandle<()>,
}

pub struct AppModel {
    window: adw::ApplicationWindow,
    state: Option<DeviceState>,
    baseline: Option<Vec<u8>>,
    busy: bool,
    status: Option<(String, bool)>,
    logs: Vec<String>,
    settings: Settings,
    last_refresh: Instant,
    tray_handle: Option<ksni::blocking::Handle<KemoveTray>>,
    tray_sig: String,
    music: Option<MusicSession>,
    music_design: usize,
    music_palette: usize,
    music_status: String,
    macro_status: String,
    selected_key: Option<usize>,
    actions: Vec<ActionChoice>,
    keymap_baseline: Option<Vec<u8>>,
}

impl AppModel {
    fn profile_key(&self) -> Option<&'static str> {
        self.state.as_ref().map(|state| state.profile.key)
    }

    fn set_status(&mut self, message: impl Into<String>, error: bool) {
        self.status = Some((message.into(), error));
    }

    fn append_log(&mut self, message: impl Into<String>) {
        let message = message.into();
        logging::info(&message);
        self.logs.push(message);
        if self.logs.len() > 300 {
            let drop = self.logs.len() - 300;
            self.logs.drain(0..drop);
        }
    }

    fn append_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        logging::error(&message);
        self.logs.push(message);
        if self.logs.len() > 300 {
            let drop = self.logs.len() - 300;
            self.logs.drain(0..drop);
        }
    }

    fn log_text(&self) -> String {
        let file = logging::tail(400);
        if !file.is_empty() {
            return file;
        }
        if self.logs.is_empty() {
            "No actions yet.\n".to_owned()
        } else {
            let mut text = self.logs.join("\n");
            text.push('\n');
            text
        }
    }

    fn update_tray(&mut self) {
        let status = TrayStatus {
            connected: self.state.is_some(),
            product: self
                .state
                .as_ref()
                .map(|state| state.product.clone())
                .unwrap_or_default(),
            profile: self
                .state
                .as_ref()
                .map(|state| state.profile.name.to_owned())
                .unwrap_or_default(),
        };
        let signature = format!("{status:?}");
        if signature == self.tray_sig {
            return;
        }
        self.tray_sig = signature;
        if let Some(handle) = &self.tray_handle {
            let _ = handle.update(move |tray| tray.status = status);
        }
    }

    fn run_task(
        &mut self,
        sender: ComponentSender<Self>,
        label: &'static str,
        task: impl FnOnce(Option<&'static str>) -> Result<DeviceState, String> + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = None;
        let profile = self.profile_key();
        let sender = sender.clone();
        std::thread::spawn(move || {
            let result = task(profile);
            sender.input(Msg::WorkerResult(result, label.to_owned()));
        });
    }

    fn present_window(&self) {
        if !self.window.is_visible() {
            self.window.set_visible(true);
        }
        self.window.present();
    }

    fn stop_music(&mut self) {
        if let Some(session) = self.music.take() {
            session.stop.store(true, Ordering::Relaxed);
            let _ = session.join.join();
            self.music_status = "Stopped.".to_owned();
        }
    }
}

fn install_style() {
    let css = r#"
window, .background {
    background-color: #0b0d10;
    color: #e6edf3;
}
.sidebar {
    background-color: #0f1217;
    border-right: 1px solid #1c222c;
    padding: 14px 8px;
}
.sidebar row {
    border-radius: 10px;
    padding: 10px 12px;
    margin: 3px 0;
    color: #9aa7b8;
}
.sidebar row:hover {
    background-color: #151a22;
    color: #e6edf3;
}
.sidebar row:selected {
    background-color: #153d2a;
    color: #35e07a;
}
.brand {
    font-size: 20px;
    font-weight: 800;
    color: #35e07a;
}
.section-title {
    font-size: 22px;
    font-weight: 700;
    color: #f0f6fc;
}
.card {
    background-color: #12151b;
    border: 1px solid #202632;
    border-radius: 14px;
    padding: 16px;
}
.pill {
    background-color: #13261c;
    color: #35e07a;
    border-radius: 999px;
    padding: 4px 10px;
    font-size: 12px;
    font-weight: 700;
}
.pill-off {
    background-color: #251a1a;
    color: #ff7b7b;
}
.effect-tile {
    background-color: #12151b;
    border: 1px solid #242b38;
    border-radius: 10px;
    padding: 10px 12px;
    color: #dbe4ee;
    font-weight: 600;
}
.effect-tile:hover {
    background-color: #18202a;
}
.effect-tile.active {
    background-color: #153d2a;
    border-color: #35e07a;
    color: #35e07a;
}
.error { color: #ff7b7b; }
.success { color: #35e07a; }
"#;
    let provider = gtk::CssProvider::new();
    provider.load_from_string(css);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

impl SimpleComponent for AppModel {
    type Init = bool;
    type Input = Msg;
    type Output = ();
    type Widgets = AppWidgets;
    type Root = adw::ApplicationWindow;

    fn init_root() -> Self::Root {
        adw::ApplicationWindow::builder()
            .title("Kemove")
            .default_width(860)
            .default_height(720)
            .build()
    }

    fn init(
        start_hidden: Self::Init,
        root: Self::Root,
        sender: ComponentSender<Self>,
    ) -> ComponentParts<Self> {
        install_style();
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
        let settings = settings::load();
        let syncing = Rc::new(Cell::new(false));

        let device_label = gtk::Label::new(Some("No keyboard detected"));
        device_label.set_wrap(true);
        device_label.set_xalign(0.0);
        device_label.add_css_class("title-3");

        let preview = Rc::new(RefCell::new(KeyboardPreview::default()));
        let keyboard_area = keyboard::make_widget(preview.clone());
        keyboard::start_animation(preview.clone(), keyboard_area.clone());
        let actions = keymap::common_actions();
        let action_names: Vec<&str> = actions.iter().map(|action| action.label.as_str()).collect();
        let selected_label = gtk::Label::new(Some("Select a key in the preview to remap it"));
        selected_label.set_wrap(true);
        selected_label.set_xalign(0.0);
        let action_dropdown = gtk::DropDown::from_strings(&action_names);
        let apply_key_button = gtk::Button::with_label("Apply key action");
        apply_key_button.set_sensitive(false);
        let restore_keymap_button = gtk::Button::with_label("Restore captured keymap");
        let key_edit_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        key_edit_row.append(&action_dropdown);
        key_edit_row.append(&apply_key_button);
        key_edit_row.append(&restore_keymap_button);

        {
            let click = gtk::GestureClick::new();
            let preview_click = preview.clone();
            let sender_click = sender.clone();
            click.connect_pressed(move |gesture, _n, x, y| {
                let Some(area) = gesture.widget() else {
                    return;
                };
                if let Some(index) =
                    preview_click
                        .borrow()
                        .hit_test(x, y, area.width(), area.height())
                {
                    sender_click.input(Msg::SelectKey(index));
                }
            });
            keyboard_area.add_controller(click);
        }
        {
            let sender = sender.clone();
            let dropdown = action_dropdown.clone();
            apply_key_button.connect_clicked(move |_| {
                sender.input(Msg::ApplyKeyAction(dropdown.selected() as usize));
            });
        }
        {
            let sender = sender.clone();
            restore_keymap_button.connect_clicked(move |_| sender.input(Msg::RestoreKeymap));
        }

        let lighting_label = gtk::Label::new(Some("Lighting: —"));
        lighting_label.set_wrap(true);
        lighting_label.set_xalign(0.0);

        let side_label = gtk::Label::new(Some("Side strip: —"));
        side_label.set_wrap(true);
        side_label.set_xalign(0.0);

        let status_label = gtk::Label::new(None);
        status_label.set_wrap(true);
        status_label.set_xalign(0.0);
        status_label.set_visible(false);
        status_label.set_margin_start(18);
        status_label.set_margin_end(18);
        status_label.set_margin_top(6);
        status_label.set_margin_bottom(6);

        let overview = gtk::Box::new(gtk::Orientation::Vertical, 18);
        overview.set_margin_top(24);
        overview.set_margin_bottom(24);
        overview.set_margin_start(24);
        overview.set_margin_end(24);
        overview.append(&device_label);
        overview.append(&lighting_label);
        overview.append(&side_label);
        overview.append(&keyboard_area);
        overview.append(&selected_label);
        overview.append(&key_edit_row);

        let brightness_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let dim = gtk::Button::with_label("Brightness −");
        let bright = gtk::Button::with_label("Brightness +");
        brightness_box.append(&dim);
        brightness_box.append(&bright);
        overview.append(&brightness_box);
        {
            let sender = sender.clone();
            dim.connect_clicked(move |_| sender.input(Msg::Brightness(-1)));
        }
        {
            let sender = sender.clone();
            bright.connect_clicked(move |_| sender.input(Msg::Brightness(1)));
        }

        let side_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let mut side_buttons = Vec::new();
        for (label, colour) in [("Side red", 0u8), ("Side blue", 2u8)] {
            let button = gtk::Button::with_label(label);
            let sender = sender.clone();
            button.connect_clicked(move |_| sender.input(Msg::SideColour(colour)));
            side_box.append(&button);
            side_buttons.push(button);
        }
        overview.append(&side_box);

        let restore = gtk::Button::with_label("Restore captured lighting");
        let sender_restore = sender.clone();
        restore.connect_clicked(move |_| sender_restore.input(Msg::RestoreBaseline));
        overview.append(&restore);

        let lighting_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        lighting_page.set_margin_top(24);
        lighting_page.set_margin_bottom(24);
        lighting_page.set_margin_start(24);
        lighting_page.set_margin_end(24);
        let lighting_title = gtk::Label::new(Some("Lighting"));
        lighting_title.add_css_class("section-title");
        lighting_title.set_xalign(0.0);
        lighting_page.append(&lighting_title);

        let effect_grid = gtk::Grid::new();
        effect_grid.set_column_spacing(8);
        effect_grid.set_row_spacing(8);
        effect_grid.set_column_homogeneous(true);
        let mut effect_buttons = Vec::new();
        for (index, (mode, name)) in MODE_OPTIONS.iter().enumerate() {
            let button = gtk::Button::with_label(name);
            button.add_css_class("effect-tile");
            let sender = sender.clone();
            let mode = *mode;
            button.connect_clicked(move |_| sender.input(Msg::SetMode(mode)));
            effect_grid.attach(&button, (index % 2) as i32, (index / 2) as i32, 1, 1);
            effect_buttons.push((mode, button));
        }
        let brightness_dropdown = gtk::DropDown::from_strings(&["1", "2", "3", "4", "5"]);
        let speed_dropdown = gtk::DropDown::from_strings(&["1", "2", "3", "4", "5"]);
        let brightness_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        brightness_row.append(&gtk::Label::new(Some("Brightness")));
        brightness_row.append(&brightness_dropdown);
        let speed_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        speed_row.append(&gtk::Label::new(Some("Speed")));
        speed_row.append(&speed_dropdown);
        let rainbow_switch = adw::SwitchRow::new();
        rainbow_switch.set_title("Rainbow flag");
        rainbow_switch.set_subtitle("Use the firmware rainbow renderer for the active effect");
        lighting_page.append(&effect_grid);
        lighting_page.append(&brightness_row);
        lighting_page.append(&speed_row);
        lighting_page.append(&rainbow_switch);
        {
            let sender = sender.clone();
            let syncing = syncing.clone();
            brightness_dropdown.connect_selected_notify(move |row| {
                if syncing.get() {
                    return;
                }
                sender.input(Msg::SetBrightnessLevel(row.selected() as u8 + 1));
            });
        }
        {
            let sender = sender.clone();
            let syncing = syncing.clone();
            speed_dropdown.connect_selected_notify(move |row| {
                if syncing.get() {
                    return;
                }
                sender.input(Msg::SetSpeedLevel(row.selected() as u8 + 1));
            });
        }
        {
            let sender = sender.clone();
            let syncing = syncing.clone();
            rainbow_switch.connect_active_notify(move |row| {
                if syncing.get() {
                    return;
                }
                sender.input(Msg::SetRainbow(row.is_active()));
            });
        }

        let music_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        music_page.set_margin_top(24);
        music_page.set_margin_bottom(24);
        music_page.set_margin_start(24);
        music_page.set_margin_end(24);
        let music_title = gtk::Label::new(Some("Live music visualiser"));
        music_title.add_css_class("section-title");
        music_title.set_xalign(0.0);
        let music_body = gtk::Label::new(Some(
            "Captures the system speaker mix and streams real-time colour frames to the keyboard.\
             Close the vendor app first. The side strip keeps its current hardware state.",
        ));
        music_body.set_wrap(true);
        music_body.set_xalign(0.0);
        let music_status_label = gtk::Label::new(Some("Stopped."));
        music_status_label.set_wrap(true);
        music_status_label.set_xalign(0.0);

        let design_grid = gtk::Grid::new();
        design_grid.set_column_spacing(8);
        design_grid.set_row_spacing(8);
        design_grid.set_column_homogeneous(true);
        let mut music_design_buttons = Vec::new();
        for (index, (name, _)) in DESIGNS.iter().enumerate() {
            let button = gtk::Button::with_label(name);
            button.add_css_class("effect-tile");
            let sender = sender.clone();
            button.connect_clicked(move |_| sender.input(Msg::SetMusicDesign(index)));
            design_grid.attach(&button, (index % 3) as i32, (index / 3) as i32, 1, 1);
            music_design_buttons.push((index, button));
        }
        let palette_grid = gtk::Grid::new();
        palette_grid.set_column_spacing(8);
        palette_grid.set_row_spacing(8);
        palette_grid.set_column_homogeneous(true);
        let mut music_palette_buttons = Vec::new();
        for (index, (name, _)) in PALETTES.iter().enumerate() {
            let button = gtk::Button::with_label(name);
            button.add_css_class("effect-tile");
            let sender = sender.clone();
            button.connect_clicked(move |_| sender.input(Msg::SetMusicPalette(index)));
            palette_grid.attach(&button, (index % 2) as i32, (index / 2) as i32, 1, 1);
            music_palette_buttons.push((index, button));
        }

        let music_buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let music_start_button = gtk::Button::with_label("Start music");
        let music_stop_button = gtk::Button::with_label("Stop music");
        music_stop_button.set_sensitive(false);
        music_buttons.append(&music_start_button);
        music_buttons.append(&music_stop_button);

        music_page.append(&music_title);
        music_page.append(&music_body);
        music_page.append(&gtk::Label::new(Some("Design")));
        music_page.append(&design_grid);
        music_page.append(&gtk::Label::new(Some("Palette")));
        music_page.append(&palette_grid);
        music_page.append(&music_buttons);
        music_page.append(&music_status_label);
        {
            let sender = sender.clone();
            music_start_button.connect_clicked(move |_| sender.input(Msg::StartMusic));
        }
        {
            let sender = sender.clone();
            music_stop_button.connect_clicked(move |_| sender.input(Msg::StopMusic));
        }
        let macros_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        macros_page.set_margin_top(24);
        macros_page.set_margin_bottom(24);
        macros_page.set_margin_start(24);
        macros_page.set_margin_end(24);
        let macros_title = gtk::Label::new(Some("Macros"));
        macros_title.add_css_class("section-title");
        macros_title.set_xalign(0.0);
        let macros_body = gtk::Label::new(Some(
            "Create a text macro on the keyboard, then bind a key to Macro 1 from the keymap editor.",
        ));
        macros_body.set_wrap(true);
        macros_body.set_xalign(0.0);
        let macro_name_entry = gtk::Entry::new();
        macro_name_entry.set_placeholder_text(Some("Macro name"));
        macro_name_entry.set_text("kemove");
        let macro_text_entry = gtk::Entry::new();
        macro_text_entry.set_placeholder_text(Some("Text to type, e.g. Hello world"));
        let write_macro_button = gtk::Button::with_label("Write macro to keyboard");
        let macro_status_label = gtk::Label::new(Some("No macro written yet."));
        macro_status_label.set_wrap(true);
        macro_status_label.set_xalign(0.0);
        macros_page.append(&macros_title);
        macros_page.append(&macros_body);
        macros_page.append(&macro_name_entry);
        macros_page.append(&macro_text_entry);
        macros_page.append(&write_macro_button);
        macros_page.append(&macro_status_label);
        {
            let sender = sender.clone();
            let name_entry = macro_name_entry.clone();
            let text_entry = macro_text_entry.clone();
            write_macro_button.connect_clicked(move |_| {
                sender.input(Msg::WriteMacro(
                    name_entry.text().to_string(),
                    text_entry.text().to_string(),
                ));
            });
        }

        let settings_page = gtk::Box::new(gtk::Orientation::Vertical, 12);
        settings_page.set_margin_top(24);
        settings_page.set_margin_bottom(24);
        settings_page.set_margin_start(24);
        settings_page.set_margin_end(24);
        let settings_title = gtk::Label::new(Some("Startup"));
        settings_title.add_css_class("section-title");
        settings_title.set_xalign(0.0);
        settings_page.append(&settings_title);

        let autostart_switch = adw::SwitchRow::new();
        autostart_switch.set_title("Start at login");
        autostart_switch.set_subtitle(startup::backend_label());
        autostart_switch.set_active(startup::is_enabled());
        settings_page.append(&autostart_switch);
        {
            let sender = sender.clone();
            let syncing = syncing.clone();
            autostart_switch.connect_active_notify(move |row| {
                if syncing.get() {
                    return;
                }
                sender.input(Msg::AutostartToggled(row.is_active()));
            });
        }

        let start_minimized_switch = adw::SwitchRow::new();
        start_minimized_switch.set_title("Start minimized");
        start_minimized_switch
            .set_subtitle("Hide the window on a normal launch; the tray icon remains");
        start_minimized_switch.set_active(settings.start_minimized);
        settings_page.append(&start_minimized_switch);
        {
            let sender = sender.clone();
            let syncing = syncing.clone();
            start_minimized_switch.connect_active_notify(move |row| {
                if syncing.get() {
                    return;
                }
                sender.input(Msg::StartMinimizedToggled(row.is_active()));
            });
        }

        let logs_page = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let log_path_label = gtk::Label::new(Some(&format!(
            "Log file: {}",
            logging::log_path().display()
        )));
        log_path_label.set_xalign(0.0);
        log_path_label.add_css_class("caption");
        log_path_label.add_css_class("dim-label");
        logs_page.append(&log_path_label);
        logs_page.set_margin_top(12);
        logs_page.set_margin_bottom(12);
        logs_page.set_margin_start(12);
        logs_page.set_margin_end(12);
        let log_buffer = gtk::TextBuffer::new(None);
        let log_view = gtk::TextView::builder()
            .editable(false)
            .cursor_visible(false)
            .monospace(true)
            .wrap_mode(gtk::WrapMode::WordChar)
            .buffer(&log_buffer)
            .build();
        let log_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .child(&log_view)
            .build();
        logs_page.append(&log_scroll);

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_titled(&overview, Some("overview"), "Overview");
        stack.add_titled(&lighting_page, Some("lighting"), "Lighting");
        stack.add_titled(&music_page, Some("music"), "Music");
        stack.add_titled(&macros_page, Some("macros"), "Macros");
        stack.add_titled(&settings_page, Some("settings"), "Settings");
        stack.add_titled(&logs_page, Some("logs"), "Logs");

        let sidebar = gtk::ListBox::new();
        sidebar.add_css_class("sidebar");
        sidebar.set_selection_mode(gtk::SelectionMode::Single);
        sidebar.set_size_request(200, -1);
        for (name, label, icon) in [
            ("overview", "Overview", "input-keyboard-symbolic"),
            ("lighting", "Lighting", "display-brightness-symbolic"),
            ("music", "Music", "audio-speakers-symbolic"),
            ("macros", "Macros", "input-keyboard-symbolic"),
            ("settings", "Settings", "preferences-system-symbolic"),
            ("logs", "Logs", "utilities-terminal-symbolic"),
        ] {
            let row = gtk::ListBoxRow::new();
            let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let image = gtk::Image::from_icon_name(icon);
            image.set_pixel_size(18);
            let text = gtk::Label::new(Some(label));
            text.set_xalign(0.0);
            row_box.append(&image);
            row_box.append(&text);
            row.set_child(Some(&row_box));
            row.set_widget_name(name);
            sidebar.append(&row);
        }
        if let Some(first) = sidebar.row_at_index(0) {
            sidebar.select_row(Some(&first));
        }
        {
            let stack_nav = stack.clone();
            sidebar.connect_row_activated(move |_, row| {
                let name = row.widget_name();
                stack_nav.set_visible_child_name(name.as_str());
            });
        }
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.append(&sidebar);
        body.append(&stack);

        let header = adw::HeaderBar::new();
        let title = gtk::Label::new(Some("KEMOVE"));
        title.add_css_class("brand");
        header.set_title_widget(Some(&title));
        let status_pill = gtk::Label::new(Some("NO KEYBOARD"));
        status_pill.add_css_class("pill");
        status_pill.add_css_class("pill-off");
        header.pack_start(&status_pill);

        let hide_button = gtk::Button::builder()
            .icon_name("window-minimize-symbolic")
            .tooltip_text("Hide to top bar")
            .build();
        header.pack_start(&hide_button);

        let refresh_button = gtk::Button::builder()
            .icon_name("view-refresh-symbolic")
            .tooltip_text("Refresh keyboard state (read-only)")
            .build();
        let busy_spinner = gtk::Spinner::new();
        busy_spinner.set_visible(false);
        let busy_label = gtk::Label::new(None);
        busy_label.add_css_class("caption");
        busy_label.add_css_class("dim-label");
        busy_label.set_visible(false);
        let header_end = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header_end.append(&busy_label);
        header_end.append(&busy_spinner);
        header_end.append(&refresh_button);
        header.pack_end(&header_end);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&status_label);
        content.append(&body);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&content));
        root.set_content(Some(&toolbar));

        {
            let sender = sender.clone();
            refresh_button.connect_clicked(move |_| sender.input(Msg::Refresh));
        }
        {
            let sender = sender.clone();
            hide_button.connect_clicked(move |_| sender.input(Msg::HideToTray));
        }

        let tray_handle = tray::spawn(sender.clone());
        let has_tray = tray_handle.is_some();
        hide_button.set_sensitive(has_tray);
        root.connect_close_request(move |window| {
            if has_tray {
                window.set_visible(false);
                gtk::glib::Propagation::Stop
            } else {
                gtk::glib::Propagation::Proceed
            }
        });

        {
            let tick_sender = sender.clone();
            std::thread::Builder::new()
                .name("kemove-ticker".to_owned())
                .spawn(move || loop {
                    std::thread::sleep(Duration::from_secs(5));
                    tick_sender.input(Msg::Tick);
                })
                .expect("starting kemove ticker");
        }

        let mut model = Self {
            window: root.clone(),
            state: None,
            baseline: None,
            busy: false,
            status: None,
            logs: Vec::new(),
            settings,
            last_refresh: Instant::now() - Duration::from_secs(10),
            tray_handle,
            tray_sig: String::new(),
            music: None,
            music_design: 0,
            music_palette: 2,
            music_status: "Stopped.".to_owned(),
            macro_status: "No macro written yet.".to_owned(),
            selected_key: None,
            actions,
            keymap_baseline: None,
        };

        if start_hidden {
            if has_tray {
                root.set_visible(false);
            } else {
                model.present_window();
            }
        }
        model.run_task(sender.clone(), "Read keyboard state", |profile| {
            device::read_state(profile)
        });

        let widgets = AppWidgets {
            device_label,
            keyboard_area,
            preview,
            selected_label,
            action_dropdown,
            apply_key_button,
            restore_keymap_button,
            lighting_label,
            side_label,
            status_label,
            status_pill,
            busy_spinner,
            busy_label,
            refresh_button,
            side_buttons,
            effect_buttons,
            brightness_dropdown,
            speed_dropdown,
            rainbow_switch,
            music_status_label,
            music_start_button,
            music_stop_button,
            music_design_buttons,
            music_palette_buttons,
            macro_status_label,
            autostart_switch,
            start_minimized_switch,
            syncing,
            log_buffer,
        };
        ComponentParts { model, widgets }
    }

    fn update(&mut self, msg: Self::Input, sender: ComponentSender<Self>) {
        match msg {
            Msg::Refresh => {
                if self.music.is_some() {
                    self.set_status("Stop music before refreshing keyboard state.", true);
                    return;
                }
                if !self.busy {
                    self.run_task(sender, "Read keyboard state", |profile| {
                        device::read_state(profile)
                    });
                }
            }
            Msg::Tick => {
                if self.music.is_none()
                    && !self.busy
                    && self.last_refresh.elapsed() >= Duration::from_secs(10)
                {
                    self.run_task(sender, "Auto refresh", |profile| {
                        device::read_state(profile)
                    });
                }
            }
            Msg::WorkerResult(result, label) => {
                self.busy = false;
                self.last_refresh = Instant::now();
                if label == "Write macro" {
                    self.macro_status = match &result {
                        Ok(_) => "Macro written and verified.".to_owned(),
                        Err(err) => format!("Macro failed: {err}"),
                    };
                }
                match result {
                    Ok(state) => {
                        if self.baseline.is_none() {
                            self.baseline = Some(state.lighting_raw.clone());
                        }
                        if self.keymap_baseline.is_none() {
                            self.keymap_baseline = Some(state.keymap_raw.clone());
                        }
                        if label != "Auto refresh" {
                            self.append_log(format!(
                                "{label}: {} ({})",
                                state.profile.name, state.product
                            ));
                        }
                        self.state = Some(state);
                        self.update_tray();
                        self.set_status(format!("{label} complete."), false);
                    }
                    Err(err) => {
                        self.append_error(format!("{label} failed: {err}"));
                        self.set_status(format!("{label} failed: {err}"), true);
                    }
                }
            }
            Msg::Brightness(delta) => {
                self.run_task(sender, "Change brightness", move |profile| {
                    device::set_brightness(profile, delta)
                });
            }
            Msg::SideColour(colour) => {
                self.run_task(sender, "Set side colour", move |profile| {
                    device::set_side(profile, 1, 3, colour)
                });
            }
            Msg::RestoreBaseline => {
                if let Some(baseline) = self.baseline.clone() {
                    self.run_task(sender, "Restore captured lighting", move |profile| {
                        device::write_lighting(profile, &baseline)
                    });
                } else {
                    self.set_status("No captured lighting baseline yet.", true);
                }
            }
            Msg::SelectKey(index) => {
                self.selected_key = Some(index);
                logging::info(format!("Selected key cell {index}"));
            }
            Msg::ApplyKeyAction(action_index) => {
                let Some(index) = self.selected_key else {
                    self.set_status("Select a key in the preview first.", true);
                    return;
                };
                let Some(action) = self.actions.get(action_index).cloned() else {
                    self.set_status("Unknown key action.", true);
                    return;
                };
                let label = format!("Remap cell {index} to {}", action.label);
                self.run_task(sender, "Remap key", move |profile| {
                    device::set_keymap_cell(profile, index, action.code)
                });
                self.append_log(label);
            }
            Msg::RestoreKeymap => {
                if let Some(baseline) = self.keymap_baseline.clone() {
                    self.run_task(sender, "Restore captured keymap", move |profile| {
                        device::write_keymap(profile, &baseline)
                    });
                } else {
                    self.set_status("No captured keymap baseline yet.", true);
                }
            }
            Msg::SetMode(mode) => {
                self.run_task(sender, "Set lighting mode", move |profile| {
                    device::apply_lighting(profile, Some(mode), None, None, None, None, None, None)
                });
            }
            Msg::SetBrightnessLevel(value) => {
                self.run_task(sender, "Set brightness", move |profile| {
                    device::apply_lighting(profile, None, Some(value), None, None, None, None, None)
                });
            }
            Msg::SetSpeedLevel(value) => {
                self.run_task(sender, "Set speed", move |profile| {
                    device::apply_lighting(profile, None, None, Some(value), None, None, None, None)
                });
            }
            Msg::SetRainbow(value) => {
                self.run_task(sender, "Set rainbow flag", move |profile| {
                    device::apply_lighting(profile, None, None, None, Some(value), None, None, None)
                });
            }
            Msg::WriteMacro(name, text) => {
                if name.trim().is_empty() || text.is_empty() {
                    self.macro_status = "Enter both a name and text.".to_owned();
                    self.set_status("Macro needs a name and text.", true);
                    return;
                }
                self.macro_status = "Writing macro…".to_owned();
                self.append_log(format!("Write macro {:?}", name));
                self.run_task(sender, "Write macro", move |profile| {
                    device::write_macro(profile, &name, &text)
                });
            }
            Msg::StartMusic => {
                if self.music.is_some() {
                    self.music_status = "Music is already running.".to_owned();
                    return;
                }
                let Some(state) = self.state.as_ref() else {
                    self.music_status = "No keyboard detected.".to_owned();
                    return;
                };
                let profile_key = state.profile.key;
                let design = DESIGNS[self.music_design.min(DESIGNS.len() - 1)].1;
                let palette = PALETTES[self.music_palette.min(PALETTES.len() - 1)].1;
                let stop = Arc::new(AtomicBool::new(false));
                let stop_thread = stop.clone();
                let sender_thread = sender.clone();
                let sender_playing = sender.clone();
                let join = std::thread::spawn(move || {
                    let result =
                        music::run(Some(profile_key), design, palette, stop_thread, move || {
                            let _ = sender_playing.input(Msg::MusicPlaying);
                        });
                    let _ = sender_thread.input(Msg::MusicFinished(result));
                });
                self.music = Some(MusicSession { stop, join });
                self.music_status = "Starting music…".to_owned();
                self.append_log("Music visualiser started");
            }
            Msg::StopMusic => {
                let was_running = self.music.is_some();
                self.stop_music();
                if was_running {
                    self.append_log("Music visualiser stopped");
                }
            }
            Msg::MusicPlaying => {
                self.music_status = "Music running.".to_owned();
                self.append_log("Music visualiser playing");
            }
            Msg::MusicFinished(result) => {
                let was_running = self.music.take().is_some();
                match result {
                    Ok(()) => {
                        self.music_status = "Stopped.".to_owned();
                        if was_running {
                            self.append_log("Music visualiser stopped");
                        }
                    }
                    Err(err) => {
                        self.music_status = format!("Stopped with error: {err}");
                        self.append_error(format!("Music visualiser failed: {err}"));
                        self.set_status(format!("Music visualiser failed: {err}"), true);
                    }
                }
            }
            Msg::SetMusicDesign(index) => {
                if index < DESIGNS.len() {
                    self.music_design = index;
                    if self.music.is_some() {
                        self.music_status = "Restart music to apply the new design.".to_owned();
                    }
                }
            }
            Msg::SetMusicPalette(index) => {
                if index < PALETTES.len() {
                    self.music_palette = index;
                    if self.music.is_some() {
                        self.music_status = "Restart music to apply the new palette.".to_owned();
                    }
                }
            }
            Msg::AutostartToggled(enabled) => match startup::set_enabled(enabled) {
                Ok(()) => {
                    self.settings.login_startup_initialized = true;
                    let _ = settings::save(&self.settings);
                    self.set_status(
                        if enabled {
                            format!("Login startup enabled via {}.", startup::backend_label())
                        } else {
                            "Login startup disabled.".to_owned()
                        },
                        false,
                    );
                }
                Err(err) => self.set_status(format!("Could not update login startup: {err}"), true),
            },
            Msg::StartMinimizedToggled(enabled) => {
                self.settings.start_minimized = enabled;
                if let Err(err) = settings::save(&self.settings) {
                    self.set_status(format!("Could not save settings: {err}"), true);
                } else {
                    self.set_status(
                        if enabled {
                            "Start minimized enabled."
                        } else {
                            "Start minimized disabled."
                        },
                        false,
                    );
                }
            }
            Msg::ShowWindow(token) => {
                if let Some(token) = token {
                    self.window.set_startup_id(&token);
                }
                self.present_window();
            }
            Msg::HideToTray => {
                if self.tray_handle.is_some() {
                    self.window.set_visible(false);
                }
            }
            Msg::Quit => {
                self.stop_music();
                if let Some(handle) = self.tray_handle.take() {
                    handle.shutdown().wait();
                }
                if let Some(app) = self.window.application() {
                    app.quit();
                }
            }
        }
    }

    fn update_view(&self, widgets: &mut Self::Widgets, _sender: ComponentSender<Self>) {
        if let Some(state) = &self.state {
            widgets.device_label.set_text(&format!(
                "{} — {}\n{}",
                state.profile.name, state.product, state.path
            ));
            widgets.lighting_label.set_text(&format!(
                "Lighting: {}\nColour records: {}",
                state.lighting.describe(),
                state.colour_raw.len() / 21
            ));
            widgets
                .side_label
                .set_text(&format!("Side strip: {}", state.lighting.side_describe()));
            widgets.preview.borrow_mut().update(
                Some(state.profile.key),
                state.lighting.mode,
                state.lighting.brightness,
                state.lighting.rainbow,
            );
            widgets.preview.borrow_mut().set_selected(self.selected_key);
            widgets.keyboard_area.queue_draw();
            if let Some(index) = self.selected_key {
                let name = widgets.preview.borrow().key_label(index);
                let current = state
                    .keymap_raw
                    .get(index * 4..index * 4 + 4)
                    .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                    .map(keymap::describe)
                    .unwrap_or_else(|| "unavailable".to_owned());
                widgets
                    .selected_label
                    .set_text(&format!("{} (cell {}) — {}", name, index, current));
                if let Some(bytes) = state.keymap_raw.get(index * 4..index * 4 + 4) {
                    if let Ok(code) = <[u8; 4]>::try_from(bytes) {
                        if let Some(position) = self.actions.iter().position(|a| a.code == code) {
                            if widgets.action_dropdown.selected() != position as u32 {
                                widgets.action_dropdown.set_selected(position as u32);
                            }
                        }
                    }
                }
                widgets.apply_key_button.set_sensitive(self.music.is_none());
            } else {
                widgets
                    .selected_label
                    .set_text("Select a key in the preview to remap it");
                widgets.apply_key_button.set_sensitive(false);
            }
            for button in &widgets.side_buttons {
                button.set_sensitive(state.profile.side_light && self.music.is_none());
            }
            widgets
                .restore_keymap_button
                .set_sensitive(self.keymap_baseline.is_some() && self.music.is_none());
        } else {
            widgets.device_label.set_text("No keyboard detected");
            widgets.lighting_label.set_text("Lighting: —");
            widgets.side_label.set_text("Side strip: —");
            widgets.preview.borrow_mut().update(None, 0, None, None);
            widgets.preview.borrow_mut().set_selected(None);
            widgets.keyboard_area.queue_draw();
            widgets
                .selected_label
                .set_text("Select a key in the preview to remap it");
            widgets.apply_key_button.set_sensitive(false);
            widgets.restore_keymap_button.set_sensitive(false);
            for button in &widgets.side_buttons {
                button.set_sensitive(false);
            }
        }

        if let Some(state) = &self.state {
            widgets
                .status_pill
                .set_text(&format!("{} CONNECTED", state.profile.name));
            widgets.status_pill.remove_css_class("pill-off");
            widgets.status_pill.add_css_class("pill");
        } else {
            widgets.status_pill.set_text("NO KEYBOARD");
            widgets.status_pill.remove_css_class("pill");
            widgets.status_pill.add_css_class("pill-off");
        }

        if let Some((message, error)) = &self.status {
            widgets.status_label.set_text(message);
            widgets.status_label.set_visible(true);
            if *error {
                widgets.status_label.remove_css_class("success");
                widgets.status_label.add_css_class("error");
            } else {
                widgets.status_label.remove_css_class("error");
                widgets.status_label.add_css_class("success");
            }
        } else {
            widgets.status_label.set_visible(false);
        }

        widgets.busy_spinner.set_visible(self.busy);
        if self.busy {
            widgets.busy_spinner.start();
        } else {
            widgets.busy_spinner.stop();
        }
        widgets.busy_label.set_visible(self.busy);
        widgets
            .busy_label
            .set_text(if self.busy { "Working…" } else { "" });
        widgets
            .refresh_button
            .set_sensitive(!self.busy && self.music.is_none());

        widgets.music_status_label.set_text(&self.music_status);
        widgets.macro_status_label.set_text(&self.macro_status);
        let music_running = self.music.is_some();
        widgets
            .music_start_button
            .set_sensitive(!music_running && self.state.is_some());
        widgets.music_stop_button.set_sensitive(music_running);
        for (index, button) in &widgets.music_design_buttons {
            if *index == self.music_design {
                button.add_css_class("active");
            } else {
                button.remove_css_class("active");
            }
        }
        for (index, button) in &widgets.music_palette_buttons {
            if *index == self.music_palette {
                button.add_css_class("active");
            } else {
                button.remove_css_class("active");
            }
        }

        widgets.syncing.set(true);
        if let Some(state) = &self.state {
            for (mode, button) in &widgets.effect_buttons {
                if *mode == state.lighting.mode {
                    button.add_css_class("active");
                } else {
                    button.remove_css_class("active");
                }
            }
            let brightness = state.lighting.brightness.unwrap_or(1).clamp(1, 5) as u32 - 1;
            if widgets.brightness_dropdown.selected() != brightness {
                widgets.brightness_dropdown.set_selected(brightness);
            }
            let speed = state.lighting.speed.unwrap_or(1).clamp(1, 5) as u32 - 1;
            if widgets.speed_dropdown.selected() != speed {
                widgets.speed_dropdown.set_selected(speed);
            }
            if widgets.rainbow_switch.is_active() != state.lighting.rainbow.unwrap_or(false) {
                widgets
                    .rainbow_switch
                    .set_active(state.lighting.rainbow.unwrap_or(false));
            }
        }
        let startup_enabled = startup::is_enabled();
        if widgets.autostart_switch.is_active() != startup_enabled {
            widgets.autostart_switch.set_active(startup_enabled);
        }
        if widgets.start_minimized_switch.is_active() != self.settings.start_minimized {
            widgets
                .start_minimized_switch
                .set_active(self.settings.start_minimized);
        }
        widgets.syncing.set(false);

        widgets.log_buffer.set_text(&self.log_text());
    }
}
