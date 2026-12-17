//! Browser-domain tests: dock layout, selection and auditions.

use super::*;

#[test]
fn toggle_persists_settings() {
    let mut b = BrowserState::default();
    let action = b.update(BrowserMsg::ToggleSampleBrowser);
    assert!(!b.open);
    assert!(action.persist_settings);
}

#[test]
fn dock_width_clamps_and_persists_only_when_committed() {
    let mut browser = BrowserState::default();

    let action = browser.update(BrowserMsg::BeginDockResize);
    assert!(!action.persist_settings);
    browser.update(BrowserMsg::ResizeDock(900.0));
    assert_eq!(browser.dock_width, crate::state::BROWSER_DOCK_MAX_WIDTH);
    let action = browser.update(BrowserMsg::EndDockResize);
    assert!(action.persist_settings);

    let action = browser.update(BrowserMsg::NudgeDockWidth(-1_000.0));
    assert_eq!(browser.dock_width, crate::state::BROWSER_DOCK_MIN_WIDTH);
    assert!(action.persist_settings);
}

#[test]
fn dock_yields_to_arrange_without_forgetting_preference() {
    let mut browser = BrowserState::default();
    browser.set_dock_width(620.0);
    assert_eq!(browser.effective_dock_width(1_500.0), 620.0);
    assert_eq!(browser.effective_dock_width(900.0), 340.0);
    assert_eq!(browser.dock_width, 620.0);
    assert!((browser.places_pane_width(900.0) - 124.0).abs() < f32::EPSILON * 100.0);
}

#[test]
fn splitter_drag_tracks_the_cursor_at_the_narrow_window_yield_point() {
    let mut browser = BrowserState::default();
    let window = 900.0;

    // Dragging past the yield point stores the width the layout
    // can actually render, so the handle stays under the cursor.
    browser.set_dock_width(browser.dock_drag_width(620.0, window));
    assert_eq!(browser.dock_width, browser.effective_dock_width(window));
    assert_eq!(browser.dock_width, 340.0);

    // A wide window leaves drags untouched within the static range, the
    // card's edge staying under the cursor in the middle of the gap.
    browser.set_dock_width(browser.dock_drag_width(632.0, 1_500.0));
    assert_eq!(browser.dock_width, 620.0);
}

#[test]
fn resizing_keeps_one_places_and_results_shell_without_changing_context() {
    let mut browser = BrowserState {
        search: "break".into(),
        current_folder: Some(PathBuf::from("/samples")),
        selected_source: Some(MediaSourceRef::LocalFile {
            path: PathBuf::from("/samples/break.wav"),
        }),
        ..BrowserState::default()
    };
    browser.set_dock_width(350.0);
    assert!((browser.places_pane_width(1_400.0) - 126.0).abs() < f32::EPSILON * 100.0);
    browser.set_dock_width(460.0);
    assert!((browser.places_pane_width(1_400.0) - 165.6).abs() < f32::EPSILON * 100.0);
    browser.set_dock_width(580.0);
    assert!((browser.places_pane_width(1_400.0) - 176.0).abs() < f32::EPSILON * 100.0);
    assert_eq!(browser.search, "break");
    assert_eq!(browser.current_folder, Some(PathBuf::from("/samples")));
    assert!(browser.selected_source.is_some());
}

#[test]
fn results_table_promotes_metadata_to_columns_only_when_space_allows() {
    let mut browser = BrowserState::default();

    browser.set_dock_width(crate::state::BROWSER_DOCK_MIN_WIDTH);
    assert!(!browser.results_use_wide_columns(1_400.0));

    browser.set_dock_width(crate::state::BROWSER_DOCK_DEFAULT_WIDTH);
    assert!(!browser.results_use_wide_columns(1_400.0));

    browser.set_dock_width(crate::state::BROWSER_DOCK_MAX_WIDTH);
    assert!(browser.results_use_wide_columns(1_400.0));
}

