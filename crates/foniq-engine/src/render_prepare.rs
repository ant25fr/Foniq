//! Prepare channel strips and resident content for offline rendering.

use super::*;
use crate::mixer::{EngineClip, EngineNoteClip};
use foniq_core::effect::EffectInfo;
use foniq_core::routing::SourceTap;

pub(super) fn channel(
    req: &BounceRequest,
    info: &TrackInfo,
    tap: SourceTap,
    mut plugins: Option<&mut OfflinePlugins>,
    warnings: &mut Vec<String>,
) -> EngineTrack {
    let mut channel = EngineTrack::new(info.id);
    channel.gain = crate::mixer::safe_gain(info.gain);
    channel.pan = info.pan;
    channel.swing_offset = info.swing_offset;
    channel.sends.extend_from_slice(&info.sends);
    channel
        .pre_fader_sends
        .extend_from_slice(&info.pre_fader_sends);
    let selected = dependencies::selected_track(req.mode);
    // A track or clip rendered alone goes back on the timeline, where the
    // Track Delay applies to it again: it is left out of the render.
    channel
        .track_delay
        .set_milliseconds(if selected == Some(info.id) {
            0.0
        } else {
            info.track_delay_ms
        });
    channel.set_manual_mute(
        if selected == Some(info.id) {
            false
        } else {
            info.mute
        },
        true,
    );
    channel.solo = matches!(req.mode, BounceMode::Master) && info.solo;
    // Rendering a track itself ignores that it was frozen.
    channel.frozen = info.frozen_clip.filter(|_| selected != Some(info.id));
    channel.playback_source.automation = info
        .automation
        .iter()
        .filter(|lane| {
            !(selected == Some(info.id)
                && lane.target == foniq_core::automation::AutomationTarget::TrackMute)
        })
        .cloned()
        .collect();
    for (slot, modulator) in info.modulators.iter().enumerate() {
        channel
            .modulation
            .set_modulator(slot, Some(modulator.settings));
        for (index, link) in modulator.links.iter().enumerate() {
            channel.modulation.set_link(slot, index, Some(*link));
        }
    }
    if info.plugin_instrument.is_some() {
        channel.instrument = plugins
            .as_deref_mut()
            .and_then(|plugins| plugins.instruments.remove(&info.id));
        if channel.instrument.is_none() {
            warnings.push(format!(
                "Track '{}' plugin instrument is unavailable in this render",
                info.name
            ));
        }
    } else if let Some(kind) = info.instrument {
        let mut instrument = foniq_instruments::create_instrument(kind, req.sample_rate as f32);
        if let Some(state) = &info.native_instrument {
            match state {
                InstrumentStateInfo::SubtractiveSynth { params }
                | InstrumentStateInfo::WavetableSynth { params }
                | InstrumentStateInfo::FmSynth { params }
                | InstrumentStateInfo::PluckedString { params }
                | InstrumentStateInfo::AnalogDrums { params }
                | InstrumentStateInfo::Mallets { params }
                | InstrumentStateInfo::GranularSynth { params } => {
                    let mut params = params.clone();
                    if instrument.instrument_kind() == foniq_core::midi::InstrumentKind::AnalogDrums
                    {
                        foniq_instruments::analog_drums::upgrade_params(&mut params);
                    }
                    for (index, value) in params.iter().enumerate() {
                        instrument.set_param(index, *value);
                    }
                }
                InstrumentStateInfo::HybridSynth { params, .. } => {
                    for (index, value) in params.iter().enumerate() {
                        instrument.set_param(index, *value);
                    }
                    let media = req.sampler_audio.get(&info.id);
                    if let Some((audio, name)) = media.and_then(|media| media.main.as_ref()) {
                        // The live engine holds the table; a file needs one made.
                        let table = if foniq_instruments::hybrid::is_table_audio(audio) {
                            Some(Arc::clone(audio))
                        } else {
                            foniq_instruments::hybrid::table_audio(audio).map(Arc::new)
                        };
                        if let Some(table) = table {
                            drop(instrument.load_sample(table, name.clone()));
                        }
                    }
                }
                // The patch makes a different instrument from the default.
                InstrumentStateInfo::Grid { params, patch } => {
                    instrument =
                        foniq_instruments::create_grid(patch, req.sample_rate as f32, params);
                }
                InstrumentStateInfo::Sampler {
                    params,
                    zones,
                    cuts,
                    ..
                } => {
                    for (index, value) in params.iter().enumerate() {
                        instrument.set_param(index, *value);
                    }
                    if let Some(media) = req.sampler_audio.get(&info.id) {
                        if let Some((audio, name)) = &media.main {
                            drop(instrument.load_sample(Arc::clone(audio), name.clone()));
                            instrument.set_sample_slices(
                                &foniq_instruments::sampler_slices::SliceMap::analyse(audio),
                            );
                            let placed = cuts
                                .as_deref()
                                .map(foniq_instruments::sampler_slices::ManualCuts::new);
                            instrument.set_sample_cuts(placed.as_ref());
                        }
                        for (zone, loaded) in zones.iter().zip(&media.zones) {
                            if let Some((audio, name)) = loaded {
                                drop(instrument.add_sample_zone(
                                    Arc::clone(audio),
                                    name.clone(),
                                    foniq_instruments::sampler_zones::SampleZoneSpec {
                                        root: zone.root,
                                        key_low: zone.key_low,
                                        key_high: zone.key_high,
                                        velocity_low: zone.velocity_low,
                                        velocity_high: zone.velocity_high,
                                    },
                                ));
                            }
                        }
                    }
                }
                InstrumentStateInfo::DrumRack { pads } => {
                    for (index, pad) in pads.iter().enumerate() {
                        drop(instrument.set_drum_pad_state(index, pad.clone().into()));
                        if let Some((audio, name)) = req.drum_pad_audio.get(&(info.id, index)) {
                            drop(instrument.load_drum_pad_sample(
                                index,
                                Arc::clone(audio),
                                name.clone(),
                            ));
                        }
                    }
                }
            }
        }
        channel.instrument = Some(instrument);
    } else if info.kind.is_midi() {
        warnings.push(format!(
            "Track '{}' has no native instrument; any plugin instrument will not render",
            info.name
        ));
    }
    channel.midi_effects = info.midi_effects;
    if let Some(instrument) = channel.instrument.as_mut() {
        instrument.set_midi_effects(info.midi_effects);
    }
    if tap != SourceTap::BeforeEffects {
        channel.effects = effects(
            &info.effects,
            req.sample_rate,
            plugins,
            warnings,
            &info.name,
        );
    }
    for clip in req
        .audio_clips
        .iter()
        .filter(|clip| clip.take_lane.is_none())
        .filter(|clip| clip.track_id == info.id)
    {
        if selected == Some(info.id) && !clip_included(clip.id, req.mode, false) {
            continue;
        }
        if let Some(audio) = req.clip_audio.get(&clip.id) {
            channel.playback_source.push_audio_clip(EngineClip {
                tempo_rate: 1.0,
                follows_tempo: false,
                audition: false,
                muted: clip.muted,
                id: clip.id,
                audio: Arc::clone(audio),
                position: clip.position,
                source_offset: clip.source_offset,
                start_marker: clip.resolved_start_marker(audio.num_frames() as u64),
                duration: clip.duration,
                loop_enabled: clip.loop_enabled,
                loop_start: clip.loop_start,
                loop_end: clip.loop_end,
                linear_gain: clip.gain_db.linear(),
                fades: clip.fades.clamped_to(clip.duration),
                gain_envelope: clip.gain_envelope.clone(),
                playback_direction: clip.playback_direction,
                warp_markers: clip.warp_markers.clone(),
            });
        } else {
            warnings.push(format!("Clip '{}' audio missing, skipped", clip.name));
        }
    }
    for clip in req
        .note_clips
        .iter()
        .filter(|clip| clip.track_id == info.id)
    {
        if selected == Some(info.id) && !clip_included(clip.id, req.mode, true) {
            continue;
        }
        let mut note_clip = EngineNoteClip::new(
            clip.id,
            clip.position_beats,
            clip.duration_beats,
            clip.notes.clone(),
            clip.resolved_start_marker_beats(),
            clip.loop_enabled,
            clip.loop_start_beats,
            clip.loop_end_beats,
            clip.groove_grid,
        );
        note_clip.muted = clip.muted;
        note_clip.controllers = clip.controllers.clone();
        channel.playback_source.push_note_clip(note_clip);
    }
    channel
}

