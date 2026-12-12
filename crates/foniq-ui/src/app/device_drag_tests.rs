use foniq_core::effect::EffectType;
use foniq_core::id::{EffectId, TrackId};
use iced::keyboard::{key::Named, Event, Key, Location, Modifiers};

use super::*;
use crate::domains::devices::DevicesMsg;
use crate::domains::project::ProjectMsg;
use crate::domains::rack::{RackEdit, RackMsg};
use crate::state::ProjectTrack;
use foniq_core::effect::FoldedDevice;

const KINDS: [EffectType; 3] = [EffectType::Filter, EffectType::Delay, EffectType::Reverb];

/// An app with one track holding a Filter, a Delay and a Reverb.
fn app() -> (App, TrackId, [EffectId; 3]) {
    let mut app = super::super::test_support::app();
    let track = ProjectTrack::new(TrackId::new(), "Keys".into(), 0);
    let track_id = track.id;
    Arc::make_mut(&mut app.state.project_tracks)
        .tracks
        .push(track);
    for kind in KINDS {
        let _ = app.update(Message::add_effect(track_id, kind));
    }
    let ids = [0, 1, 2].map(|index| effects(&app, track_id)[index]);
    app.state.project.dirty = false;
    (app, track_id, ids)
}

fn effects(app: &App, track: TrackId) -> Vec<EffectId> {
    let channel = app.state.find_track(track).unwrap();
    channel.effects.iter().map(|effect| effect.id).collect()
}

fn drag(app: &mut App, track_id: TrackId, effect_id: EffectId, gap: usize) {
    let _ = app.update(Message::DeviceGrabbed {
        track_id,
        effect_id,
    });
    let _ = app.update(Message::DeviceDragOver(Some(gap)));
    let _ = app.update(Message::EndDeviceDrag);
}

fn escape() -> Message {
    Message::KeyboardInput {
        event: Event::KeyPressed {
            key: Key::Named(Named::Escape),
            modified_key: Key::Named(Named::Escape),
            physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Escape),
            location: Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
        },
        occurred_at: std::time::Instant::now(),
    }
}

#[test]
fn a_dragged_effect_takes_the_gap_it_is_dropped_in() {
    let (mut app, track, [filter, delay, reverb]) = app();

    drag(&mut app, track, reverb, 0);
    assert_eq!(effects(&app, track), [reverb, filter, delay]);
    assert!(app.state.project.dirty);

    drag(&mut app, track, reverb, 3);
    assert_eq!(effects(&app, track), [filter, delay, reverb]);

    drag(&mut app, track, filter, 2);
    assert_eq!(effects(&app, track), [delay, filter, reverb]);

    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(effects(&app, track), [filter, delay, reverb]);
}

#[test]
fn a_drop_in_place_off_the_chain_or_after_escape_changes_nothing() {
    let (mut app, track_id, [filter, delay, reverb]) = app();

    // Both sides of the Delay are where it already is.
    drag(&mut app, track_id, delay, 1);
    drag(&mut app, track_id, delay, 2);
    let _ = app.update(Message::DeviceGrabbed {
        track_id,
        effect_id: delay,
    });
    let _ = app.update(Message::DeviceDragOver(Some(0)));
    let _ = app.update(Message::DeviceDragOver(None));
    let _ = app.update(Message::EndDeviceDrag);
    let _ = app.update(Message::DeviceGrabbed {
        track_id,
        effect_id: delay,
    });
    let _ = app.update(Message::DeviceDragOver(Some(0)));
    let _ = app.update(escape());
    let _ = app.update(Message::EndDeviceDrag);

    assert_eq!(effects(&app, track_id), [filter, delay, reverb]);
    assert!(!app.state.project.dirty);
}

#[test]
fn a_rack_device_dragged_onto_another_takes_its_place() {
    let (mut app, track_id, _) = app();
    let _ = app.update(Message::add_effect(track_id, EffectType::Rack));
    let effect_id = effects(&app, track_id)[3];
    for effect_type in KINDS {
        let _ = app.update(Message::Rack(RackMsg {
            track_id,
            effect_id,
            edit: RackEdit::AddDevice {
                chain: 0,
                effect_type,
            },
        }));
    }
    let held = |app: &App| {
        let effect = &app.state.find_track(track_id).unwrap().effects[3];
        effect.rack.as_ref().unwrap().chains[0]
            .devices
            .iter()
            .map(|device| device.effect_type)
            .collect::<Vec<_>>()
    };

    let _ = app.update(Message::RackDeviceGrabbed {
        track_id,
        effect_id,
        chain: 0,
        device: 2,
    });
    let _ = app.update(Message::RackDeviceEntered {
        effect_id,
        chain: 0,
        device: 0,
    });
    let _ = app.update(Message::EndDeviceDrag);

    assert_eq!(held(&app), [KINDS[2], KINDS[0], KINDS[1]]);
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert_eq!(held(&app), KINDS);
}

