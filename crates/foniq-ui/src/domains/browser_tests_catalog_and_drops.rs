//! Browser-domain tests: catalogs, search scope, results and drops.

use super::*;

#[test]
fn watcher_failures_are_scoped_to_the_affected_root() {
    let samples = PathBuf::from("/samples");
    let other = PathBuf::from("/other");
    let mut browser = BrowserState {
        roots: vec![samples.clone(), other.clone()],
        ..BrowserState::default()
    };

    browser.update(BrowserMsg::LocalRootWatchEvent(
        crate::message::LocalRootWatchEvent::Failed {
            roots: vec![samples.clone()],
            message: "watch limit reached".into(),
        },
    ));

    assert_eq!(browser.root_catalog_label(&samples), "WATCH ERR");
    assert_eq!(browser.root_catalog_label(&other), "PENDING");
    assert!(browser.root_catalog_message(&samples).is_some());
    assert!(browser.root_catalog_message(&other).is_none());
}

#[test]
fn affected_root_reconciliation_preserves_other_catalogs_and_updates_search() {
    fn entry(root: &std::path::Path, name: &str) -> crate::state::SampleBrowserEntry {
        crate::state::SampleBrowserEntry {
            source: MediaSourceRef::LocalFile {
                path: root.join(name),
            },
            name: name.into(),
            root_path: root.to_path_buf(),
            relative_path: PathBuf::from(name),
            format: "WAV".into(),
            duration_seconds: None,
            channels: None,
            sample_rate: None,
            file_size: Some(1),
            modified: None,
            search_text: name.to_lowercase(),
        }
    }

    let samples = PathBuf::from("/samples");
    let other = PathBuf::from("/other");
    let mut browser = BrowserState {
        roots: vec![samples.clone(), other.clone()],
        entries: vec![entry(&samples, "old.wav"), entry(&other, "keep.wav")],
        ..BrowserState::default()
    };
    let revision = browser.begin_root_scan(&samples, true);

    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root: samples.clone(),
        revision,
        result: Ok(crate::message::SampleLibraryScanResult {
            entries: vec![entry(&samples, "new.wav")],
            folders: Vec::new(),
            warnings: Vec::new(),
        }),
    });

    assert!(browser.entries.iter().any(|entry| entry.name == "new.wav"));
    assert!(browser.entries.iter().any(|entry| entry.name == "keep.wav"));
    assert!(!browser.entries.iter().any(|entry| entry.name == "old.wav"));
    browser.select_local_folder(Some(samples));
    assert!(browser.local_entry_is_result(
        browser
            .entries
            .iter()
            .find(|entry| entry.name == "new.wav")
            .unwrap(),
        "new"
    ));
}

#[test]
fn manual_rescan_repairs_a_stale_root_without_discarding_old_data_first() {
    let root = PathBuf::from("/samples");
    let mut browser = BrowserState {
        roots: vec![root.clone()],
        entries: vec![crate::state::SampleBrowserEntry {
            source: MediaSourceRef::LocalFile {
                path: root.join("old.wav"),
            },
            name: "old.wav".into(),
            root_path: root.clone(),
            relative_path: PathBuf::from("old.wav"),
            format: "WAV".into(),
            duration_seconds: None,
            channels: None,
            sample_rate: None,
            file_size: Some(1),
            modified: None,
            search_text: "old.wav".into(),
        }],
        ..BrowserState::default()
    };
    let revision = browser.begin_root_scan(&root, true);
    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root: root.clone(),
        revision,
        result: Err("offline".into()),
    });
    assert_eq!(browser.root_catalog_label(&root), "STALE");
    assert_eq!(browser.entries.len(), 1);

    let revision = browser.begin_root_scan(&root, false);
    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root: root.clone(),
        revision,
        result: Ok(crate::message::SampleLibraryScanResult {
            entries: Vec::new(),
            folders: Vec::new(),
            warnings: Vec::new(),
        }),
    });

    assert_eq!(browser.root_catalog_label(&root), "READY");
    assert!(browser.entries.is_empty());
    assert!(browser.scan_error.is_none());
}