fn effects(
    info: &[EffectInfo],
    sample_rate: u32,
    mut plugins: Option<&mut OfflinePlugins>,
    warnings: &mut Vec<String>,
    channel: &str,
) -> Vec<EffectSlot> {
    info.iter()
        .filter_map(|info| {
            let effect = if let Some(device) = &info.plugin {
                match plugins
                    .as_deref_mut()
                    .and_then(|plugins| plugins.effects.remove(&info.id))
                {
                    Some(effect) => effect,
                    None => {
                        warnings.push(format!(
                            "Channel '{channel}' plugin effect '{}' is unavailable in this render",
                            device.name
                        ));
                        return None;
                    }
                }
            } else {
                foniq_dsp::factory::create_effect_from_info(info, sample_rate as f32)
            };
            Some(EffectSlot {
                levels: Default::default(),
                id: info.id,
                effect,
                bypass: info.bypass,
            })
        })
        .collect()
}

fn clip_included(id: ClipId, mode: BounceMode, note: bool) -> bool {
    match mode {
        BounceMode::Master | BounceMode::Track(_) => true,
        BounceMode::Clip {
            clip_id,
            is_note_clip,
            ..
        } => id == clip_id && note == is_note_clip,
    }
}

pub(super) fn return_plugins(
    req: &BounceRequest,
    plugins: &mut OfflinePlugins,
    tracks: &mut [Box<EngineTrack>],
    buses: &mut [Box<EngineTrack>],
    master: &mut EngineTrack,
) {
    let ids: HashSet<_> = dependencies::all_channels(req)
        .flat_map(|channel| &channel.effects)
        .filter(|effect| effect.plugin.is_some())
        .map(|effect| effect.id)
        .collect();
    for channel in tracks
        .iter_mut()
        .chain(buses.iter_mut())
        .map(|channel| &mut **channel)
        .chain(std::iter::once(master))
    {
        if dependencies::all_channels(req)
            .find(|info| info.id == channel.id)
            .is_some_and(|info| info.plugin_instrument.is_some())
        {
            if let Some(mut instrument) = channel.instrument.take() {
                instrument.finish_offline_processing();
                plugins.instruments.insert(channel.id, instrument);
            }
        }
        let mut index = 0;
        while index < channel.effects.len() {
            if ids.contains(&channel.effects[index].id) {
                let mut slot = channel.effects.remove(index);
                slot.effect.finish_offline_processing();
                plugins.effects.insert(slot.id, slot.effect);
            } else {
                index += 1;
            }
        }
    }
}

#[cfg(test)]
#[path = "render_note_insertion_tests.rs"]
mod note_insertion_tests;