#[test]
fn moving_an_effect_past_the_end_puts_it_last() {
    let (mut app, track_id, [filter, delay, reverb]) = app();

    let _ = app.update(Message::Devices(DevicesMsg::MoveEffect {
        track_id,
        effect_id: filter,
        to: 99,
    }));

    assert_eq!(effects(&app, track_id), [delay, reverb, filter]);
}

#[test]
fn two_presses_on_a_title_fold_a_card_and_two_more_open_it() {
    let (mut app, track_id, [filter, delay, _]) = app();
    let folded = |app: &App, effect_id| {
        app.is_device_folded(FoldedDevice {
            track_id,
            effect_id: Some(effect_id),
            midi: false,
            modulators: false,
        })
    };
    let press = |app: &mut App, effect_id| {
        let _ = app.update(Message::DeviceGrabbed {
            track_id,
            effect_id,
        });
        let _ = app.update(Message::EndDeviceDrag);
    };

    press(&mut app, filter);
    assert!(!folded(&app, filter));
    // Another title in between starts the count again.
    press(&mut app, delay);
    press(&mut app, filter);
    assert!(!folded(&app, filter));
    press(&mut app, filter);
    assert!(folded(&app, filter));
    assert!(app.state.project.dirty);
    assert!(app.dragged_device_card.is_none());

    // Folding is no step of its own: Undo takes back the edit before it.
    let _ = app.update(Message::Project(ProjectMsg::Undo));
    assert!(folded(&app, filter));

    press(&mut app, filter);
    press(&mut app, filter);
    assert!(!folded(&app, filter));
}

#[tokio::test]
async fn folded_cards_are_saved_with_the_project() {
    let (mut app, track_id, [filter, delay, _]) = app();
    let device = |effect_id| FoldedDevice {
        track_id,
        effect_id: Some(effect_id),
        midi: false,
        modulators: false,
    };
    let _ = app.update(Message::ToggleDeviceFold(device(delay)));
    // A fold of a device that is gone is not kept.
    let _ = app.update(Message::ToggleDeviceFold(device(filter)));
    let _ = app.update(Message::remove_effect(track_id, filter));

    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("folded.foniq");
    let project = app.project_for_save();
    assert_eq!(project.folded_devices, [device(delay)]);
    super::super::save_project_async(path.clone(), None, project)
        .await
        .unwrap();
    let loaded = super::super::load_project_async(path, 48_000)
        .await
        .unwrap();
    let mut reopened = super::super::test_support::app();
    reopened.rebuild_from_loaded_project(loaded);

    assert!(reopened.is_device_folded(device(delay)));
    // Opening adds the channel's own EQ after the saved devices.
    let chain = effects(&reopened, track_id);
    assert!(
        chain.contains(&delay) && !chain.contains(&filter),
        "{chain:?}"
    );
    // A new project starts with every card open.
    reopened.reset_to_new_project();
    assert!(reopened.state.folded_devices.is_empty());
}

#[test]
fn the_modulators_card_folds_on_a_double_click_and_the_fold_is_saved() {
    let (mut app, track_id, _) = app();
    let fold = FoldedDevice::modulators(track_id);
    let open = app.modulator_card_width(&app.state.project_tracks.tracks[0], 2000.0);
    for _ in 0..2 {
        let _ = app.update(Message::DeviceTitlePressed(fold));
    }
    assert!(app.is_device_folded(fold));
    assert!(app.folded_devices_to_save().contains(&fold));
    let folded = app.modulator_card_width(&app.state.project_tracks.tracks[0], 2000.0);
    assert!(folded < open, "{folded} < {open}");
    // The fold reads back from a project saved before the card could fold.
    let old: FoldedDevice =
        serde_json::from_str(&serde_json::to_string(&FoldedDevice::instrument(track_id)).unwrap())
            .unwrap();
    assert!(!old.modulators);
}

#[test]
fn the_modulators_card_narrows_with_the_device_section_and_keeps_its_targets() {
    use super::modulator_devices::MODULATOR_WIDTHS;
    let (mut app, track_id, _) = app();
    let _ = app.update(Message::Modulation(
        crate::domains::modulation::ModulationMsg::Add(
            track_id,
            foniq_core::modulation::ModulatorKind::Lfo,
        ),
    ));
    let track = &app.state.project_tracks.tracks[0];
    assert!(!track.modulators.is_empty());

    let wide = app.modulator_card_width(track, 2000.0);
    let medium = app.modulator_card_width(track, MODULATOR_WIDTHS.medium);
    let narrow = app.modulator_card_width(track, 300.0);

    assert_eq!(wide, MODULATOR_WIDTHS.expanded);
    assert_eq!(medium, MODULATOR_WIDTHS.medium);
    assert_eq!(narrow, MODULATOR_WIDTHS.compact);
}

#[test]
fn a_chain_scrolls_only_near_its_ends() {
    assert!(super::chain_scroll_step(990.0, 200.0, 1_000.0) > 0.0);
    assert!(super::chain_scroll_step(210.0, 200.0, 1_000.0) < 0.0);
    assert_eq!(super::chain_scroll_step(600.0, 200.0, 1_000.0), 0.0);
}
