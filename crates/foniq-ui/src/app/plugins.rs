//! Split out of app.rs; inherent methods on [`super::App`].

use iced::Task;

use crate::message::Message;

use super::*;

impl App {
    pub(super) fn handle_scan_plugins_complete(
        &mut self,
        report: foniq_plugin_host::ScanReport,
    ) -> Task<Message> {
        let count = report.plugins.len();
        self.state.plugin_settings.cache = report.plugins;
        self.state.plugin_settings.mark_cache_refreshed();
        self.state.plugin_scan_in_progress = false;
        self.state.plugin_scan_status = if report.failed.is_empty() {
            format!("Found {count} plugins")
        } else {
            for (path, reason) in &report.failed {
                eprintln!("foniq: plugin skipped: {path:?}: {reason}");
            }
            let names: Vec<String> = report
                .failed
                .iter()
                .filter_map(|(p, _)| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .collect();
            format!(
                "Found {count} plugins ({} skipped: {})",
                report.failed.len(),
                names.join(", ")
            )
        };
        self.save_plugin_settings();
        if std::mem::take(&mut self.state.plugin_scan_queued) {
            return self.handle_scan_plugins();
        }
        Task::none()
    }

    /// Scan again because the folders to look in changed. A scan already
    /// running read the former list, so another follows it.
    pub(super) fn rescan_plugins(&mut self) -> Task<Message> {
        self.state.plugin_scan_queued = self.state.plugin_scan_in_progress;
        self.handle_scan_plugins()
    }

    /// Writes plugins.json, saying so when it cannot be.
    pub(super) fn save_plugin_settings(&mut self) {
        // Written by the settings writer, away from the interface thread.
        match serde_json::to_string_pretty(&self.state.plugin_settings) {
            Ok(json) => crate::background_save::replace_file_later(
                crate::ui_settings::plugin_settings_path(),
                json.into_bytes(),
            ),
            Err(error) => {
                self.state.status_text = format!("Plugin settings save error: {error}");
            }
        }
    }

    pub(super) fn handle_scan_plugins(&mut self) -> Task<Message> {
        if !self.state.plugin_scan_in_progress {
            self.state.plugin_scan_in_progress = true;
            self.state.plugin_scan_status = "Scanning...".to_string();
            let settings = self.state.plugin_settings.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        foniq_plugin_host::scan_plugins_sandboxed(&settings)
                    })
                    .await
                    .unwrap_or_default()
                },
                Message::ScanPluginsComplete,
            );
        }
        Task::none()
    }

    pub(super) fn handle_close_plugin_gui(&mut self, key: PluginGuiKey) -> Task<Message> {
        if let Some(remote) = self.plugin_remote_handles.get(&key).cloned() {
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        let _ = remote.request(
                            foniq_plugin_host::bridge::BridgeRequest::CloseGui,
                            std::time::Duration::from_secs(5),
                        );
                    })
                    .await
                },
                move |_| Message::PluginRemoteGuiClosed(key),
            );
        }
        if let Some(ref mut mgr) = self.plugin_window_manager {
            mgr.close(key);
        }
        Task::none()
    }

    pub(super) fn handle_plugin_scan_path_selected(
        &mut self,
        path: Option<PathBuf>,
    ) -> Task<Message> {
        if let Some(path) = path {
            if !self.state.plugin_settings.extra_scan_paths.contains(&path) {
                self.state.plugin_settings.extra_scan_paths.push(path);
                self.save_plugin_settings();
                return self.rescan_plugins();
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_folder_change_scans_now_or_after_the_running_scan() {
        let mut app = super::super::test_support::app();
        app.state.plugin_scan_in_progress = false;

        // The tasks are dropped unrun: no folder is read.
        let _ = app.rescan_plugins();
        assert!(app.state.plugin_scan_in_progress);
        assert!(!app.state.plugin_scan_queued);

        let _ = app.rescan_plugins();
        assert!(app.state.plugin_scan_queued);
    }
}
