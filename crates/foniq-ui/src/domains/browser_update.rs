//! The browser domain's message handler.

use super::*;

impl BrowserState {
    pub fn update(&mut self, msg: BrowserMsg) -> BrowserAction {
        let mut action = BrowserAction::default();
        if msg.hovers_a_device_target() {
            if let Some(status) = self.refuses_device_targets() {
                action.status = Some(status);
                return action;
            }
        }
        match msg {
            BrowserMsg::SetKeyboardFocus(focused) => self.keyboard_focus = focused && self.open,
            BrowserMsg::ToggleSampleBrowser => {
                self.open = !self.open;
                self.keyboard_focus &= self.open;
                action.persist_settings = true;
            }
            BrowserMsg::BeginDockResize => {
                self.dock_resize_active = true;
            }
            BrowserMsg::ResizeDock(width) => {
                if self.dock_resize_active {
                    self.set_dock_width(width);
                }
            }
            BrowserMsg::EndDockResize => {
                if self.dock_resize_active {
                    self.dock_resize_active = false;
                    action.persist_settings = true;
                }
            }
            BrowserMsg::NudgeDockWidth(delta) => {
                self.set_dock_width(self.dock_width + delta);
                action.persist_settings = true;
            }
            BrowserMsg::SampleBrowserSearchChanged(query) => {
                self.search = query;
                self.reset_results_window();
            }
            BrowserMsg::SelectLocalFolder(folder) => {
                self.special_place = None;
                self.select_local_folder(folder);
            }
            BrowserMsg::ToggleLocalFolder(folder) => {
                let should_expand = !self.expanded_local_folders.remove(&folder);
                if should_expand {
                    self.expanded_local_folders.insert(folder.clone());
                }
                self.special_place = None;
                self.select_local_folder(Some(folder.clone()));
                if !should_expand {
                    self.expanded_local_folders.remove(&folder);
                }
            }
            BrowserMsg::CycleSearchScope => {
                self.cycle_search_scope();
            }
            BrowserMsg::ShowMoreLocalResults => {
                self.results_visible_limit = self
                    .results_visible_limit
                    .saturating_add(crate::state::BROWSER_RESULTS_PAGE_SIZE);
            }
            BrowserMsg::SetBrowserCategory(category) => {
                self.category = category;
                self.special_place = None;
                self.reset_results_window();
            }
            BrowserMsg::BeginPendingDrag {
                source,
                label,
                origin_x,
                origin_y,
            } => {
                self.begin_pending_drag(vec![source], label, origin_x, origin_y);
            }
            BrowserMsg::BeginPendingDragMany {
                sources,
                label,
                origin_x,
                origin_y,
            } => {
                self.begin_pending_drag(sources, label, origin_x, origin_y);
            }
            BrowserMsg::PendingDragMoved { x, y } => {
                if self.move_pending_drag(x, y) {
                    action.status = Some(self.moving_status());
                    action.read_drag_ghost = self.drag_source.clone();
                } else if self.move_pending_taggable_drag(x, y) {
                    action.status = Some(self.moving_status());
                }
            }
            BrowserMsg::DragHoverTrack {
                track_id,
                beat,
                compatible,
            } => {
                if self.drag_source.is_none() {
                    return action;
                }
                self.hover(
                    crate::state::BrowserDropTarget::ArrangementLane {
                        track_id,
                        beat,
                        compatible,
                    },
                    &mut action,
                );
            }
            BrowserMsg::DragHoverEmptyArrangement { beat } => {
                if self.drag_source.is_none() {
                    return action;
                }
                self.hover(
                    crate::state::BrowserDropTarget::EmptyArrangement { beat },
                    &mut action,
                );
            }
            BrowserMsg::DragHoverSampler { track_id } => {
                if self.drag_source.is_none() {
                    return action;
                }
                self.hover(
                    crate::state::BrowserDropTarget::Sampler { track_id },
                    &mut action,
                );
            }
            BrowserMsg::DragHoverDrumRackPad {
                track_id,
                pad_index,
            } => {
                if self.drag_source.is_none() {
                    return action;
                }
                self.hover(
                    crate::state::BrowserDropTarget::DrumRackPad {
                        track_id,
                        pad_index,
                    },
                    &mut action,
                );
            }
            BrowserMsg::DragHoverDrumRack {
                track_id,
                pad_index,
            } => {
                if self.drag_source.is_none() || self.hovers_drum_rack_pad(track_id) {
                    return action;
                }
                self.hover(
                    crate::state::BrowserDropTarget::DrumRack {
                        track_id,
                        pad_index,
                    },
                    &mut action,
                );
            }
            BrowserMsg::DragHoverRack(track_id) => {
                if self.tag_drag.is_some() {
                    self.rack_hover = track_id;
                }
            }
            other => self.update_part_2(other, &mut action),
        }
        action
    }

