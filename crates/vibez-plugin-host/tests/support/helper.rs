//! Puts the sandbox helper where the host looks for it: next to the running
//! test, which since cargo 1.100 is no longer where cargo puts binaries.

use std::path::Path;
use std::sync::Once;

#[allow(dead_code)]
pub fn install() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let built = Path::new(env!("CARGO_BIN_EXE_vibez-plugin-bridge"));
        let test = std::env::current_exe().expect("the test has a path");
        let beside = test.with_file_name(built.file_name().expect("the helper has a name"));
        // A link writes nothing, so no other thread can find the file busy.
        // One left by an earlier build is replaced.
        let _ = std::fs::remove_file(&beside);
        if std::fs::hard_link(built, &beside).is_err() {
            std::fs::copy(built, &beside).expect("the helper can be copied");
        }
    });
}