#[test]
fn changing_selection_clears_waveform_and_rejects_stale_decode() {
    let first = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/first.wav"),
    };
    let second = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/second.wav"),
    };
    let audio = std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0, 0.8, -0.4]],
        sample_rate: 44_100,
    });
    let mut browser = BrowserState::default();

    browser.select_source(first.clone());
    let generation = browser.begin_audition_load(&first);
    assert!(browser.install_audition(
        generation,
        first.clone(),
        analysed(std::sync::Arc::clone(&audio), None)
    ));
    assert!(browser.waveform_audio.is_some());
    assert!(!browser.audition_playing);

    browser.select_source(second);
    assert!(browser.waveform_audio.is_none());
    assert!(!browser.install_audition(generation, first, analysed(audio, None)));
    assert!(browser.waveform_audio.is_none());
}

#[test]
fn stopping_or_superseding_an_audition_invalidates_in_flight_decodes() {
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/loop.wav"),
    };
    let audio = std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0, 0.8, -0.4]],
        sample_rate: 44_100,
    });
    let mut browser = BrowserState::default();
    browser.select_source(source.clone());

    // Escape/Stop/toggle-off cancel the request even though the
    // source stays selected: the stale decode must not play.
    let stopped = browser.begin_audition_load(&source);
    browser.cancel_audition_requests();
    assert!(!browser.audition_request_is_current(stopped));
    assert!(!browser.install_audition(
        stopped,
        source.clone(),
        analysed(std::sync::Arc::clone(&audio), None)
    ));
    assert!(!browser.audition_playing);

    // A newer request supersedes an older one for the same source.
    let old = browser.begin_audition_load(&source);
    let new = browser.begin_audition_load(&source);
    assert!(!browser.install_audition(
        old,
        source.clone(),
        analysed(std::sync::Arc::clone(&audio), None)
    ));
    assert!(browser.install_audition(new, source, analysed(audio, None)));
    assert!(!browser.audition_playing);
}

#[test]
fn audition_defaults_on_and_remembers_clamped_gain_state() {
    let mut browser = BrowserState::default();
    assert!(browser.audition_enabled);
    assert_eq!(browser.audition_gain, 1.0);
    assert_eq!(browser.audition_mode, crate::state::AuditionMode::Warp);

    assert!(!browser.toggle_audition_enabled());
    browser.set_audition_gain(3.0);
    assert_eq!(browser.audition_gain, 2.0);
    browser.set_audition_gain(-1.0);
    assert_eq!(browser.audition_gain, 0.0);
}

#[test]
fn audition_playhead_tracks_the_active_buffer_and_hides_when_stopped() {
    let audio = std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; 1_000]],
        sample_rate: 44_100,
    });
    let mut audition_audio = crate::state::EngineHeld::default();
    audition_audio.hand(audio);
    let mut browser = BrowserState {
        audition_audio,
        audition_playing: true,
        audition_position_frames: 250,
        ..BrowserState::default()
    };

    assert_eq!(browser.audition_playhead_fraction(), Some(0.25));
    browser.stop_audition_state();
    assert_eq!(browser.audition_playhead_fraction(), None);
}

#[test]
fn warp_import_resolves_the_same_grid_fit_without_confirmation() {
    let browser = BrowserState {
        audition_mode: crate::state::AuditionMode::Warp,
        ..BrowserState::default()
    };

    let frames = (4.0 * 4.0 * 60.0 / 128.0 * 44_100.0) as usize;
    let audio = foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; frames]],
        sample_rate: 44_100,
    };

    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/loop_128_bpm.wav"),
    };
    let input = browser.import_input_for_source(&source, 120.0);
    assert_eq!(input.mode, crate::state::AuditionMode::Warp);
    assert_eq!(input.source_bpm, None);
    assert_eq!(
        input
            .resolve_for_analysis(&analysed(
                std::sync::Arc::new(audio),
                Some(crate::warp::LoopGridFit {
                    bars: 4,
                    source_bpm: 128.0,
                }),
            ))
            .unwrap()
            .source_bpm,
        Some(128.0)
    );
}

