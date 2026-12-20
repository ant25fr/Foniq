//! Modal overlays: context menus, rename prompt, track deletion. The File
//! menu lives in views_file_menu.rs.

//! Split out of app.rs; inherent methods on [`super::App`].

use super::*;

mod context_menu;
mod dialogs;
#[cfg(test)]
mod group_menu_tests;
mod menu_parts;
mod menus;
mod tag_menus;
#[cfg(test)]
mod tests;
use menu_parts::*;
