//! Everything the shell decides without asking Windows. All of it is unit-tested.
pub mod agent;
pub mod agents;
pub mod bluetooth;
pub mod calc;
pub mod clock;
pub mod codes;
pub mod config;
pub mod date;
pub mod detect;
pub mod edit;
pub mod feeds;
pub mod hooks;
pub mod i18n;
pub mod ics;
pub mod layout;
pub mod overlay;
pub mod policy;
pub mod presence;
pub mod preview;
pub mod profiles;
pub mod quickadd;
pub mod recents;
pub mod release;
pub mod removal;
pub mod router;
pub mod screen;
pub mod scrollbar;
pub mod search;
pub mod seasons;
pub mod settings_search;
pub mod setup;
pub mod stash;
pub mod store;
pub mod tasks;
pub mod toast;
pub mod tray_menu;
pub mod tray_pins;
pub mod usage;
pub mod voice;
pub mod wifi;

pub use ledge_shapes::{color, geom, rect, Rect};

/// The one place the product name lives.
pub const APP: &str = "Ledge";