    fn update_part_2(&mut self, msg: BrowserMsg, action: &mut BrowserAction) {
        match msg {
            BrowserMsg::DragHoverDevicePanel { track_id, drop } => {
                // The panel's hover arrives after that of any card inside it,
                // so the card under the cursor keeps the target.
                if self.drag_source.is_none() || self.hovers_instrument_card(track_id) {
                    return;
                }
                self.hover(
                    crate::state::BrowserDropTarget::DevicePanel { track_id, drop },
                    action,
                );
            }
            BrowserMsg::LeaveDragTarget(target) => {
                if self
                    .drag_target
                    .as_ref()
                    .is_some_and(|current| current.is_place_of(&target))
                {
                    action.status = self.clear_drag_target();
                }
            }
            BrowserMsg::DragHoverClipSlot { track_id, row } => {
                if self.drag_source.is_none() {
                    return;
                }
                self.hover(
                    crate::state::BrowserDropTarget::ClipSlot { track_id, row },
                    action,
                );
            }
            BrowserMsg::DragHoverNewTrackSlot { row } => {
                if self.drag_source.is_none() {
                    return;
                }
                self.hover(
                    crate::state::BrowserDropTarget::NewTrackSlot { row },
                    action,
                );
            }
            BrowserMsg::DesktopFileHovered(path) => {
                let hovering = Some(crate::state::DesktopDrop::Hovering);
                let was_hovering = self.desktop_drop == hovering;
                action.status = self.hover_desktop_file(path);
                // A hover that starts the drag, or restarts a waiting drop
                // that cleared its ghost, reads the file.
                if self.desktop_drop == hovering && !was_hovering {
                    action.read_drag_ghost = self.drag_source.clone();
                }
            }
            BrowserMsg::DesktopFileDropped(path) => self.drop_desktop_file(&path, action),
            BrowserMsg::DesktopDragLeft => {
                if self.drags_from_desktop() {
                    self.cancel_media_drag();
                    action.status = Some("Drag cancelled".into());
                }
            }
            BrowserMsg::DesktopPointerMoved => match self.desktop_drop {
                Some(crate::state::DesktopDrop::Hovering) => {
                    self.desktop_drop = Some(crate::state::DesktopDrop::PointerSeen);
                }
                Some(crate::state::DesktopDrop::Dropped) => self.miss_desktop_drop(action),
                _ => {}
            },
            BrowserMsg::DesktopPointerOffTargets => {
                if self.desktop_drop == Some(crate::state::DesktopDrop::PointerSeen) {
                    self.desktop_drop = Some(crate::state::DesktopDrop::Hovering);
                }
                if self.drag_target.is_some() {
                    action.status = self.clear_drag_target();
                }
            }
            BrowserMsg::ClearDragTarget => {
                action.status = self.clear_drag_target();
            }
            BrowserMsg::CancelDrag(reason) => {
                self.cancel_media_drag();
                action.status = Some(reason);
            }
            BrowserMsg::DragGhostRead(Ok(read)) => self.install_ghost_cache(*read),
            BrowserMsg::DragGhostRead(Err(_)) => {}
            BrowserMsg::EndDragSample => {
                if self.drag_source.is_some() || self.tag_drag.is_some() {
                    self.cancel_media_drag();
                    action.status = Some("Drag cancelled".to_string());
                } else {
                    self.cancel_pending_drag();
                }
            }
            BrowserMsg::BeginPendingTaggableDrag {
                item,
                label,
                origin_x,
                origin_y,
            } => {
                self.begin_pending_taggable_drag(item, label, origin_x, origin_y);
            }
            BrowserMsg::DragHoverTagRow { tag_id } => {
                if self.drag_in_flight() {
                    self.drag_target = Some(crate::state::BrowserDropTarget::TagRow { tag_id });
                }
            }
            BrowserMsg::DropOnTagRow { tag_id } => {
                let mut items: Vec<crate::state::BrowserTaggable> = Vec::new();
                if let Some(source) = self.drag_source.clone() {
                    items.push(crate::state::BrowserTaggable::Sample(source));
                }
                for extra in self.drag_extra.clone() {
                    items.push(crate::state::BrowserTaggable::Sample(extra));
                }
                if let Some(item) = self.tag_drag.clone() {
                    items.push(item);
                }
                let name = self
                    .tag(tag_id)
                    .map(|tag| tag.name.clone())
                    .unwrap_or_else(|| format!("#{tag_id}"));
                self.cancel_media_drag();
                if items.is_empty() {
                    action.status = Some("Nothing is being dragged".to_string());
                } else {
                    for item in &items {
                        self.set_taggable_tag(item, tag_id);
                    }
                    action.status = Some(format!(
                        "Tagged {} item{} with {name}",
                        items.len(),
                        if items.len() == 1 { "" } else { "s" }
                    ));
                    action.persist_settings = true;
                }
            }
            BrowserMsg::LocalRootWatchEvent(event) => match event {
                LocalRootWatchEvent::Changed(roots) => {
                    for root in roots {
                        if self.roots.iter().any(|configured| configured == &root) {
                            let revision = self.begin_root_scan(&root, true);
                            action.debounce_root_scans.push((root, revision));
                        }
                    }
                }
                LocalRootWatchEvent::Watching(roots) => {
                    for root in roots {
                        self.root_watch_errors.remove(&root);
                    }
                    self.refresh_scan_diagnostics();
                }
                LocalRootWatchEvent::Failed { roots, message } => {
                    for root in roots {
                        if self.roots.iter().any(|configured| configured == &root) {
                            self.root_watch_errors.insert(root, message.clone());
                        }
                    }
                    self.refresh_scan_diagnostics();
                    action.status = Some(format!("Local watch error: {message}"));
                }
            },
            other => self.update_part_3(other, action),
        }
    }

