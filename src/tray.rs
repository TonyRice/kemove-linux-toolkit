use crate::app::{AppModel, Msg};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};
use ksni::{Category, Status, ToolTip};
use relm4::ComponentSender;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayStatus {
    pub connected: bool,
    pub product: String,
    pub profile: String,
}

impl TrayStatus {
    pub fn label(&self) -> &'static str {
        if self.connected {
            "KM on"
        } else {
            "KM off"
        }
    }

    pub fn description(&self) -> String {
        if self.connected {
            if self.product.is_empty() {
                "KEMOVE keyboard connected".to_owned()
            } else {
                format!("{} · {}", self.product, self.profile)
            }
        } else {
            "No KEMOVE keyboard connected".to_owned()
        }
    }
}

pub struct KemoveTray {
    sender: ComponentSender<AppModel>,
    pub status: TrayStatus,
}

impl KemoveTray {
    fn request_show(&self) {
        let token = ksni::current_xdg_activation_token();
        self.sender.input(Msg::ShowWindow(token));
    }
}

impl ksni::Tray for KemoveTray {
    fn id(&self) -> String {
        "kemove".to_owned()
    }

    fn category(&self) -> Category {
        Category::Hardware
    }

    fn title(&self) -> String {
        "Kemove".to_owned()
    }

    fn icon_name(&self) -> String {
        "input-keyboard-symbolic".to_owned()
    }

    fn status(&self) -> Status {
        Status::Active
    }

    fn icon_accessible_desc(&self) -> String {
        self.status.description()
    }

    fn x_ayatana_label(&self) -> String {
        // Icon-only indicator: no "KM on/off" text taking up panel space.
        String::new()
    }

    fn x_ayatana_label_guide(&self) -> String {
        String::new()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            icon_name: "input-keyboard-symbolic".to_owned(),
            title: "Kemove".to_owned(),
            description: self.status.description(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.request_show();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: self.status.description(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Show Kemove".to_owned(),
                activate: Box::new(|tray: &mut Self| tray.request_show()),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Hide to top bar".to_owned(),
                activate: Box::new(|tray: &mut Self| tray.sender.input(Msg::HideToTray)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit Kemove".to_owned(),
                icon_name: "application-exit-symbolic".to_owned(),
                activate: Box::new(|tray: &mut Self| tray.sender.input(Msg::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub fn spawn(sender: ComponentSender<AppModel>) -> Option<Handle<KemoveTray>> {
    let tray = KemoveTray {
        sender,
        status: TrayStatus::default(),
    };
    match tray.spawn() {
        Ok(handle) => Some(handle),
        Err(err) => {
            eprintln!("kemove: could not start top-bar indicator: {err}");
            None
        }
    }
}
