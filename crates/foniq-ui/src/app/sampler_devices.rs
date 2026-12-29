//! Native Sampler cards on the visible device chain.

use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::id::TrackId;
use foniq_instruments::sampler_detect::SampleAnalysis;
use foniq_instruments::sampler_slices::{ManualCuts, SliceMap};
use foniq_instruments::sampler_zones::SampleZoneSpec;
use iced::widget::{mouse_area, Space};
use iced::{Color, Element, Task};

use crate::domains::browser::BrowserMsg;
use crate::domains::device_params::DeviceParams;
use crate::message::Message;
use crate::state::UiTrack;
use crate::widgets::device_chrome::Action;
use crate::widgets::sampler_device::SamplerView;

use super::*;

impl App {
    /// The sampler card at `width`.
    pub(super) fn sampler_card<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        accent: Color,
        width: f32,
    ) -> Element<'a, Message> {
        let Some(device) = DeviceParams::instrument(track) else {
            return Space::new(0, 0).into();
        };
        let body = iced::widget::responsive(move |size| {
            self.sampler_view(track_id, track, device, accent)
                .view(size)
        });
        let open = self.sampler_scope == Some(track_id);
        let scope = Action {
            lit: open.then_some(accent),
            ..Action::new(
                crate::icons::MAXIMIZE,
                "Show the waveform over the arrangement",
                Message::ToggleSamplerScope(track_id),
            )
        };
        let card = self.native_instrument_frame_with(
            "Sampler",
            track,
            accent,
            width,
            device,
            body.into(),
            Some(scope),
        );
        use crate::widgets::drop_highlight::{drop_highlight, CARD_ZONE_INSET, CARD_ZONE_RADIUS};
        let card = drop_highlight(
            card,
            (self.state.browser.drag_target
                == Some(crate::state::BrowserDropTarget::Sampler { track_id }))
            .then(|| self.state.browser.drop_zone())
            .flatten(),
            CARD_ZONE_RADIUS,
            CARD_ZONE_INSET,
        );
        // A sample dragged in from the browser loads onto the card.
        mouse_area(card)
            .on_enter(Message::Browser(BrowserMsg::DragHoverSampler { track_id }))
            .on_exit(Message::Browser(BrowserMsg::LeaveDragTarget(
                crate::state::BrowserDropTarget::Sampler { track_id },
            )))
            .on_release(Message::DropSampleOnSampler { track_id })
            .into()
    }
}