    fn update_part_3(&mut self, msg: BrowserMsg, action: &mut BrowserAction) {
        match msg {
            BrowserMsg::ReconcileLocalRoot { root, revision } => {
                if self.root_refresh_is_current(&root, revision) {
                    action.scan_root = Some((root, revision));
                }
            }
            BrowserMsg::LocalRootCatalogReconciled {
                root,
                revision,
                result,
            } => {
                if !self.root_refresh_is_current(&root, revision) {
                    return;
                }
                // Watcher-driven refreshes (Updating) happen behind the
                // user's back; they must not collapse an expanded
                // results window the way user-initiated scans do.
                let from_watcher = matches!(
                    self.root_catalog_states.get(&root),
                    Some(LocalRootCatalogState::Updating)
                );
                match result {
                    Ok(scan) => {
                        let listed = self.sources_under(&root);
                        let browsing_this_root = self.current_local_root() == Some(&root);
                        self.entries.retain(|entry| entry.root_path != root);
                        self.entries.extend(scan.entries);
                        self.entries.sort_by(|a, b| {
                            a.root_path
                                .cmp(&b.root_path)
                                .then_with(|| a.relative_path.cmp(&b.relative_path))
                        });
                        self.folders.retain(|folder| folder.root_path != root);
                        self.folders.extend(scan.folders);
                        self.folders.sort_by(|a, b| {
                            a.root_path
                                .cmp(&b.root_path)
                                .then_with(|| a.relative_path.cmp(&b.relative_path))
                        });
                        self.bump_catalog_revision();
                        let warning_count = scan.warnings.len();
                        self.root_catalog_states.insert(
                            root.clone(),
                            LocalRootCatalogState::Ready {
                                warnings: scan.warnings,
                            },
                        );
                        if !from_watcher {
                            self.reset_results_window();
                        }
                        let current_gone = browsing_this_root
                            && self.current_folder.as_ref().is_some_and(|current| {
                                !self.roots.contains(current)
                                    && !self.folders.iter().any(|f| &f.path == current)
                            });
                        if current_gone {
                            // The category on show stays.
                            self.current_folder = Some(root.clone());
                            self.expanded_local_folders.insert(root.clone());
                        }
                        self.forget_vanished(&listed);
                        self.refresh_scan_diagnostics();
                        let root_count = self
                            .entries
                            .iter()
                            .filter(|entry| entry.root_path == root)
                            .count();
                        action.status = Some(if warning_count == 0 {
                            format!("Indexed {root_count} samples in {}", root.display())
                        } else {
                            format!(
                                "Indexed {root_count} samples in {} with {warning_count} warning(s)",
                                root.display()
                            )
                        });
                    }
                    Err(error) => {
                        self.root_catalog_states.insert(
                            root.clone(),
                            LocalRootCatalogState::Stale {
                                error: error.clone(),
                            },
                        );
                        self.refresh_scan_diagnostics();
                        action.status = Some(format!(
                            "Local root unavailable; kept stale catalog for {} ({error})",
                            root.display()
                        ));
                    }
                }
            }
            BrowserMsg::RemoveSampleLibraryRoot(path) => {
                self.roots.retain(|root| root != &path);
                if self
                    .current_folder
                    .as_ref()
                    .is_some_and(|folder| folder.starts_with(&path))
                {
                    self.select_local_folder(None);
                }
                let listed = self.sources_under(&path);
                self.entries.retain(|entry| entry.root_path != path);
                self.folders.retain(|folder| folder.root_path != path);
                self.bump_catalog_revision();
                self.expanded_local_folders
                    .retain(|folder| !folder.starts_with(&path));
                self.root_catalog_states.remove(&path);
                self.root_refresh_revisions.remove(&path);
                self.root_watch_errors.remove(&path);
                self.scan_warnings.clear();
                self.scan_error = None;
                self.refresh_scan_diagnostics();
                self.forget_vanished(&listed);
                action.persist_settings = true;
                action.status = Some("Removed sample root".to_string());
            }
            BrowserMsg::SelectSpecialPlace(place) => {
                self.select_special_place(place);
                self.reset_results_window();
            }
            BrowserMsg::TogglePlacesSection(section) => {
                self.toggle_section(section);
            }
            BrowserMsg::TogglePin(source) => {
                let pinned = self.toggle_pin(source);
                action.status = Some(if pinned {
                    "Pinned".into()
                } else {
                    "Unpinned".into()
                });
                action.persist_settings = true;
            }
            BrowserMsg::TogglePinSelection(sources) => {
                let count = sources.len();
                let any_unpinned = sources.iter().any(|source| !self.is_pinned(source));
                for source in sources {
                    if any_unpinned {
                        if !self.is_pinned(&source) {
                            self.pins.push(source);
                        }
                    } else if let Some(index) = self.pins.iter().position(|p| p == &source) {
                        self.pins.remove(index);
                    }
                }
                action.status = Some(format!(
                    "{} {} item{}",
                    if any_unpinned { "Pinned" } else { "Unpinned" },
                    count,
                    if count == 1 { "" } else { "s" }
                ));
                action.persist_settings = true;
            }
            other => self.update_part_4(other, action),
        }
    }