#[test]
fn warp_import_uses_background_analysis_for_fast_loops() {
    let analysed = analysed(
        Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.0; 124_518]],
            sample_rate: 44_100,
        }),
        Some(crate::warp::LoopGridFit {
            bars: 2,
            source_bpm: 170.0,
        }),
    );
    let input = crate::state::AuditionImportInput {
        mode: crate::state::AuditionMode::Warp,
        source_bpm: None,
    };

    assert_eq!(
        input.resolve_for_analysis(&analysed).unwrap().source_bpm,
        Some(170.0)
    );
}

#[test]
fn dragged_source_does_not_inherit_the_selected_sources_tempo() {
    let selected = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/selected_128.wav"),
    };
    let dragged = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/dragged_170.wav"),
    };
    let mut browser = BrowserState {
        audition_mode: crate::state::AuditionMode::Warp,
        ..BrowserState::default()
    };
    browser.select_source(selected.clone());
    assert!(browser.install_waveform(
        selected,
        analysed(
            std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
                channels: vec![vec![0.0; 44_100]],
                sample_rate: 44_100,
            }),
            Some(crate::warp::LoopGridFit {
                bars: 4,
                source_bpm: 128.0,
            }),
        )
    ));
    browser.begin_pending_drag(vec![dragged.clone()], "dragged_170.wav".into(), 0.0, 0.0);
    assert!(browser.move_pending_drag(10.0, 0.0));

    assert_eq!(
        browser.import_input_for_source(&dragged, 120.0).source_bpm,
        None
    );
}

#[test]
fn warp_audition_plan_uses_the_cached_source_analysis() {
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/loop_128_bpm.wav"),
    };
    let mut browser = BrowserState {
        audition_mode: crate::state::AuditionMode::Warp,
        ..BrowserState::default()
    };
    let frames = (4.0 * 4.0 * 60.0 / 128.0 * 44_100.0) as usize;
    let audio = foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; frames]],
        sample_rate: 44_100,
    };

    browser.select_source(source.clone());
    assert!(browser.install_waveform(
        source.clone(),
        analysed(
            std::sync::Arc::new(audio),
            Some(crate::warp::LoopGridFit {
                bars: 4,
                source_bpm: 128.0,
            }),
        )
    ));
    assert_eq!(
        browser.audition_playback_plan(&source, 120.0),
        crate::state::BrowserAuditionPlan::Warp { source_bpm: 128.0 }
    );
}

#[test]
fn warp_audition_and_import_keep_one_shots_raw() {
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/hit.wav"),
    };
    let browser = BrowserState {
        audition_mode: crate::state::AuditionMode::Warp,
        ..BrowserState::default()
    };
    let audio = foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0; 2_205]],
        sample_rate: 44_100,
    };

    assert_eq!(
        browser.audition_playback_plan(&source, 120.0),
        crate::state::BrowserAuditionPlan::Raw
    );
    assert_eq!(
        browser
            .import_input_for_source(&source, 120.0)
            .resolve_for_analysis(&analysed(std::sync::Arc::new(audio), None))
            .unwrap(),
        crate::state::AuditionImportInput {
            mode: crate::state::AuditionMode::Raw,
            source_bpm: None,
        }
    );
}

#[test]
fn selected_source_can_reuse_its_decoded_waveform_for_retriggering() {
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/loop.wav"),
    };
    let other = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/other.wav"),
    };
    let audio = std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0, 0.8, -0.4]],
        sample_rate: 44_100,
    });
    let mut browser = BrowserState::default();
    browser.select_source(source.clone());
    assert!(browser.install_waveform(
        source.clone(),
        analysed(std::sync::Arc::clone(&audio), None)
    ));

    assert!(std::sync::Arc::ptr_eq(
        &browser.waveform_for_source(&source).unwrap(),
        &audio
    ));
    assert!(browser.waveform_for_source(&other).is_none());
}

