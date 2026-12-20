mod about;
mod app;
mod background_save;
#[cfg(feature = "dev-gallery")]
#[doc(hidden)]
pub mod dev_gallery;
mod domains;
pub mod icons;
mod i18n;
mod message;
mod note_rows;
mod played_audio;
pub mod plugin_window;
mod services;
mod shell_layout;
mod shortcuts;
mod spectrum;
mod state;
mod theme;
mod themes;
mod time_format;
mod timeline_geometry;
mod timeline_snap;
mod typography;
mod ui_settings;
mod ui_stall;
mod update_check;
mod update_install;
mod warp;
pub mod widgets;

pub fn run() -> iced::Result {
    app::run()
}