    fn update_part_4(&mut self, msg: BrowserMsg, action: &mut BrowserAction) {
        match msg {
            BrowserMsg::SelectTagPlace(ids) => {
                self.select_tag_place(ids);
                self.reset_results_window();
            }
            BrowserMsg::ToggleTagPlace(id) => {
                self.toggle_tag_in_place(id);
                self.reset_results_window();
            }
            BrowserMsg::ToggleTagFolder(id) => {
                self.toggle_tag_folder_expanded(id);
            }
            BrowserMsg::ToggleTagFilter(id) => {
                let active = self.toggle_tag_filter(id);
                let name = self
                    .tag(id)
                    .map(|tag| tag.name.clone())
                    .unwrap_or_else(|| format!("#{id}"));
                action.status = Some(if active {
                    format!("Filtering by {name}")
                } else {
                    format!("No longer filtering by {name}")
                });
            }
            BrowserMsg::ToggleItemTag { sources, tag_id } => {
                if let Some(tag) = self.tag(tag_id) {
                    let name = tag.name.clone();
                    let add = sources.iter().any(|s| !self.tags_of(s).contains(&tag_id));
                    for source in &sources {
                        // One already as wanted stays: toggling it would
                        // take the tag from half of a mixed selection.
                        if self.tags_of(source).contains(&tag_id) != add {
                            self.toggle_item_tag(source, tag_id);
                        }
                    }
                    action.status = Some(if add {
                        format!(
                            "Tagged {} item{} with {name}",
                            sources.len(),
                            if sources.len() == 1 { "" } else { "s" }
                        )
                    } else {
                        format!(
                            "Removed {name} from {} item{}",
                            sources.len(),
                            if sources.len() == 1 { "" } else { "s" }
                        )
                    });
                    action.persist_settings = true;
                }
            }
            BrowserMsg::NewTag { apply_to, folder } => {
                let name = self.default_tag_name();
                let color = self.next_tag_color();
                let made = match folder {
                    None => self.make_tag(&name, color),
                    Some(folder_id) => self.make_tag_in(Some(folder_id), &name, color),
                };
                match made {
                    Ok(id) => {
                        for source in &apply_to {
                            self.toggle_item_tag(source, id);
                        }
                        if apply_to.is_empty() {
                            // Made from the sidebar: rename it inline.
                            self.renaming_tag = Some(id);
                            self.renaming_folder = None;
                            self.rename_text = name.clone();
                        }
                        action.status = Some(format!(
                            "Made tag {name}, tagged {} item{}",
                            apply_to.len(),
                            if apply_to.len() == 1 { "" } else { "s" }
                        ));
                        action.persist_settings = true;
                    }
                    Err(err) => action.status = Some(err),
                }
            }
            BrowserMsg::ToggleTaggableTag { item, tag_id } => {
                let name = self
                    .tag(tag_id)
                    .map(|tag| tag.name.clone())
                    .unwrap_or_else(|| format!("#{tag_id}"));
                let label = item.label();
                if self.toggle_taggable_tag(&item, tag_id) {
                    action.status = Some(format!("Tagged {label} with {name}"));
                } else {
                    action.status = Some(format!("Removed {name} from {label}"));
                }
                action.persist_settings = true;
            }
            BrowserMsg::NewTagForTaggable { item, folder } => {
                let name = self.default_tag_name();
                let color = self.next_tag_color();
                let made = match folder {
                    None => self.make_tag(&name, color),
                    Some(folder_id) => self.make_tag_in(Some(folder_id), &name, color),
                };
                match made {
                    Ok(id) => {
                        self.set_taggable_tag(&item, id);
                        // Made from a device row's menu: rename it inline.
                        self.renaming_tag = Some(id);
                        self.renaming_folder = None;
                        self.rename_text = name.clone();
                        action.status = Some(format!("Made tag {name}, tagged {}", item.label()));
                        action.persist_settings = true;
                    }
                    Err(err) => action.status = Some(err),
                }
            }
            BrowserMsg::NewTagFolder { parent } => {
                let name = self.default_folder_name();
                match self.make_folder(parent, &name) {
                    Ok(id) => {
                        self.expanded_tag_folders.insert(id);
                        self.renaming_folder = Some(id);
                        // Or Enter would rename the tag being typed before.
                        self.renaming_tag = None;
                        self.rename_text = name;
                        action.persist_settings = true;
                    }
                    Err(err) => action.status = Some(err),
                }
            }
            BrowserMsg::StartRenameTag(id) => {
                let name = self.tag(id).map(|tag| tag.name.clone());
                if let Some(name) = name {
                    self.renaming_tag = Some(id);
                    self.renaming_folder = None;
                    self.rename_text = name;
                }
            }
            BrowserMsg::StartRenameFolder(id) => {
                fn find_name(nodes: &[crate::state::TagFolderNode], id: u32) -> Option<String> {
                    for node in nodes {
                        if node.id == id {
                            return Some(node.name.clone());
                        }
                        if let Some(found) = find_name(&node.folders, id) {
                            return Some(found);
                        }
                    }
                    None
                }
                if let Some(name) = find_name(&self.tag_tree, id) {
                    self.renaming_folder = Some(id);
                    self.renaming_tag = None;
                    self.rename_text = name;
                }
            }
            other => self.update_part_5(other, action),
        }
    }