#[test]
fn local_search_scope_widens_from_folder_to_root_to_everywhere() {
    let mut browser = BrowserState {
        roots: vec![PathBuf::from("/samples"), PathBuf::from("/other")],
        ..BrowserState::default()
    };
    browser.select_local_folder(Some(PathBuf::from("/samples/drums")));

    assert_eq!(browser.search_scope_label(), "THIS FOLDER");
    assert!(browser.path_is_in_search_scope(std::path::Path::new("/samples/drums/kick.wav")));
    assert!(!browser.path_is_in_search_scope(std::path::Path::new("/samples/bass/sub.wav")));

    browser.update(BrowserMsg::CycleSearchScope);
    assert_eq!(browser.search_scope_label(), "THIS ROOT");
    assert!(browser.path_is_in_search_scope(std::path::Path::new("/samples/bass/sub.wav")));
    assert!(!browser.path_is_in_search_scope(std::path::Path::new("/other/kick.wav")));

    browser.update(BrowserMsg::CycleSearchScope);
    assert_eq!(browser.search_scope_label(), "EVERYWHERE");
    assert!(browser.path_is_in_search_scope(std::path::Path::new("/other/kick.wav")));
}

#[test]
fn local_filtering_uses_immediate_children_for_navigation_and_subtrees_for_search() {
    fn entry(root: &str, relative: &str) -> crate::state::SampleBrowserEntry {
        let root_path = PathBuf::from(root);
        let relative_path = PathBuf::from(relative);
        let path = root_path.join(&relative_path);
        crate::state::SampleBrowserEntry {
            source: MediaSourceRef::LocalFile { path },
            name: relative_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            root_path,
            relative_path: relative_path.clone(),
            format: "WAV".into(),
            duration_seconds: None,
            channels: None,
            sample_rate: None,
            file_size: Some(4),
            modified: None,
            search_text: relative_path.display().to_string().to_lowercase(),
        }
    }

    let mut browser = BrowserState {
        roots: vec![PathBuf::from("/samples"), PathBuf::from("/other")],
        ..BrowserState::default()
    };
    browser.select_local_folder(Some(PathBuf::from("/samples/drums")));
    let immediate = entry("/samples", "drums/kick.wav");
    let nested = entry("/samples", "drums/one-shots/kick-deep.wav");
    let sibling = entry("/samples", "bass/kick-bass.wav");
    let other_root = entry("/other", "kick-other.wav");

    assert!(browser.local_entry_is_result(&immediate, ""));
    assert!(!browser.local_entry_is_result(&nested, ""));
    assert!(browser.local_entry_is_result(&immediate, "kick"));
    assert!(browser.local_entry_is_result(&nested, "kick"));
    assert!(!browser.local_entry_is_result(&sibling, "kick"));

    browser.cycle_search_scope();
    assert!(browser.local_entry_is_result(&sibling, "kick"));
    assert!(!browser.local_entry_is_result(&other_root, "kick"));

    browser.cycle_search_scope();
    assert!(browser.local_entry_is_result(&other_root, "kick"));
}

#[test]
fn selecting_a_folder_expands_it_and_resets_the_result_window() {
    let mut browser = BrowserState {
        results_visible_limit: 800,
        search_scope: crate::state::BrowserSearchScope::Everywhere,
        ..BrowserState::default()
    };
    let folder = PathBuf::from("/samples/drums");

    browser.update(BrowserMsg::SelectLocalFolder(Some(folder.clone())));

    assert_eq!(browser.current_folder, Some(folder.clone()));
    assert!(browser.expanded_local_folders.contains(&folder));
    assert_eq!(
        browser.search_scope,
        crate::state::BrowserSearchScope::SelectedFolder
    );
    assert_eq!(
        browser.results_visible_limit,
        crate::state::BROWSER_RESULTS_PAGE_SIZE
    );
}

