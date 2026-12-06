#[cfg(target_os = "macos")]
pub mod appkit;
pub mod audio;
pub mod chime;
pub mod config;
pub mod daemon;
pub mod debug;
pub mod duck;
pub mod history;
pub mod hotkey;
pub mod inject;
pub mod install;
pub mod ipc;
pub mod notify;
pub mod overlay;
pub mod refine;
pub mod router;
pub mod status;
pub mod stt;
pub mod tray;
pub mod wav;
#[cfg(target_os = "linux")]
pub mod wayland_vk;

pub const EXPERIMENTAL_BUILD: bool = option_env!("OFFHAND_EXPERIMENTAL_BUILD").is_some();
pub const BUILD_VERSION: &str = match option_env!("OFFHAND_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};