impl App {
    /// The Sampler of `track`, as its card and its scope draw it.
    pub(super) fn sampler_view<'a>(
        &'a self,
        track_id: TrackId,
        track: &'a UiTrack,
        device: DeviceParams<'a>,
        accent: Color,
    ) -> SamplerView<'a> {
        let slices = self.state.sampler_slices.get(&track_id);
        SamplerView {
            track_id,
            device,
            load: Message::LoadSamplerSample(track_id),
            multisample: Some((
                Message::LoadSamplerMultisample(track_id),
                Message::ClearSamplerZones(track_id),
                track.sample_zones.len(),
            )),
            audio: track.sample_audio.as_ref(),
            slices: slices.and_then(|slices| slices.map.as_ref()),
            analysis: slices.map(|slices| &slices.analysis),
            zones: &track.sample_zones,
            placed_cuts: track.sample_cuts.as_deref(),
            playheads: if self.device_meters.channel == Some(track_id) {
                self.device_meters.playheads
            } else {
                Default::default()
            },
            bpm: self.state.transport.bpm,
            sample_name: track.sample_name.clone(),
            accent,
            panel: self
                .instrument_panels
                .get(&track_id)
                .cloned()
                .unwrap_or_default(),
            entry: self.param_entry.as_ref(),
        }
    }

    /// Has each Sampler track's sample analysed, off the UI thread, and hands
    /// the engine what was found. `Some` when an analysis was started.
    pub(in crate::app) fn sync_sampler_slices(&mut self) -> Option<Task<Message>> {
        let mut analyses = Vec::new();
        let mut ready = Vec::new();
        for track in &self.state.project_tracks.tracks {
            if track.instrument_kind != Some(foniq_core::midi::InstrumentKind::Sampler) {
                continue;
            }
            let Some(audio) = &track.sample_audio else {
                continue;
            };
            let known = self.state.sampler_slices.get(&track.id);
            match known.filter(|known| known.audio.as_ptr() == Arc::as_ptr(audio)) {
                Some(known) => {
                    if let (Some(map), false) = (known.map, known.sent) {
                        ready.push((track.id, map));
                    }
                }
                None => analyses.push((track.id, Arc::clone(audio))),
            }
        }
        for (track_id, map) in ready {
            if let Some(known) = self.state.sampler_slices.get_mut(&track_id) {
                known.sent = true;
            }
            self.send_command(EngineCommand::SetSamplerSlices {
                track_id,
                slices: map,
            });
            // Loading the sample dropped them; a sample just picked has none.
            let placed = self
                .state
                .find_track_mut(track_id)
                .and_then(|track| track.sample_cuts.as_deref().map(ManualCuts::new));
            self.send_command(EngineCommand::SetSamplerCuts {
                track_id,
                cuts: placed,
            });
        }
        if analyses.is_empty() {
            return None;
        }
        let tasks = analyses.into_iter().map(|(track_id, audio)| {
            self.state.sampler_slices.insert(
                track_id,
                crate::state::SamplerSlices {
                    audio: Arc::downgrade(&audio),
                    map: None,
                    analysis: Default::default(),
                    sent: false,
                },
            );
            Task::perform(analyse(audio), move |(audio, found)| {
                Message::SamplerSlicesReady(track_id, audio, Box::new(found))
            })
        });
        Some(Task::batch(tasks.collect::<Vec<_>>()))
    }

    /// Cuts the sample where the player placed the cuts.
    pub(in crate::app) fn set_sampler_cuts(&mut self, track_id: TrackId, cuts: Option<Vec<f32>>) {
        let placed = cuts.as_deref().map(ManualCuts::new);
        let Some(track) = self.state.find_track_mut(track_id) else {
            return;
        };
        track.sample_cuts = placed.map(|cuts| cuts.points().to_vec());
        self.send_command(EngineCommand::SetSamplerCuts {
            track_id,
            cuts: placed,
        });
    }

    /// Puts a multisample zone on new keys and velocities.
    pub(in crate::app) fn set_sampler_zone(
        &mut self,
        track_id: TrackId,
        index: usize,
        spec: SampleZoneSpec,
    ) {
        let spec = spec.clamped();
        let Some(zone) = self
            .state
            .find_track_mut(track_id)
            .and_then(|track| track.sample_zones.get_mut(index))
        else {
            return;
        };
        zone.spec = spec;
        self.send_command(EngineCommand::SetSamplerZoneSpec {
            track_id,
            index,
            spec,
        });
    }

    /// Keeps a finished analysis if its sample is still the track's.
    pub(in crate::app) fn apply_sampler_slices(
        &mut self,
        track_id: TrackId,
        audio: &Arc<DecodedAudio>,
        (map, analysis): (SliceMap, SampleAnalysis),
    ) {
        if let Some(known) = self.state.sampler_slices.get_mut(&track_id) {
            if known.audio.as_ptr() == Arc::as_ptr(audio) {
                known.map = Some(map);
                known.analysis = analysis;
                known.sent = false;
            }
        }
    }
}