#[test]
fn warp_preparation_keeps_the_loaded_waveform_without_claiming_playback() {
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/samples/loop.wav"),
    };
    let audio = std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
        channels: vec![vec![0.0, 0.8, -0.4]],
        sample_rate: 44_100,
    });
    let mut browser = BrowserState::default();
    browser.select_source(source.clone());
    assert!(browser.install_waveform(source.clone(), analysed(audio, None)));

    let preparation = browser.begin_audition_preparation(&source);
    assert!(browser.audition_loading);
    assert!(!browser.waveform_loading);
    assert!(!browser.audition_playing);

    browser.cancel_audition_preparation();
    assert!(!browser.audition_request_is_current(preparation));
    assert!(!browser.audition_loading);
    assert!(!browser.audition_playing);
    assert_eq!(browser.audition_playback_mode, None);
}

#[test]
fn click_motion_stays_pending_until_six_pixel_threshold() {
    let mut b = BrowserState::default();
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/tmp/kick.wav"),
    };
    b.update(BrowserMsg::BeginPendingDrag {
        source: source.clone(),
        label: "kick.wav".to_string(),
        origin_x: 10.0,
        origin_y: 20.0,
    });
    b.update(BrowserMsg::PendingDragMoved { x: 15.9, y: 20.0 });
    assert!(b.pending_drag.is_some());
    assert!(b.drag_source.is_none());

    b.update(BrowserMsg::PendingDragMoved { x: 16.0, y: 20.0 });
    assert!(b.pending_drag.is_some());
    let action = b.update(BrowserMsg::PendingDragMoved { x: 16.1, y: 20.0 });
    assert_eq!(b.drag_source, Some(source));
    assert!(b.pending_drag.is_none());
    assert!(action.status.unwrap().starts_with("Moving kick.wav"));
}

#[test]
fn arrangement_hover_reports_compatible_and_invalid_targets() {
    let mut b = BrowserState::default();
    let tid = TrackId::new();
    b.drag_source = Some(MediaSourceRef::LocalFile {
        path: PathBuf::from("/tmp/kick.wav"),
    });
    b.update(BrowserMsg::DragHoverTrack {
        track_id: tid,
        beat: 8.0,
        compatible: true,
    });
    assert_eq!(
        b.drag_target,
        Some(crate::state::BrowserDropTarget::ArrangementLane {
            track_id: tid,
            beat: 8.0,
            compatible: true,
        })
    );
    let action = b.update(BrowserMsg::DragHoverTrack {
        track_id: tid,
        beat: 8.5,
        compatible: false,
    });
    assert_eq!(
        action.status.as_deref(),
        Some("Audio can't go on a MIDI lane")
    );
}

#[test]
fn drag_preview_reports_exact_raw_and_warp_musical_lengths() {
    let source = MediaSourceRef::LocalFile {
        path: PathBuf::from("/tmp/loop.wav"),
    };
    let mut browser = BrowserState {
        drag_source: Some(source.clone()),
        waveform_source: Some(source.clone()),
        waveform_audio: Some(std::sync::Arc::new(
            foniq_core::audio_buffer::DecodedAudio {
                channels: vec![vec![0.25; 88_200]],
                sample_rate: 44_100,
            },
        )),
        waveform_loop_fit: Some(crate::warp::LoopGridFit {
            bars: 1,
            source_bpm: 120.0,
        }),
        ..BrowserState::default()
    };
    assert_eq!(browser.drag_preview_beats(120.0), Some(4.0));

    browser.selected_source = Some(source);
    browser.audition_mode = crate::state::AuditionMode::Warp;
    // At 60 BPM the loop is read at 60: two beats, as long as it is in Raw.
    assert_eq!(browser.drag_preview_beats(60.0), Some(2.0));
}