#[test]
fn large_results_are_rendered_in_bounded_windows_without_losing_total() {
    let mut browser = BrowserState::default();
    let total = 25_000;

    assert_eq!(
        browser.visible_result_count(total),
        crate::state::BROWSER_RESULTS_PAGE_SIZE
    );
    assert!(browser.has_more_results(total));

    browser.update(BrowserMsg::ShowMoreLocalResults);
    assert_eq!(
        browser.visible_result_count(total),
        crate::state::BROWSER_RESULTS_PAGE_SIZE * 2
    );
    assert!(browser.has_more_results(total));
}


#[test]
fn a_device_panel_hover_names_the_outcome_before_release() {
    let mut b = dragging();
    let track_id = TrackId::new();
    let action = b.update(BrowserMsg::DragHoverDevicePanel {
        track_id,
        drop: DevicePanelDrop::ReplaceWithSampler {
            instrument: "Surge XT".into(),
        },
    });
    assert_eq!(
        b.drag_target,
        Some(crate::state::BrowserDropTarget::DevicePanel {
            track_id,
            drop: DevicePanelDrop::ReplaceWithSampler {
                instrument: "Surge XT".into(),
            },
        })
    );
    assert_eq!(
        action.status.as_deref(),
        Some("Replace Surge XT with Sampler")
    );
}

#[test]
fn a_sampler_card_hover_says_the_drop_loads_into_it() {
    let mut b = dragging();
    let action = b.update(BrowserMsg::DragHoverSampler {
        track_id: TrackId::new(),
    });
    assert_eq!(action.status.as_deref(), Some("Load into Sampler"));
}

#[test]
fn a_drum_rack_card_off_its_pads_names_the_selected_pad() {
    let mut b = dragging();
    let track_id = TrackId::new();
    let action = b.update(BrowserMsg::DragHoverDrumRack {
        track_id,
        pad_index: 3,
    });
    assert_eq!(
        b.drag_target,
        Some(crate::state::BrowserDropTarget::DrumRack {
            track_id,
            pad_index: 3
        })
    );
    assert_eq!(
        action.status.as_deref(),
        Some("Load into selected Drum Rack pad 4")
    );
}

#[test]
fn a_drum_rack_pad_hover_says_the_drop_loads_into_it() {
    let mut b = dragging();
    let action = b.update(BrowserMsg::DragHoverDrumRackPad {
        track_id: TrackId::new(),
        pad_index: 2,
    });
    assert_eq!(action.status.as_deref(), Some("Load into Drum Rack pad 3"));
}

#[test]
fn an_instrument_card_under_the_cursor_outranks_the_panel_behind_it() {
    let track_id = TrackId::new();
    let panel = || BrowserMsg::DragHoverDevicePanel {
        track_id,
        drop: DevicePanelDrop::AddSampler,
    };
    for card in [
        BrowserMsg::DragHoverSampler { track_id },
        BrowserMsg::DragHoverDrumRackPad {
            track_id,
            pad_index: 2,
        },
        BrowserMsg::DragHoverDrumRack {
            track_id,
            pad_index: 0,
        },
    ] {
        let mut b = dragging();
        b.update(card);
        let under_cursor = b.drag_target.clone();
        let action = b.update(panel());
        assert_eq!(b.drag_target, under_cursor);
        assert_eq!(action.status, None);
    }
}

#[test]
fn a_pad_under_the_cursor_outranks_the_rack_card_around_it() {
    let mut b = dragging();
    let track_id = TrackId::new();
    b.update(BrowserMsg::DragHoverDrumRackPad {
        track_id,
        pad_index: 2,
    });
    let action = b.update(BrowserMsg::DragHoverDrumRack {
        track_id,
        pad_index: 0,
    });
    assert_eq!(
        b.drag_target,
        Some(crate::state::BrowserDropTarget::DrumRackPad {
            track_id,
            pad_index: 2
        })
    );
    assert_eq!(action.status, None);
}

#[test]
fn clearing_the_target_puts_the_status_back_to_the_drag_itself() {
    let mut b = dragging();
    b.drag_label = Some("kick.wav".into());
    b.update(BrowserMsg::DragHoverDevicePanel {
        track_id: TrackId::new(),
        drop: DevicePanelDrop::ReplaceWithSampler {
            instrument: "Surge XT".into(),
        },
    });
    let action = b.update(BrowserMsg::ClearDragTarget);
    assert!(b.drag_target.is_none());
    assert!(action.status.unwrap().starts_with("Moving kick.wav"));
}