async fn analyse(audio: Arc<DecodedAudio>) -> (Arc<DecodedAudio>, (SliceMap, SampleAnalysis)) {
    let analysed = Arc::clone(&audio);
    // A failed analysis leaves the sample in one slice.
    let found = tokio::task::spawn_blocking(move || {
        (SliceMap::analyse(&analysed), SampleAnalysis::of(&analysed))
    })
    .await
    .unwrap_or_default();
    (audio, found)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::domains::devices::DevicesMsg;
    use crate::domains::instrument_card::InstrumentCardMsg;
    use crate::domains::sampler::{Mode, SamplerPage};
    use crate::state::{DetailPanelTab, ProjectTrack};
    use foniq_core::id::TrackId;
    use foniq_core::midi::{InstrumentKind, TrackKind};

    fn sampler_app() -> (App, TrackId) {
        let mut app = super::super::test_support::app();
        let mut track = ProjectTrack::new(TrackId::new(), "Keys".into(), 2);
        track.kind = TrackKind::Midi;
        let id = track.id;
        Arc::make_mut(&mut app.state.project_tracks)
            .tracks
            .push(track);
        let _ = app.update(Message::Devices(DevicesMsg::SetTrackInstrument(
            id,
            InstrumentKind::Sampler,
        )));
        app.state.arrangement.selected_track = Some(id);
        app.state.view.detail_panel_tab = DetailPanelTab::Devices;
        app.state.project.history = Default::default();
        (app, id)
    }

    #[test]
    fn a_loaded_sample_is_analysed_once_and_sent_again_after_a_reload() {
        let (mut app, id) = sampler_app();
        let audio = Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.0; 4_096]],
            sample_rate: 48_000,
        });
        assert!(app.sync_sampler_slices().is_none(), "no sample yet");
        app.state.find_track_mut(id).unwrap().sample_audio = Some(Arc::clone(&audio));
        assert!(app.sync_sampler_slices().is_some(), "the analysis starts");
        assert!(app.sync_sampler_slices().is_none(), "and only once");

        let map = foniq_instruments::sampler_slices::SliceMap::analyse(&audio);
        let _ = app.update(Message::SamplerSlicesReady(
            id,
            Arc::clone(&audio),
            Box::new((map, Default::default())),
        ));
        assert!(app.state.sampler_slices[&id].sent);

        app.send_command(EngineCommand::LoadSamplerSample {
            track_id: id,
            sample: Arc::clone(&audio),
            sample_name: "a".into(),
        });
        assert!(!app.state.sampler_slices[&id].sent);
        assert!(app.sync_sampler_slices().is_none(), "no second analysis");
        assert!(app.state.sampler_slices[&id].sent);
    }

    #[test]
    fn a_zone_moved_is_kept_and_undone_in_one_step() {
        let (mut app, id) = sampler_app();
        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 2)))));
        app.state.project.history = Default::default();
        let before = app.state.find_track(id).unwrap().sample_zones[0].spec;
        let gesture = crate::state::UndoGestureId::new();
        for key_high in [70, 80] {
            let spec = foniq_instruments::sampler_zones::SampleZoneSpec { key_high, ..before };
            let message = Message::SetSamplerZone {
                track_id: id,
                index: 0,
                spec,
            };
            let _ = app.update(message.in_undo_gesture(gesture));
        }
        let spec = |app: &App| app.state.find_track(id).unwrap().sample_zones[0].spec;
        assert_eq!(spec(&app).key_high, 80);

        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(spec(&app), before);
    }

    #[test]
    fn cuts_placed_by_hand_are_saved_with_the_project_and_undone() {
        let (mut app, id) = sampler_app();
        app.state.project.history = Default::default();
        let placed = |app: &App| app.state.find_track(id).unwrap().sample_cuts.clone();
        let _ = app.update(Message::SetSamplerCuts {
            track_id: id,
            cuts: Some(vec![0.6, 0.2, f32::NAN]),
        });
        assert_eq!(placed(&app), Some(vec![0.2, 0.6]));

        let saved = app.project_for_save();
        let json = serde_json::to_string(&saved).unwrap();
        assert!(json.contains("\"cuts\""), "{json}");

        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(placed(&app), None);
    }

    #[test]
    fn undoing_a_cut_or_a_zone_move_leaves_the_tracks_running() {
        use foniq_engine::commands::EngineCommand;
        let (mut app, id) = sampler_app();
        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 2)))));
        app.state.project.history = Default::default();
        let spec = app.state.find_track(id).unwrap().sample_zones[0].spec;
        let _ = app.update(Message::SetSamplerCuts {
            track_id: id,
            cuts: Some(vec![0.5]),
        });
        let _ = app.update(Message::SetSamplerZone {
            track_id: id,
            index: 0,
            spec: foniq_instruments::sampler_zones::SampleZoneSpec {
                key_high: 80,
                ..spec
            },
        });

        let (producer, mut commands) = rtrb::RingBuffer::new(4096);
        app.cmd_tx = crate::domains::EngineCommandQueue::new(
            producer,
            foniq_engine::transport_ring::transport_ring().0,
        );
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));

        let sent: Vec<_> = std::iter::from_fn(|| commands.pop().ok()).collect();
        assert!(!sent
            .iter()
            .any(|command| matches!(command, EngineCommand::RemoveTrack(_))));
        assert!(sent.iter().any(|command| matches!(
            command,
            EngineCommand::SetSamplerZoneSpec { index: 0, spec: back, .. } if *back == spec
        )));
        assert!(sent
            .iter()
            .any(|command| matches!(command, EngineCommand::SetSamplerCuts { cuts: None, .. })));
    }

    #[test]
    fn a_zone_whose_file_is_missing_is_saved_until_the_zones_are_replaced() {
        let (mut app, id) = sampler_app();
        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 2)))));
        app.state.find_track_mut(id).unwrap().missing_zones =
            vec![foniq_core::track::SamplerZoneInfo {
                source: foniq_core::track::MediaSourceRef::LocalFile {
                    path: "lost.wav".into(),
                },
                root: 36,
                key_low: 30,
                key_high: 40,
                velocity_low: 1,
                velocity_high: 127,
            }];
        app.state.project.history = Default::default();
        let saved = |app: &App| {
            let project = app.project_for_save();
            match &project.tracks[0].native_instrument {
                Some(foniq_core::track::InstrumentStateInfo::Sampler { zones, .. }) => zones.len(),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(saved(&app), 3);

        let _ = app.update(Message::ClearSamplerZones(id));
        assert_eq!(saved(&app), 0);
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(saved(&app), 3);

        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 1)))));
        assert_eq!(saved(&app), 1);
        let _ = app.update(Message::Devices(DevicesMsg::SetTrackInstrument(
            id,
            InstrumentKind::Sampler,
        )));
        assert_eq!(saved(&app), 0);
    }

    #[test]
    fn loading_or_clearing_zones_is_an_edit_that_can_be_undone() {
        let (mut app, id) = sampler_app();
        app.state.project.dirty = false;
        let _ = app.update(Message::ClearSamplerZones(id));
        assert!(!app.state.project.dirty, "nothing to clear");

        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 2)))));
        assert!(app.state.project.dirty);
        let zones = |app: &App| app.state.find_track(id).unwrap().sample_zones.len();
        let _ = app.update(Message::ClearSamplerZones(id));
        assert_eq!(zones(&app), 0);
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(zones(&app), 2);
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(zones(&app), 0);
    }

    #[test]
    fn the_waveform_goes_over_the_arrangement_one_scope_at_a_time() {
        let (mut app, id) = sampler_app();
        app.state.view.detail_panel_tab = crate::state::DetailPanelTab::Devices;
        app.state.active_timeline_editor_mut().selected_track = Some(id);
        assert!(app.view_scope().is_none());
        let _ = app.update(Message::ToggleSamplerScope(id));
        assert!(app.view_scope().is_some());
        let _ = app.update(Message::ToggleScope(foniq_core::id::EffectId::new()));
        assert_eq!(app.sampler_scope, None);
        let _ = app.update(Message::ToggleSamplerScope(id));
        assert_eq!(app.scope, None);
        app.state.active_timeline_editor_mut().selected_track = None;
        assert!(app.view_scope().is_none(), "no card, no way back");
        let _ = app.update(Message::ToggleSamplerScope(id));
        assert_eq!(app.sampler_scope, None);
    }

    fn loaded(track_id: TrackId, count: u8) -> crate::message::LoadedMultisample {
        let zones = (0..count)
            .map(|i| crate::message::LoadedSamplerZone {
                track_id,
                source: foniq_core::track::MediaSourceRef::LocalFile {
                    path: format!("piano_{i}.wav").into(),
                },
                audio: Arc::new(foniq_core::audio_buffer::DecodedAudio {
                    channels: vec![vec![0.0; 64]],
                    sample_rate: 48_000,
                }),
                name: format!("piano_{i}.wav"),
                spec: foniq_instruments::sampler_zones::SampleZoneSpec {
                    root: 48 + i * 12,
                    key_low: i * 20,
                    key_high: i * 20 + 19,
                    velocity_low: 1,
                    velocity_high: 127,
                },
            })
            .collect();
        crate::message::LoadedMultisample {
            zones,
            left_out: vec!["kick.wav".into()],
        }
    }

    #[test]
    fn a_loaded_multisample_fills_the_track_replaces_the_old_and_is_saved() {
        let (mut app, id) = sampler_app();
        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 3)))));
        assert_eq!(app.state.find_track(id).unwrap().sample_zones.len(), 3);
        assert!(app.state.status_text.contains("3 zones"));
        assert!(app.state.status_text.contains("kick.wav"));
        // The saved state carries the zones, with their places.
        let track = app.state.find_track(id).unwrap().clone();
        let info = app.track_info_from_ui(&track);
        let Some(foniq_core::track::InstrumentStateInfo::Sampler { zones, .. }) =
            info.native_instrument
        else {
            panic!("a sampler saves as a sampler");
        };
        assert_eq!(zones.len(), 3);
        assert_eq!(
            (zones[1].root, zones[1].key_low, zones[1].key_high),
            (60, 20, 39)
        );
        // A second folder replaces the first rather than adding to it.
        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 2)))));
        assert_eq!(app.state.find_track(id).unwrap().sample_zones.len(), 2);
        let _ = app.update(Message::ClearSamplerZones(id));
        assert!(app.state.find_track(id).unwrap().sample_zones.is_empty());
    }

    #[test]
    fn a_failed_multisample_load_changes_nothing_and_says_so() {
        let (mut app, id) = sampler_app();
        let _ = app.update(Message::SamplerZonesLoaded(id, Ok(Box::new(loaded(id, 2)))));
        let _ = app.update(Message::SamplerZonesLoaded(id, Err("no note".into())));
        assert_eq!(app.state.find_track(id).unwrap().sample_zones.len(), 2);
        assert!(app.state.status_text.contains("no note"));
        // A track that is gone is left alone.
        let _ = app.update(Message::SamplerZonesLoaded(
            TrackId::new(),
            Ok(Box::new(loaded(id, 1))),
        ));
    }

    #[test]
    fn a_sampler_card_remembers_its_tab_until_removed() {
        let (mut app, track) = sampler_app();
        let _ = app.update(Message::InstrumentCard(InstrumentCardMsg::ShowPage(
            track,
            SamplerPage::Filter.index(),
        )));
        app.poll_device_meters();
        assert_eq!(
            app.instrument_panels[&track].page,
            SamplerPage::Filter.index()
        );
        let _ = app.update(Message::Devices(DevicesMsg::RemoveTrackInstrument(track)));
        app.poll_device_meters();
        assert!(!app.instrument_panels.contains_key(&track));
    }

    #[test]
    fn choosing_a_mode_is_one_undo_step() {
        let (mut app, track) = sampler_app();
        let _ = app.update(Message::Devices(DevicesMsg::SetInstrumentParams(
            track,
            Mode::Loop.updates(),
        )));
        let params = || {
            app.state
                .find_track(track)
                .unwrap()
                .instrument_params
                .clone()
        };
        assert_eq!(Mode::of(&params()), Mode::Loop);
        let _ = app.update(Message::Project(crate::domains::project::ProjectMsg::Undo));
        assert_eq!(
            Mode::of(&app.state.find_track(track).unwrap().instrument_params),
            Mode::Gate
        );
    }
}
