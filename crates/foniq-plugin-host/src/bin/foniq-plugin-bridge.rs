//! Out-of-process plugin sandbox helper. See
//! `foniq_plugin_host::bridge` for the design.

use std::process::ExitCode;

fn main() -> ExitCode {
    foniq_plugin_host::bridge::helper::run()
}
