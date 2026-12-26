mod app;
mod device;
mod lighting;
mod settings;
mod startup;
mod tray;

use app::AppModel;
use relm4::RelmApp;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let explicit_hidden = args
        .iter()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "--hidden" | "--tray" | "--background"));
    let gtk_args: Vec<String> = args
        .into_iter()
        .enumerate()
        .filter(|(index, arg)| {
            *index == 0 || !matches!(arg.as_str(), "--hidden" | "--tray" | "--background")
        })
        .map(|(_, arg)| arg)
        .collect();

    let start_hidden = explicit_hidden || settings::load().start_minimized;
    let app = RelmApp::new("com.tony.kemove")
        .visible_on_activate(!start_hidden)
        .with_args(gtk_args);
    app.run::<AppModel>(start_hidden);
}