#[test]
fn leaving_a_target_clears_only_that_target() {
    let mut b = dragging();
    b.drag_label = Some("kick.wav".into());
    let track_id = TrackId::new();
    b.update(BrowserMsg::DragHoverDrumRackPad {
        track_id,
        pad_index: 2,
    });
    let pad = |pad_index| crate::state::BrowserDropTarget::DrumRackPad {
        track_id,
        pad_index,
    };
    let action = b.update(BrowserMsg::LeaveDragTarget(pad(1)));
    assert_eq!(b.drag_target, Some(pad(2)));
    assert_eq!(action.status, None);
    let action = b.update(BrowserMsg::LeaveDragTarget(pad(2)));
    assert!(b.drag_target.is_none());
    assert!(action.status.unwrap().starts_with("Moving kick.wav"));
}

#[test]
fn the_status_and_the_ghost_read_each_target_from_one_place() {
    let track_id = TrackId::new();
    for hover in [
        BrowserMsg::DragHoverTrack {
            track_id,
            beat: 4.0,
            compatible: true,
        },
        BrowserMsg::DragHoverEmptyArrangement { beat: 2.0 },
        BrowserMsg::DragHoverSampler { track_id },
        BrowserMsg::DragHoverDrumRackPad {
            track_id,
            pad_index: 1,
        },
        BrowserMsg::DragHoverDrumRack {
            track_id,
            pad_index: 1,
        },
        BrowserMsg::DragHoverDevicePanel {
            track_id,
            drop: DevicePanelDrop::AddSampler,
        },
    ] {
        let mut b = dragging();
        let action = b.update(hover);
        let target = b.drag_target.clone().unwrap();
        assert!(!target.status(DragMedia::Audio).is_empty());
        assert_eq!(action.status, Some(target.status(DragMedia::Audio)));
        assert!(target.accepts_drop());
        // The zone or lane names the outcome; the ghost only carries the
        // sample and says whether the drop is taken.
        assert_eq!(b.drag_accepted(), Some(true));
    }
    let mut b = dragging();
    b.update(BrowserMsg::DragHoverTrack {
        track_id,
        beat: 4.0,
        compatible: false,
    });
    assert_eq!(b.drag_accepted(), Some(false));
    b.update(BrowserMsg::ClearDragTarget);
    assert_eq!(b.drag_accepted(), None);
}

#[test]
fn a_drum_rack_card_drop_highlights_the_pad_it_loads() {
    let mut b = dragging();
    let track_id = TrackId::new();
    b.update(BrowserMsg::DragHoverDrumRack {
        track_id,
        pad_index: 3,
    });
    assert_eq!(b.drum_pad_drop_target(track_id), Some(3));
    assert_eq!(b.drum_pad_drop_target(TrackId::new()), None);
    b.update(BrowserMsg::DragHoverDrumRackPad {
        track_id,
        pad_index: 2,
    });
    assert_eq!(b.drum_pad_drop_target(track_id), Some(2));
}

#[test]
fn leaving_the_panel_clears_it_even_when_its_outcome_changed() {
    let mut b = dragging();
    let track_id = TrackId::new();
    b.update(BrowserMsg::DragHoverDevicePanel {
        track_id,
        drop: DevicePanelDrop::AddSampler,
    });
    b.update(BrowserMsg::LeaveDragTarget(
        crate::state::BrowserDropTarget::DevicePanel {
            track_id,
            drop: DevicePanelDrop::ReplaceWithSampler {
                instrument: "Surge XT".into(),
            },
        },
    ));
    assert!(b.drag_target.is_none());
}

