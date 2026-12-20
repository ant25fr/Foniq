//! Browser state: catalog roots, search scope, selection, pins and places.

use super::*;

impl BrowserState {
    pub fn begin_root_scan(&mut self, root: &Path, from_watcher: bool) -> u64 {
        let revision = *self
            .root_refresh_revisions
            .entry(root.to_path_buf())
            .and_modify(|revision| *revision = revision.saturating_add(1))
            .or_insert(1);
        self.root_catalog_states.insert(
            root.to_path_buf(),
            if from_watcher {
                LocalRootCatalogState::Updating
            } else {
                LocalRootCatalogState::Indexing
            },
        );
        self.refresh_scan_diagnostics();
        revision
    }

    pub fn root_refresh_is_current(&self, root: &Path, revision: u64) -> bool {
        self.roots.iter().any(|configured| configured == root)
            && self.root_refresh_revisions.get(root).copied() == Some(revision)
    }

    pub fn root_catalog_label(&self, root: &Path) -> &'static str {
        if self.root_watch_errors.contains_key(root) {
            "WATCH ERR"
        } else {
            self.root_catalog_states
                .get(root)
                .map(LocalRootCatalogState::label)
                .unwrap_or("PENDING")
        }
    }

    pub fn root_catalog_message(&self, root: &Path) -> Option<String> {
        if let Some(error) = self.root_watch_errors.get(root) {
            return Some(format!("WATCH ERROR · {error}"));
        }
        match self.root_catalog_states.get(root) {
            Some(LocalRootCatalogState::Indexing) => Some("INDEXING LOCAL ROOT…".into()),
            Some(LocalRootCatalogState::Updating) => Some("UPDATING LOCAL ROOT…".into()),
            Some(LocalRootCatalogState::Ready { warnings }) if !warnings.is_empty() => {
                Some(format!("WARN {} · {}", warnings.len(), warnings[0]))
            }
            Some(LocalRootCatalogState::Stale { error }) => {
                Some(format!("STALE · {error} · RESCAN TO REPAIR"))
            }
            _ => None,
        }
    }

    pub fn refresh_scan_diagnostics(&mut self) {
        // Roll up per-root states in configured-root order so the
        // global label and surfaced error are deterministic (the
        // backing map iterates in arbitrary order).
        let states: Vec<&LocalRootCatalogState> = self
            .roots
            .iter()
            .filter_map(|root| self.root_catalog_states.get(root))
            .collect();
        self.scan_in_progress = states.iter().any(|state| state.is_busy());
        self.scan_warnings = states
            .iter()
            .filter_map(|state| match state {
                LocalRootCatalogState::Ready { warnings } => Some(warnings.as_slice()),
                _ => None,
            })
            .flatten()
            .cloned()
            .collect();
        self.scan_error = states.iter().find_map(|state| match state {
            LocalRootCatalogState::Stale { error } => Some(error.clone()),
            _ => None,
        });
    }

    pub fn reset_results_window(&mut self) {
        self.results_visible_limit = BROWSER_RESULTS_PAGE_SIZE;
    }

    /// Record that `entries`/`folders` changed, invalidating any
    /// memoized result lists.
    pub fn bump_catalog_revision(&mut self) {
        self.catalog_revision = self.catalog_revision.wrapping_add(1);
    }

    pub fn select_local_folder(&mut self, folder: Option<PathBuf>) {
        self.current_folder = folder;
        self.category = None;
        if let Some(folder) = &self.current_folder {
            self.expanded_local_folders.insert(folder.clone());
        }
        self.search_scope = BrowserSearchScope::SelectedFolder;
        self.reset_results_window();
    }

    pub fn current_local_root(&self) -> Option<&PathBuf> {
        let current = self.current_folder.as_ref()?;
        self.roots
            .iter()
            .filter(|root| current.starts_with(root))
            .max_by_key(|root| root.components().count())
    }

    pub fn search_scope_path(&self) -> Option<&std::path::Path> {
        match self.search_scope {
            BrowserSearchScope::SelectedFolder => self.current_folder.as_deref(),
            BrowserSearchScope::Root => self.current_local_root().map(PathBuf::as_path),
            BrowserSearchScope::Everywhere => None,
        }
    }

    pub fn search_scope_label(&self) -> &'static str {
        match self.search_scope {
            BrowserSearchScope::SelectedFolder if self.current_folder.is_none() => "EVERYWHERE",
            BrowserSearchScope::SelectedFolder
                if self.current_folder.as_ref() == self.current_local_root() =>
            {
                "THIS ROOT"
            }
            BrowserSearchScope::SelectedFolder => "THIS FOLDER",
            BrowserSearchScope::Root => "THIS ROOT",
            BrowserSearchScope::Everywhere => "EVERYWHERE",
        }
    }

    pub fn cycle_search_scope(&mut self) {
        self.search_scope = match self.search_scope {
            BrowserSearchScope::SelectedFolder
                if self.current_folder.is_some()
                    && self.current_folder.as_ref() != self.current_local_root() =>
            {
                BrowserSearchScope::Root
            }
            BrowserSearchScope::SelectedFolder | BrowserSearchScope::Root => {
                BrowserSearchScope::Everywhere
            }
            BrowserSearchScope::Everywhere if self.current_folder.is_some() => {
                BrowserSearchScope::SelectedFolder
            }
            BrowserSearchScope::Everywhere => BrowserSearchScope::Everywhere,
        };
        self.reset_results_window();
    }

    pub fn path_is_in_search_scope(&self, path: &std::path::Path) -> bool {
        self.search_scope_path()
            .is_none_or(|scope| path.starts_with(scope))
    }

    pub fn local_folder_is_result(
        &self,
        folder: &SampleBrowserFolder,
        normalized_query: &str,
    ) -> bool {
        if normalized_query.is_empty() {
            return self
                .current_folder
                .as_deref()
                .is_some_and(|current| folder.path.parent() == Some(current));
        }
        self.path_is_in_search_scope(&folder.path) && folder.search_text.contains(normalized_query)
    }

    pub fn local_entry_is_result(
        &self,
        entry: &SampleBrowserEntry,
        normalized_query: &str,
    ) -> bool {
        let path = entry.root_path.join(&entry.relative_path);
        if normalized_query.is_empty() {
            return self
                .current_folder
                .as_deref()
                .is_some_and(|current| path.parent() == Some(current));
        }
        self.path_is_in_search_scope(&path) && entry.search_text.contains(normalized_query)
    }

    pub fn visible_result_count(&self, total: usize) -> usize {
        total.min(self.results_visible_limit)
    }

    /// Root and folder rows shown above the media rows for `query`
    /// (already the visible window the media limit subtracts from).
    pub fn visible_folder_row_count(&self, query: &str) -> usize {
        let searching = !query.is_empty();
        let root_results = if !searching && self.current_folder.is_none() {
            self.roots.len()
        } else if searching && self.search_scope_path().is_none() {
            self.roots
                .iter()
                .filter(|root| root.display().to_string().to_lowercase().contains(query))
                .count()
        } else {
            0
        };
        let folder_results = self
            .folders
            .iter()
            .filter(|folder| self.local_folder_is_result(folder, query))
            .count();
        root_results + folder_results
    }

    pub fn has_more_results(&self, total: usize) -> bool {
        self.results_visible_limit < total
    }

    pub fn select_source(&mut self, source: MediaSourceRef) -> bool {
        let changed = self.selected_source.as_ref() != Some(&source);
        self.selected_source = Some(source);
        if changed {
            self.clear_waveform();
            // The playhead dragged on the last sample means nothing on this one.
            self.audition_start_at = None;
            self.audition_continues = false;
            self.audition_position_frames = 0;
        }
        changed
    }

    pub fn clear_selection(&mut self) {
        self.selected_source = None;
        self.selected_extra.clear();
        self.clear_waveform();
    }

    /// Whether `source` is part of the current selection.
    pub fn is_selected(&self, source: &MediaSourceRef) -> bool {
        self.selected_source.as_ref() == Some(source) || self.selected_extra.contains(source)
    }

    /// Every selected source: the primary one first, then the extras in
    /// list order. Empty when nothing is selected.
    pub fn selection_sources(&self, ordered_results: &[MediaSourceRef]) -> Vec<MediaSourceRef> {
        let mut out = Vec::new();
        if let Some(primary) = &self.selected_source {
            out.push(primary.clone());
        }
        for source in ordered_results {
            if self.selected_extra.contains(source) && Some(source) != self.selected_source.as_ref()
            {
                out.push(source.clone());
            }
        }
        out
    }

    pub fn selection_count(&self) -> usize {
        self.selected_extra.len() + usize::from(self.selected_source.is_some())
    }

    pub fn is_pinned(&self, source: &MediaSourceRef) -> bool {
        self.pins.contains(source)
    }

    /// Pin or unpin `source`; returns the new pinned state.
    pub fn toggle_pin(&mut self, source: MediaSourceRef) -> bool {
        if let Some(index) = self.pins.iter().position(|pinned| pinned == &source) {
            self.pins.remove(index);
            false
        } else {
            self.pins.push(source);
            true
        }
    }

    /// Record `source` as recently used (imported into the project),
    /// newest first, deduplicated, capped at 50.
    pub fn push_recent(&mut self, source: MediaSourceRef) {
        self.recent.retain(|recent| recent != &source);
        self.recent.insert(0, source);
        self.recent.truncate(BROWSER_RECENT_CAP);
    }

    /// Show a special place in the results pane, leaving any folder or
    /// category. `None` goes back to folders/categories.
    pub fn select_special_place(&mut self, place: Option<SpecialPlace>) {
        if place.is_some() {
            self.current_folder = None;
            self.category = None;
        }
        self.special_place = place;
    }

    pub fn section_open(&self, section: &'static str) -> bool {
        self.sections_open.get(section).copied().unwrap_or(true)
    }

    pub fn toggle_section(&mut self, section: &'static str) {
        let open = self.section_open(section);
        self.sections_open.insert(section, !open);
    }

    /// Sources a special place lists: pins in pin order, recent newest
    /// first. Missing files are kept (shown as missing), not dropped.
    pub fn special_place_sources(&self, place: &SpecialPlace) -> Vec<MediaSourceRef> {
        match place {
            SpecialPlace::Pinned => self.pins.clone(),
            SpecialPlace::Recent => self.recent.clone(),
            SpecialPlace::Tags(ids) => self.items_with_any_tags(ids),
        }
    }

    /// What a special place lists under the search box: the files whose name
    /// holds the query.
    pub fn special_place_results(&self, place: &SpecialPlace) -> Vec<MediaSourceRef> {
        let query = self.search.trim().to_lowercase();
        let mut sources = self.special_place_sources(place);
        if !query.is_empty() {
            sources.retain(|source| source.display_name().to_lowercase().contains(&query));
        }
        sources
    }

    /// Resolve a special-place source against the catalog: the indexed
    /// entry when the file is still there, else a bare reference shown as
    /// missing.
    pub fn entry_for_source(&self, source: &MediaSourceRef) -> Option<&SampleBrowserEntry> {
        self.entries.iter().find(|entry| &entry.source == source)
    }
}
