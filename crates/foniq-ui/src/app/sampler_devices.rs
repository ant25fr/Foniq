//! Native Sampler cards on the visible device chain.

use foniq_core::id::TrackId;
use iced::widget::{mouse_area, Space};
use iced::{Color, Element};

use crate::domains::browser::BrowserMsg;
use crate::domains::device_params::DeviceParams;
use crate::message::Message;
use crate::state::UiTrack;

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
        let panel = self
            .instrument_panels
            .get(&track_id)
            .cloned()
            .unwrap_or_default();
        let body = iced::widget::responsive(move |size| {
            crate::widgets::sampler_device::SamplerView {
                track_id,
                device,
                load: Message::LoadSamplerSample(track_id),
                multisample: Some((
                    Message::LoadSamplerMultisample(track_id),
                    Message::ClearSamplerZones(track_id),
                    track.sample_zones.len(),
                )),
                audio: track.sample_audio.as_ref(),
                sample_name: track.sample_name.clone(),
                accent,
                panel: panel.clone(),
                entry: self.param_entry.as_ref(),
            }
            .view(size)
        });
        let card =
            self.native_instrument_frame("Sampler", track, accent, width, device, body.into());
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