#[test]
fn leaving_a_card_hands_the_hover_back_to_the_panel() {
    let mut b = dragging();
    let track_id = TrackId::new();
    b.update(BrowserMsg::DragHoverSampler { track_id });
    b.update(BrowserMsg::LeaveDragTarget(
        crate::state::BrowserDropTarget::Sampler { track_id },
    ));
    b.update(BrowserMsg::DragHoverDevicePanel {
        track_id,
        drop: DevicePanelDrop::AddSampler,
    });
    assert_eq!(
        b.drag_target,
        Some(crate::state::BrowserDropTarget::DevicePanel {
            track_id,
            drop: DevicePanelDrop::AddSampler,
        })
    );
}

#[test]
fn only_the_hovered_lane_marks_a_refusal_zone() {
    let hovered = TrackId::new();
    let mut b = dragging();
    b.update(BrowserMsg::DragHoverTrack {
        track_id: hovered,
        beat: 1.0,
        compatible: false,
    });
    assert_eq!(b.lane_drop_zone(hovered), b.drop_zone());
    assert!(b.lane_drop_zone(hovered).is_some());
    assert_eq!(b.lane_drop_zone(TrackId::new()), None);
}

#[test]
fn the_audition_status_says_what_the_selection_and_audition_are_doing() {
    use crate::state::{AuditionMode, AuditionStatus};
    let midi = MediaSourceRef::LocalFile {
        path: "/samples/bass.mid".into(),
    };
    let mut browser = BrowserState::default();
    assert_eq!(browser.audition_status(), AuditionStatus::Select);
    browser.waveform_audio = Some(Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; 4]],
        sample_rate: 44_100,
    }));
    assert_eq!(
        browser.audition_status(),
        AuditionStatus::Ready(AuditionMode::Warp)
    );

    browser.select_source(midi);
    assert!(browser.selected_is_midi());
    browser.waveform_error = Some("unreadable".into());
    assert_eq!(browser.audition_status(), AuditionStatus::Unavailable);
    assert!(!browser.audition_status().keeps_its_width());

    browser.audition_playing = true;
    browser.audition_playback_mode = Some(AuditionMode::Raw);
    browser.audition_mode = AuditionMode::Raw;
    assert_eq!(browser.audition_status().label(), "RAW");
    browser.audition_mode = AuditionMode::Warp;
    assert_eq!(browser.audition_status(), AuditionStatus::Warping);
    browser.audition_playback_mode = None;
    assert_eq!(browser.audition_status().label(), "PLAYING");

    browser.audition_queued = true;
    assert_eq!(browser.audition_status().label(), "QUEUED");
    browser.audition_loading = true;
    assert_eq!(browser.audition_status(), AuditionStatus::Preparing);
    browser.audition_playback_mode = Some(AuditionMode::Raw);
    assert_eq!(browser.audition_status(), AuditionStatus::Warping);
    assert!(browser.audition_status().keeps_its_width());
}

#[test]
fn preview_cache_remembers_recent_files_and_evicts_the_oldest() {
    let mut browser = BrowserState::default();
    let audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; 64]],
        sample_rate: 44_100,
    });
    let source = |name: &str| MediaSourceRef::LocalFile {
        path: PathBuf::from(name),
    };
    for name in ["a.wav", "b.wav"] {
        browser.selected_source = Some(source(name));
        browser.install_waveform(source(name), analysed(audio.clone(), None));
    }
    assert!(browser
        .cached_preview(std::path::Path::new("a.wav"))
        .is_some());
    assert!(browser
        .cached_preview(std::path::Path::new("b.wav"))
        .is_some());
    assert!(browser
        .cached_preview(std::path::Path::new("c.wav"))
        .is_none());
    // Re-installing the same file refreshes its recency.
    browser.selected_source = Some(source("a.wav"));
    browser.install_waveform(source("a.wav"), analysed(audio.clone(), None));
    browser.selected_source = Some(source("c.wav"));
    browser.install_waveform(source("c.wav"), analysed(audio, None));
    assert!(browser
        .cached_preview(std::path::Path::new("a.wav"))
        .is_some());
    assert!(browser
        .cached_preview(std::path::Path::new("c.wav"))
        .is_some());
}

