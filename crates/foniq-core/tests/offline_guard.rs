//! `--offline` is only as good as the list of places that can reach a
//! network. This test reads the sources: a file that uses a network API must
//! ask `foniq_core::offline` first, and a crate that takes a network
//! dependency must be one already known. A new use fails here until its author
//! has decided what it does offline.

use std::fs;
use std::path::{Path, PathBuf};

/// What reaches another machine, as written in Rust source.
const NETWORK_APIS: &[&str] = &[
    "reqwest::",
    "TcpStream",
    "TcpListener",
    "UdpSocket",
    "AblLink::new",
    "open::that",
];

/// Crates that open connections, by manifest. Each is used only from files
/// the source check above has seen.
const NETWORK_DEPENDENCIES: &[(&str, &[&str])] = &[
    ("reqwest", &["crates/foniq-ui/Cargo.toml"]),
    (
        "rusty_link",
        &["Cargo.toml", "crates/foniq-audio-io/Cargo.toml"],
    ),
    ("ureq", &[]),
    ("hyper", &[]),
    ("tungstenite", &[]),
    ("isahc", &[]),
    ("surf", &[]),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, extension, out);
        } else if path.extension().is_some_and(|e| e == extension) {
            out.push(path);
        }
    }
}

fn relative(path: &Path) -> String {
    let root = fs::canonicalize(root()).unwrap_or_else(|_| root());
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    path.strip_prefix(&root)
        .unwrap_or(&path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[test]
fn every_file_that_reaches_the_network_asks_whether_foniq_is_offline() {
    let mut sources = Vec::new();
    files(&root().join("crates"), "rs", &mut sources);
    files(&root().join("src"), "rs", &mut sources);
    let mut failures = Vec::new();
    let mut seen = 0;
    for path in sources {
        let name = relative(&path);
        if name.ends_with("offline_guard.rs") || name.contains("/target/") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let uses: Vec<&str> = NETWORK_APIS
            .iter()
            .copied()
            .filter(|api| text.contains(api))
            .collect();
        if uses.is_empty() {
            continue;
        }
        seen += 1;
        if !text.contains("offline::") {
            failures.push(format!(
                "{name} uses {uses:?} without asking foniq_core::offline"
            ));
        }
    }
    assert!(
        seen >= 3,
        "the guard found only {seen} network files: it is looking in the wrong place"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn only_known_crates_take_a_network_dependency() {
    let mut manifests = Vec::new();
    files(&root().join("crates"), "toml", &mut manifests);
    manifests.push(root().join("Cargo.toml"));
    let mut failures = Vec::new();
    for path in manifests {
        let name = relative(&path);
        if !name.ends_with("Cargo.toml") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let key = line.split('=').next().unwrap_or("").trim();
            for (dependency, allowed) in NETWORK_DEPENDENCIES {
                if key == *dependency && line.contains('=') && !allowed.contains(&name.as_str()) {
                    failures.push(format!("{name} depends on {dependency}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