    fn update_part_5(&mut self, msg: BrowserMsg, action: &mut BrowserAction) {
        match msg {
            BrowserMsg::RenameTextChanged(text) => {
                self.rename_text = text;
            }
            BrowserMsg::CommitRename => {
                let renaming_tag = self.renaming_tag.take();
                let renaming_folder = self.renaming_folder.take();
                let text = std::mem::take(&mut self.rename_text);
                let result = if let Some(id) = renaming_tag {
                    self.rename_tag(id, &text)
                } else if let Some(id) = renaming_folder {
                    self.rename_folder(id, &text)
                } else {
                    Ok(())
                };
                if let Err(err) = result {
                    action.status = Some(err);
                } else if renaming_tag.is_some() || renaming_folder.is_some() {
                    action.persist_settings = true;
                }
            }
            BrowserMsg::CancelRename => {
                self.renaming_tag = None;
                self.renaming_folder = None;
                self.rename_text.clear();
            }
            BrowserMsg::RecolorTag { id, color } => {
                if self.recolor_tag(id, color) {
                    action.persist_settings = true;
                }
            }
            BrowserMsg::RequestRemoveTag(id) => {
                self.confirm_remove_tag = if self.confirm_remove_tag == Some(id) {
                    None
                } else {
                    Some(id)
                };
                self.confirm_remove_folder = None;
            }
            BrowserMsg::RequestRemoveTagFolder(id) => {
                self.confirm_remove_folder = if self.confirm_remove_folder == Some(id) {
                    None
                } else {
                    Some(id)
                };
                self.confirm_remove_tag = None;
            }
            BrowserMsg::RemoveTag(id) => {
                self.confirm_remove_tag = None;
                let name = self
                    .tag(id)
                    .map(|tag| tag.name.clone())
                    .unwrap_or_else(|| format!("#{id}"));
                let carriers = self.remove_tag(id);
                action.status = Some(format!(
                    "Removed tag {name} ({carriers} item{})",
                    if carriers == 1 { "" } else { "s" }
                ));
                action.persist_settings = true;
            }
            BrowserMsg::RemoveTagFolder(id) => {
                self.confirm_remove_folder = None;
                let moved = self.remove_folder(id);
                action.status = Some(format!(
                    "Removed tag folder, {moved} row{} lifted",
                    if moved == 1 { "" } else { "s" }
                ));
                action.persist_settings = true;
            }
            BrowserMsg::ShowEntryInFolder(source) => {
                if let MediaSourceRef::LocalFile { path } = &source {
                    if let Some(parent) = path.parent() {
                        if self.roots.iter().any(|root| parent.starts_with(root)) {
                            self.special_place = None;
                            self.select_local_folder(Some(parent.to_path_buf()));
                        }
                    }
                }
            }
            BrowserMsg::SetKeyboardFocus { .. }
            | BrowserMsg::ToggleSampleBrowser
            | BrowserMsg::BeginDockResize
            | BrowserMsg::ResizeDock { .. }
            | BrowserMsg::EndDockResize
            | BrowserMsg::NudgeDockWidth { .. }
            | BrowserMsg::SampleBrowserSearchChanged { .. }
            | BrowserMsg::SelectLocalFolder { .. }
            | BrowserMsg::ToggleLocalFolder { .. }
            | BrowserMsg::CycleSearchScope
            | BrowserMsg::ShowMoreLocalResults
            | BrowserMsg::SetBrowserCategory { .. }
            | BrowserMsg::BeginPendingDrag { .. }
            | BrowserMsg::BeginPendingDragMany { .. }
            | BrowserMsg::PendingDragMoved { .. }
            | BrowserMsg::DragHoverTrack { .. }
            | BrowserMsg::DragHoverEmptyArrangement { .. }
            | BrowserMsg::DragHoverSampler { .. }
            | BrowserMsg::DragHoverDrumRackPad { .. }
            | BrowserMsg::DragHoverDrumRack { .. }
            | BrowserMsg::DragHoverRack { .. }
            | BrowserMsg::DragHoverDevicePanel { .. }
            | BrowserMsg::LeaveDragTarget { .. }
            | BrowserMsg::DragHoverClipSlot { .. }
            | BrowserMsg::DragHoverNewTrackSlot { .. }
            | BrowserMsg::DesktopFileHovered { .. }
            | BrowserMsg::DesktopFileDropped { .. }
            | BrowserMsg::DesktopDragLeft
            | BrowserMsg::DesktopPointerMoved
            | BrowserMsg::DesktopPointerOffTargets
            | BrowserMsg::ClearDragTarget
            | BrowserMsg::CancelDrag { .. }
            | BrowserMsg::DragGhostRead { .. }
            | BrowserMsg::EndDragSample
            | BrowserMsg::BeginPendingTaggableDrag { .. }
            | BrowserMsg::DragHoverTagRow { .. }
            | BrowserMsg::DropOnTagRow { .. }
            | BrowserMsg::LocalRootWatchEvent { .. }
            | BrowserMsg::ReconcileLocalRoot { .. }
            | BrowserMsg::LocalRootCatalogReconciled { .. }
            | BrowserMsg::RemoveSampleLibraryRoot { .. }
            | BrowserMsg::SelectSpecialPlace { .. }
            | BrowserMsg::TogglePlacesSection { .. }
            | BrowserMsg::TogglePin { .. }
            | BrowserMsg::TogglePinSelection { .. }
            | BrowserMsg::SelectTagPlace { .. }
            | BrowserMsg::ToggleTagPlace { .. }
            | BrowserMsg::ToggleTagFolder { .. }
            | BrowserMsg::ToggleTagFilter { .. }
            | BrowserMsg::ToggleItemTag { .. }
            | BrowserMsg::NewTag { .. }
            | BrowserMsg::ToggleTaggableTag { .. }
            | BrowserMsg::NewTagForTaggable { .. }
            | BrowserMsg::NewTagFolder { .. }
            | BrowserMsg::StartRenameTag { .. }
            | BrowserMsg::StartRenameFolder { .. } => {}
        }
    }
}