#[test]
fn end_drag_without_target_cancels() {
    let mut b = BrowserState::default();
    b.update(BrowserMsg::BeginPendingDrag {
        source: MediaSourceRef::LocalFile {
            path: PathBuf::from("/tmp/kick.wav"),
        },
        label: "kick.wav".to_string(),
        origin_x: 0.0,
        origin_y: 0.0,
    });
    b.update(BrowserMsg::PendingDragMoved { x: 7.0, y: 0.0 });
    let action = b.update(BrowserMsg::EndDragSample);
    assert_eq!(action.status.as_deref(), Some("Drag cancelled"));
    assert!(b.drag_source.is_none());
    assert!(b.drag_target.is_none());
}

#[test]
fn a_device_category_shows_in_the_results_pane_until_samples_are_chosen_again() {
    use crate::state::BrowserCategory;

    let mut b = BrowserState::default();
    assert_eq!(b.category, None);

    b.update(BrowserMsg::SetBrowserCategory(Some(
        BrowserCategory::Plugins,
    )));
    assert_eq!(b.category, Some(BrowserCategory::Plugins));
    b.update(BrowserMsg::SetBrowserCategory(Some(
        BrowserCategory::Instruments,
    )));
    assert_eq!(b.category, Some(BrowserCategory::Instruments));

    b.update(BrowserMsg::SetBrowserCategory(Some(
        BrowserCategory::Plugins,
    )));
    b.update(BrowserMsg::SelectLocalFolder(None));
    assert_eq!(b.category, None);

    b.update(BrowserMsg::SetBrowserCategory(Some(
        BrowserCategory::Plugins,
    )));
    b.update(BrowserMsg::SelectLocalFolder(Some(PathBuf::from(
        "/samples",
    ))));
    assert_eq!(b.category, None);
}

#[test]
fn remove_root_clears_dependent_selection_and_filter() {
    let mut b = BrowserState::default();
    let root = PathBuf::from("/samples");
    b.roots.push(root.clone());
    b.current_folder = Some(root.clone());
    let action = b.update(BrowserMsg::RemoveSampleLibraryRoot(root));
    assert!(b.roots.is_empty());
    assert_eq!(b.current_folder, None);
    assert!(action.persist_settings);
    assert_eq!(action.status.as_deref(), Some("Removed sample root"));
}

#[test]
fn removing_a_root_never_mutates_source_storage() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path().join("Source Storage");
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("kick.wav");
    std::fs::write(&source, b"source bytes").unwrap();
    let mut browser = BrowserState {
        roots: vec![root.clone()],
        current_folder: Some(root.clone()),
        ..BrowserState::default()
    };

    browser.update(BrowserMsg::RemoveSampleLibraryRoot(root));

    assert_eq!(std::fs::read(source).unwrap(), b"source bytes");
    assert!(browser.roots.is_empty());
}

#[test]
fn scan_completion_and_failure_remain_visible_in_browser_state() {
    let root = PathBuf::from("/samples");
    let mut browser = BrowserState {
        roots: vec![root.clone()],
        ..BrowserState::default()
    };
    let revision = browser.begin_root_scan(&root, false);
    let folder = crate::state::SampleBrowserFolder {
        path: PathBuf::from("/samples/drums"),
        root_path: root.clone(),
        relative_path: PathBuf::from("drums"),
        name: "drums".into(),
        search_text: "drums".into(),
    };

    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root: root.clone(),
        revision,
        result: Ok(crate::message::SampleLibraryScanResult {
            entries: Vec::new(),
            folders: vec![folder.clone()],
            warnings: vec!["Unreadable folder".into()],
        }),
    });
    assert!(!browser.scan_in_progress);
    assert_eq!(browser.folders, vec![folder]);
    assert_eq!(browser.scan_warnings, vec!["Unreadable folder"]);
    assert!(browser.scan_error.is_none());

    let revision = browser.begin_root_scan(&root, false);
    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root,
        revision,
        result: Err("catalog failed".into()),
    });
    assert!(!browser.scan_in_progress);
    assert_eq!(browser.scan_error.as_deref(), Some("catalog failed"));
    assert_eq!(browser.folders.len(), 1, "stale catalog must be retained");
}

