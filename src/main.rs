mod app;
mod audio;
mod device;
mod keyboard;
mod keymap;
mod layout;
mod lighting;
mod logging;
mod macros;
mod music;
mod settings;
mod startup;
mod tray;

use app::AppModel;
use relm4::RelmApp;

fn main() {
    logging::init();
    let args: Vec<String> = std::env::args().collect();

    if args.iter().skip(1).any(|arg| arg == "--probe") {
        match device::read_state(None) {
            Ok(state) => {
                logging::info(format!(
                    "probe: {} — {} at {}",
                    state.profile.name, state.product, state.path
                ));
                println!("{} — {}", state.profile.name, state.product);
                println!("path: {}", state.path);
                println!("lighting: {}", state.lighting.describe());
                println!("side: {}", state.lighting.side_describe());
                println!("colour records: {}", state.colour_raw.len() / 21);
            }
            Err(err) => {
                logging::error(format!("probe failed: {err}"));
                eprintln!("probe failed: {err}");
                std::process::exit(1);
            }
        }
        return;
    }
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
