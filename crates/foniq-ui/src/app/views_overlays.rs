//! Modal overlays: context menus, rename prompt, track deletion. The File
//! menu lives in views_file_menu.rs.

//! Split out of app.rs; inherent methods on [`super::App`].


use super::*;

mod menu_parts;
mod dialogs;
mod menus;
mod context_menu;
mod tag_menus;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod group_menu_tests;
use menu_parts::*;