#[test]
fn watcher_bursts_only_reconcile_the_latest_root_revision() {
    let root = PathBuf::from("/samples");
    let mut browser = BrowserState {
        roots: vec![root.clone()],
        ..BrowserState::default()
    };

    let first = browser.update(BrowserMsg::LocalRootWatchEvent(
        crate::message::LocalRootWatchEvent::Changed(vec![root.clone()]),
    ));
    let second = browser.update(BrowserMsg::LocalRootWatchEvent(
        crate::message::LocalRootWatchEvent::Changed(vec![root.clone()]),
    ));
    let first_revision = first.debounce_root_scans[0].1;
    let second_revision = second.debounce_root_scans[0].1;
    assert!(second_revision > first_revision);

    let stale = browser.update(BrowserMsg::ReconcileLocalRoot {
        root: root.clone(),
        revision: first_revision,
    });
    assert!(stale.scan_root.is_none());
    let current = browser.update(BrowserMsg::ReconcileLocalRoot {
        root: root.clone(),
        revision: second_revision,
    });
    assert_eq!(current.scan_root, Some((root, second_revision)));
}

#[test]
fn watcher_reconciles_preserve_an_expanded_results_window() {
    let root = PathBuf::from("/samples");
    let mut browser = BrowserState {
        roots: vec![root.clone()],
        ..BrowserState::default()
    };
    browser.update(BrowserMsg::ShowMoreLocalResults);
    let expanded = browser.results_visible_limit;
    assert!(expanded > crate::state::BROWSER_RESULTS_PAGE_SIZE);
    let empty_scan = || crate::message::SampleLibraryScanResult {
        entries: Vec::new(),
        folders: Vec::new(),
        warnings: Vec::new(),
    };

    // Background filesystem activity must not collapse the list
    // the user expanded.
    let revision = browser.begin_root_scan(&root, true);
    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root: root.clone(),
        revision,
        result: Ok(empty_scan()),
    });
    assert_eq!(browser.results_visible_limit, expanded);

    // User-initiated scans still reset the window.
    let revision = browser.begin_root_scan(&root, false);
    browser.update(BrowserMsg::LocalRootCatalogReconciled {
        root,
        revision,
        result: Ok(empty_scan()),
    });
    assert_eq!(
        browser.results_visible_limit,
        crate::state::BROWSER_RESULTS_PAGE_SIZE
    );
}

#[test]
fn scan_diagnostics_roll_up_deterministically_in_configured_root_order() {
    let first = PathBuf::from("/a-samples");
    let second = PathBuf::from("/b-samples");
    let mut browser = BrowserState {
        roots: vec![first.clone(), second.clone()],
        ..BrowserState::default()
    };
    browser.root_catalog_states.insert(
        second.clone(),
        crate::state::LocalRootCatalogState::Stale {
            error: "second offline".into(),
        },
    );
    browser.root_catalog_states.insert(
        first.clone(),
        crate::state::LocalRootCatalogState::Stale {
            error: "first offline".into(),
        },
    );

    // Regardless of map iteration order, the first configured
    // stale root is surfaced.
    browser.refresh_scan_diagnostics();
    assert_eq!(browser.scan_error.as_deref(), Some("first offline"));

    browser.root_catalog_states.insert(
        first,
        crate::state::LocalRootCatalogState::Ready {
            warnings: vec!["unreadable folder".into()],
        },
    );
    browser.refresh_scan_diagnostics();
    assert_eq!(browser.scan_error.as_deref(), Some("second offline"));
    assert_eq!(browser.scan_warnings, vec!["unreadable folder"]);
}