#[test]
fn preview_playhead_shows_the_dragged_position_while_stopped() {
    let mut browser = BrowserState::default();
    let audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; 1_000]],
        sample_rate: 44_100,
    });
    browser.waveform_audio = Some(audio);
    assert_eq!(browser.preview_playhead_fraction(), None);
    browser.audition_position_frames = 500;
    assert_eq!(browser.preview_playhead_fraction(), Some(0.5));
}

#[test]
fn warp_reads_an_ambiguous_loop_at_the_octave_of_the_project() {
    use crate::warp::LoopGridFit;
    // Two bars at 174 BPM last as long as one bar at 87: heard at half time,
    // the loop was fitted to 87 and Warp played it twice as fast as Raw.
    let heard_half = LoopGridFit {
        bars: 1,
        source_bpm: 87.0,
    };
    assert_eq!(
        heard_half.nearest_reading("amen.wav", 174.0),
        LoopGridFit {
            bars: 2,
            source_bpm: 174.0
        }
    );
    // A hip-hop loop in a hip-hop project stays where it is.
    assert_eq!(heard_half.nearest_reading("amen.wav", 90.0), heard_half);
    // Read at 174 in an 87 project, it is halved back.
    let doubled = LoopGridFit {
        bars: 2,
        source_bpm: 174.0,
    };
    assert_eq!(doubled.nearest_reading("amen.wav", 87.0), heard_half);
    // A tempo in the name does not pin the reading: 87 BPM in a 174 BPM
    // project is read at 174, so Warp does not play it twice as fast as Raw.
    assert_eq!(
        heard_half.nearest_reading("break_87bpm.wav", 174.0),
        LoopGridFit {
            bars: 2,
            source_bpm: 174.0
        }
    );
    // A phrase fitted by its name alone has no bars to keep on the grid.
    let phrase = LoopGridFit {
        bars: 30,
        source_bpm: 86.0,
    };
    assert_eq!(
        phrase.nearest_reading("a_86bpm.wav", 174.0).source_bpm,
        172.0
    );
    // Neither the number of bars nor the usual tempo range stops a reading:
    // sixteen bars at 87 are thirty-two at 174, not twice Raw's speed.
    let long = LoopGridFit {
        bars: 16,
        source_bpm: 87.0,
    };
    assert_eq!(long.nearest_reading("loop.wav", 174.0).source_bpm, 174.0);
    let one_bar = LoopGridFit {
        bars: 1,
        source_bpm: 120.0,
    };
    assert_eq!(one_bar.nearest_reading("loop.wav", 60.0).source_bpm, 60.0);
    // Whatever the loop and the project, Warp stays near Raw's speed.
    for project in [40.0, 87.0, 124.0, 174.0, 300.0] {
        for source_bpm in [60.0, 87.0, 105.0, 150.0, 200.0] {
            let fit = LoopGridFit {
                bars: 4,
                source_bpm,
            };
            let speed = project / fit.nearest_reading("l.wav", project).source_bpm;
            assert!(
                (0.7..=1.42).contains(&speed),
                "{source_bpm} in {project}: {speed}"
            );
        }
    }
    // The drag ghost is as long as the clip the drop makes: one bar at 87
    // lands as two bars of a 174 project.
    let half = LoopGridFit {
        bars: 1,
        source_bpm: 87.0,
    };
    let seconds = 4.0 * 60.0 / 87.0;
    let beats = crate::state::AuditionMode::Warp
        .imported_beats(seconds, Some(half), 174.0)
        .unwrap();
    assert!((beats - 8.0).abs() < 0.01, "{beats}");
}

#[test]
fn a_new_tag_folder_ends_the_tag_rename_in_progress() {
    let mut browser = BrowserState::default();
    browser.update(BrowserMsg::NewTag {
        apply_to: Vec::new(),
        folder: None,
    });
    let tag = browser.renaming_tag.expect("a new tag is renamed inline");
    browser.update(BrowserMsg::NewTagFolder { parent: None });
    browser.update(BrowserMsg::RenameTextChanged("Drums".into()));
    browser.update(BrowserMsg::CommitRename);
    assert_ne!(browser.tag(tag).unwrap().name, "Drums");
}
