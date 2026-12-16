use std::path::{Path, PathBuf};

use crate::format::PluginFormat;
use crate::info::PluginInfo;
use crate::paths;
use crate::settings::PluginSettings;

/// Scan for plugins based on the current settings.
pub fn scan_plugins(settings: &PluginSettings) -> Vec<PluginInfo> {
    let mut results = Vec::new();
    for (path, format) in collect_plugin_paths(settings) {
        match format {
            PluginFormat::Clap => scan_clap_file(&path, &mut results),
            PluginFormat::Vst3 => scan_vst3_plugin(&path, &mut results),
        }
    }
    results
}

fn scan_clap_file(path: &Path, results: &mut Vec<PluginInfo>) {
    match crate::clap_host::scanner::scan_clap(path) {
        Ok(infos) => results.extend(infos),
        Err(e) => {
            log::warn!("Failed to scan CLAP plugin {path:?}: {e}");
        }
    }
}

fn scan_vst3_plugin(path: &Path, results: &mut Vec<PluginInfo>) {
    match crate::vst3_host::scanner::scan_vst3(path) {
        Ok(infos) => results.extend(infos),
        Err(e) => {
            log::warn!("Failed to scan VST3 plugin {path:?}: {e}");
        }
    }
}

/// Result of a sandboxed scan: everything found, plus the bundles
/// that could not be scanned (crashed, timed out, or errored).
#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    pub plugins: Vec<PluginInfo>,
    pub failed: Vec<(PathBuf, String)>,
}

/// How long a single plugin bundle gets in the scan subprocess before
/// it is presumed hung. Generous because one .clap can contain a
/// whole suite (LSP ships 100+ plugins in one file).
const SCAN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Scan for plugins, loading each bundle in a throwaway subprocess so
/// a crashing or hanging plugin cannot take the DAW down with it. A
/// bundle that dies is recorded in `ScanReport::failed` and skipped.
///
/// Falls back to the in-process scan if the `foniq-plugin-scan`
/// helper binary is not next to the current executable (e.g. ad-hoc
/// cargo invocations of a single crate).
pub fn scan_plugins_sandboxed(settings: &PluginSettings) -> ScanReport {
    let Some((helper, prefix)) = helper_binary() else {
        log::warn!("foniq-plugin-scan helper not found; scanning in-process (unsafe)");
        return ScanReport {
            plugins: scan_plugins(settings),
            failed: Vec::new(),
        };
    };

    let mut report = ScanReport::default();
    for (path, format) in collect_plugin_paths(settings) {
        let format_arg = match format {
            PluginFormat::Clap => "clap",
            PluginFormat::Vst3 => "vst3",
        };
        match scan_in_subprocess(&helper, prefix, format_arg, &path) {
            Ok(infos) => report.plugins.extend(infos),
            Err(reason) => {
                log::warn!("plugin scan failed for {path:?}: {reason}");
                report.failed.push((path, reason));
            }
        }
    }
    report
}

/// The first argument that makes the `foniq` app scan one bundle, as the
/// `foniq-plugin-scan` helper does, instead of opening its window.
pub const IN_APP_SCAN_FLAG: &str = "--plugin-scan";

/// The scan helper and the arguments it takes before the format and path.
/// Without the helper next to the app (an app started by `cargo run`), the
/// app itself scans in a subprocess, so a crashing bundle still cannot
/// close it.
fn helper_binary() -> Option<(PathBuf, Option<&'static str>)> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    // Same directory as the app binary; one level up covers cargo's
    // target/<profile>/examples/ layout.
    let name = format!("foniq-plugin-scan{}", std::env::consts::EXE_SUFFIX);
    let helper = [dir, dir.parent()?]
        .iter()
        .map(|d| d.join(&name))
        .find(|p| p.is_file());
    match helper {
        Some(helper) => Some((helper, None)),
        None => crate::bridge::child::in_app_helper().map(|app| (app, Some(IN_APP_SCAN_FLAG))),
    }
}

