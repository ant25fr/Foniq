//! See `foniq_plugin_host::scan_helper` for what this binary is for.

use std::process::ExitCode;

fn main() -> ExitCode {
    ExitCode::from(foniq_plugin_host::scan_helper::run())
}
