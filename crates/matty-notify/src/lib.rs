//! Native OS notifications, dock and taskbar badges, and sounds, one backend
//! per platform (PLAN §6.7), and the browser's for the web build.

pub mod backend;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod mention;
pub mod persistent;
pub mod policy;
pub mod sound;
#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_os = "windows")]
mod winrt;

pub use backend::{Badge, Clicked, Notifier};
pub use mention::{KeywordList, MentionKeys};
pub use persistent::Persistent;
pub use policy::{
    AppState, ChannelKind, ChannelPrefs, Event, Level, Notification, UserPrefs, decide, dnd_active,
};
pub use sound::{Sound, play as play_sound};

/// Whether Matty may show notifications. The browser asks the person; on
/// the desktop the system's own settings decide, so it is always allowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Notifications show.
    Allowed,
    /// The person has not answered the browser's prompt yet.
    NotAsked,
    /// The person or the browser said no; only its site settings undo it.
    Blocked,
}

/// The browser's answer so far.
pub fn permission() -> Permission {
    #[cfg(target_family = "wasm")]
    return web::permission();
    #[cfg(not(target_family = "wasm"))]
    Permission::Allowed
}

/// Asks the browser for permission, from a click, and gives its answer.
pub async fn ask_permission() -> Permission {
    #[cfg(target_family = "wasm")]
    return web::ask_permission().await;
    #[cfg(not(target_family = "wasm"))]
    Permission::Allowed
}