fn scan_in_subprocess(
    helper: &Path,
    prefix: Option<&str>,
    format_arg: &str,
    path: &Path,
) -> Result<Vec<PluginInfo>, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};

    let mut command = Command::new(helper);
    #[cfg(not(windows))]
    crate::bridge::sandbox::apply_env(&mut command);
    command.args(prefix);
    let mut child = command
        .arg(format_arg)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn scan helper: {e}"))?;

    // Drain stdout/stderr on threads so a chatty plugin cannot fill
    // the pipe and deadlock against our timeout polling.
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("scan helper pipes are not available".into());
    };
    let out_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        buf
    });
    let err_thread = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        buf
    });

    let deadline = std::time::Instant::now() + SCAN_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "timed out after {}s (presumed hung)",
                        SCAN_TIMEOUT.as_secs()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(format!("failed to wait for scan helper: {e}")),
        }
    };

    let stdout = out_thread.join().unwrap_or_default();
    let stderr = err_thread.join().unwrap_or_default();

    if !status.success() {
        let detail = stderr.lines().next().unwrap_or("").trim();
        return Err(match status.code() {
            // A signal death (no exit code on Unix) is the crash case
            // this whole subprocess dance exists for.
            None => format!("crashed during scan ({})", describe_signal(&status)),
            Some(code) if detail.is_empty() => format!("scan helper exited with code {code}"),
            Some(_) => detail.to_string(),
        });
    }

    serde_json::from_str(stdout.trim()).map_err(|e| format!("unparseable scan helper output: {e}"))
}

#[cfg(unix)]
fn describe_signal(status: &std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    match status.signal() {
        Some(sig) => format!("signal {sig}"),
        None => "unknown signal".to_string(),
    }
}

#[cfg(not(unix))]
fn describe_signal(_status: &std::process::ExitStatus) -> String {
    "abnormal termination".to_string()
}

/// Collect all plugin file paths from scan directories without loading them.
pub fn collect_plugin_paths(settings: &PluginSettings) -> Vec<(PathBuf, PluginFormat)> {
    let mut paths_out = Vec::new();
    let mut scan_dirs = Vec::new();

    if settings.scan_default_paths {
        scan_dirs.extend(paths::all_default_scan_paths());
    }
    scan_dirs.extend(settings.extra_scan_paths.clone());

    scan_dirs.sort();
    scan_dirs.dedup();

    for dir in &scan_dirs {
        if dir.exists() && dir.is_dir() {
            collect_from_directory(dir, &mut paths_out);
        }
    }

    paths_out
}

fn collect_from_directory(dir: &Path, paths_out: &mut Vec<(PathBuf, PluginFormat)>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();

        if path.is_dir() {
            if let Some(ext) = path.extension() {
                if ext == "vst3" {
                    paths_out.push((path, PluginFormat::Vst3));
                    continue;
                }
            }
            if path.extension().is_some_and(|ext| ext == "clap") {
                paths_out.push((path, PluginFormat::Clap));
                continue;
            }
            collect_from_directory(&path, paths_out);
        } else if let Some(ext) = path.extension() {
            if ext == "clap" {
                paths_out.push((path, PluginFormat::Clap));
            } else if is_single_file_vst3(ext) {
                paths_out.push((path, PluginFormat::Vst3));
            }
        }
    }
}

/// Windows also ships a VST3 as one `.vst3` library instead of a bundle
/// folder. Elsewhere a plugin is always a folder.
fn is_single_file_vst3(extension: &std::ffi::OsStr) -> bool {
    cfg!(windows) && extension.eq_ignore_ascii_case("vst3")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_clap_bundles_without_scanning_their_contents() {
        let root = std::env::temp_dir().join(format!("foniq-clap-scan-{}", std::process::id()));
        let bundle = root.join("Vendor/Synth.clap");
        std::fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        std::fs::write(bundle.join("Contents/MacOS/Synth"), []).unwrap();
        std::fs::write(bundle.join("nested.clap"), []).unwrap();
        let settings = PluginSettings {
            extra_scan_paths: vec![root.clone()],
            scan_default_paths: false,
            ..Default::default()
        };
        let paths = collect_plugin_paths(&settings);
        std::fs::remove_dir_all(root).unwrap();
        assert_eq!(paths, vec![(bundle, PluginFormat::Clap)]);
    }

    #[test]
    fn collects_vst3_bundles_and_on_windows_single_files() {
        let root = std::env::temp_dir().join(format!("foniq-vst3-scan-{}", std::process::id()));
        let bundle = root.join("Vendor/Bundled.vst3");
        let inside = bundle.join("Contents/x86_64-win");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::write(inside.join("Bundled.vst3"), []).unwrap();
        let single = root.join("Single.VST3");
        std::fs::write(&single, []).unwrap();
        std::fs::write(root.join("Unrelated.dll"), []).unwrap();
        let settings = PluginSettings {
            extra_scan_paths: vec![root.clone()],
            scan_default_paths: false,
            ..Default::default()
        };
        let mut paths = collect_plugin_paths(&settings);
        paths.sort_by(|a, b| a.0.cmp(&b.0));
        std::fs::remove_dir_all(root).unwrap();
        let mut expected = vec![(bundle, PluginFormat::Vst3)];
        if cfg!(windows) {
            expected.insert(0, (single, PluginFormat::Vst3));
        }
        assert_eq!(paths, expected);
    }
}
