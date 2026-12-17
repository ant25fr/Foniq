//! The welcome screen and templates through the router.

use iced::{mouse, Point};

use super::*;
use crate::app::test_support::{app, run_until_idle};
use crate::app::view_harness::events_at;
use crate::domains::welcome::{self, TemplateRef, UserTemplate};
use crate::message::MenuOverlay;
use crate::state::Workspace;
use foniq_core::effect::EffectType;
use foniq_core::midi::InstrumentKind;

fn close(app: &mut App) {
    let _ = app.update(Message::dismiss_menu(MenuOverlay::Welcome));
}

fn choose(app: &mut App, message: WelcomeMsg) {
    let _ = app.update(Message::Welcome(message));
}

#[test]
fn a_built_in_template_opens_untitled_with_its_tracks_and_returns() {
    let mut app = app();
    app.open_welcome();

    choose(&mut app, WelcomeMsg::New(ProjectTemplate::DrumAndBass));

    assert!(!app.state.welcome.open);
    let project = &app.state.project_tracks;
    let tracks: Vec<_> = project
        .tracks
        .iter()
        .map(|track| (track.name.as_str(), track.instrument_kind))
        .collect();
    assert_eq!(
        tracks,
        [
            ("Drums", Some(InstrumentKind::AnalogDrums)),
            ("Sub", Some(InstrumentKind::SubtractiveSynth)),
            ("Bass", Some(InstrumentKind::FmSynth)),
            ("Lead", Some(InstrumentKind::WavetableSynth)),
        ]
    );
    let returns: Vec<_> = project
        .buses
        .iter()
        .map(|bus| bus.effects[0].effect_type)
        .collect();
    assert_eq!(returns, [EffectType::Reverb, EffectType::Echo]);
    assert!(
        !project.master.effects.is_empty(),
        "the master keeps its EQ"
    );
    assert_eq!(app.state.transport.bpm, 174.0);
    assert_eq!(app.state.view.workspace, Workspace::Arrange);
    assert_eq!(app.state.project.current_path, None);
    assert!(!app.state.project.dirty);
}

#[test]
fn the_live_set_opens_in_perform_with_its_scenes_and_empty_clears_it() {
    let mut app = app();

    choose(&mut app, WelcomeMsg::New(ProjectTemplate::LiveSet));
    assert_eq!(app.state.view.workspace, Workspace::Perform);
    assert_eq!(app.state.perform.clips.scene(2).unwrap().name, "Chorus");
    assert_eq!(app.state.project_tracks.tracks.len(), 4);

    choose(&mut app, WelcomeMsg::New(ProjectTemplate::Empty));
    assert!(app.state.project_tracks.tracks.is_empty());
    assert!(app.state.project_tracks.buses.is_empty());
    assert!(app.state.perform.clips.scene(2).is_none());
    assert_eq!(app.state.transport.bpm, 120.0);
}

#[test]
fn a_template_asks_before_dropping_unsaved_edits() {
    let mut app = app();
    app.state.project.dirty = true;
    app.open_welcome();

    choose(&mut app, WelcomeMsg::New(ProjectTemplate::Beat));
    assert!(app.state.project.close_confirm_open);
    assert!(app.state.project_tracks.tracks.is_empty());

    let _ = app.update(Message::CloseConfirmDiscard);
    assert_eq!(app.state.project_tracks.tracks.len(), 3);
}

#[tokio::test]
async fn the_open_project_saved_as_a_template_starts_new_ones() {
    let mut app = app();
    choose(&mut app, WelcomeMsg::New(ProjectTemplate::Beat));
    std::fs::create_dir_all(welcome::templates_dir()).unwrap();
    let name = "Router template test";
    save_as(&mut app, name).await;

    let saved = welcome::templates_dir().join(format!("{name}.foniq"));
    assert!(saved.is_file(), "{}", app.state.status_text);
    assert_eq!(app.state.project.current_path, None, "the project stays");
    app.open_welcome();
    assert!(app.state.welcome.templates.contains(&UserTemplate {
        name: name.into(),
        path: saved.clone(),
    }));

    choose(&mut app, WelcomeMsg::New(ProjectTemplate::Empty));
    run_until_idle(
        &mut app,
        Message::Welcome(WelcomeMsg::NewFromFile(saved.clone())),
    )
    .await;
    assert_eq!(app.state.project_tracks.tracks.len(), 3);
    assert_eq!(app.state.project.current_path, None);
    assert!(!app.state.project.recent_project_paths.contains(&saved));

    // One press asks, the second deletes.
    choose(&mut app, WelcomeMsg::Delete(saved.clone()));
    assert!(saved.is_file());
    choose(&mut app, WelcomeMsg::AskDelete(saved.clone()));
    choose(&mut app, WelcomeMsg::Delete(saved.clone()));
    assert!(!saved.exists());
}

/// File > Save as Template, the name typed and entered.
async fn save_as(app: &mut App, name: &str) {
    choose(app, WelcomeMsg::NameTemplate);
    choose(app, WelcomeMsg::EditName(name.into()));
    run_until_idle(app, Message::Welcome(WelcomeMsg::CommitName)).await;
}

/// A file in the templates folder, absent again once dropped.
struct Kept(std::path::PathBuf);

impl Kept {
    fn new(name: &str, content: &[u8]) -> Self {
        std::fs::create_dir_all(welcome::templates_dir()).unwrap();
        let path = welcome::template_file(name).unwrap();
        std::fs::write(&path, content).unwrap();
        Self(path)
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[tokio::test]
async fn a_template_of_the_same_name_is_replaced_only_on_the_second_press() {
    let mut app = app();
    let kept = Kept::new("Router kept template", b"kept");

    save_as(&mut app, "Router kept template").await;

    assert_eq!(std::fs::read(&kept.0).unwrap(), b"kept");
    assert!(app.state.welcome.naming.as_ref().unwrap().replace);

    // Another name asks again.
    choose(
        &mut app,
        WelcomeMsg::EditName("Router kept template".into()),
    );
    assert!(!app.state.welcome.naming.as_ref().unwrap().replace);
    run_until_idle(&mut app, Message::Welcome(WelcomeMsg::CommitName)).await;
    run_until_idle(&mut app, Message::Welcome(WelcomeMsg::CommitName)).await;

    assert!(app.state.welcome.naming.is_none());
    assert_ne!(std::fs::read(&kept.0).unwrap(), b"kept");
}

#[test]
fn a_name_no_file_can_have_stays_to_be_corrected() {
    let mut app = app();

    choose(&mut app, WelcomeMsg::NameTemplate);
    choose(&mut app, WelcomeMsg::EditName("a/b".into()));
    choose(&mut app, WelcomeMsg::CommitName);

    let naming = app.state.welcome.naming.as_ref().unwrap();
    assert!(naming.problem.is_some());
    assert_eq!(naming.text, "a/b");
}

#[test]
fn a_template_is_renamed_without_replacing_another_and_stays_the_default() {
    let mut app = app();
    let first = Kept::new("Router rename first", b"first");
    let second = Kept::new("Router rename second", b"second");
    let renamed = Kept(welcome::template_file("Router rename third").unwrap());
    let _ = std::fs::remove_file(&renamed.0);
    app.open_welcome();
    let default = Some(TemplateRef::File(first.0.clone()));
    choose(&mut app, WelcomeMsg::SetDefault(default));

    choose(&mut app, WelcomeMsg::StartRename(first.0.clone()));
    choose(
        &mut app,
        WelcomeMsg::EditName("ROUTER rename second".into()),
    );
    choose(&mut app, WelcomeMsg::CommitName);
    assert_eq!(std::fs::read(&second.0).unwrap(), b"second");
    assert!(app.state.welcome.naming.as_ref().unwrap().problem.is_some());

    choose(&mut app, WelcomeMsg::EditName("Router rename third".into()));
    choose(&mut app, WelcomeMsg::CommitName);

    assert!(!first.0.exists());
    assert_eq!(std::fs::read(&renamed.0).unwrap(), b"first");
    assert_eq!(
        app.state.welcome.default_template,
        Some(TemplateRef::File(renamed.0.clone()))
    );

    // Deleting the default leaves none.
    choose(&mut app, WelcomeMsg::AskDelete(renamed.0.clone()));
    choose(&mut app, WelcomeMsg::Delete(renamed.0.clone()));
    assert_eq!(app.state.welcome.default_template, None);
}

#[tokio::test]
async fn the_default_template_is_what_the_application_starts_with() {
    let mut app = app();
    app.state.welcome.default_template = Some(TemplateRef::BuiltIn(ProjectTemplate::Beat));

    let _ = app.start_with_default_template();

    assert_eq!(app.state.project_tracks.tracks.len(), 3);
    assert_eq!(app.state.project.current_path, None);

    let gone = welcome::template_file("Router default gone").unwrap();
    app.state.welcome.default_template = Some(TemplateRef::File(gone));
    let _ = app.start_with_default_template();
    assert_eq!(app.state.welcome.default_template, None);
    assert!(app.state.status_text.contains("no longer"));
}

#[tokio::test]
async fn a_default_template_still_loading_never_replaces_the_choice_made_since() {
    let mut app = app();
    choose(&mut app, WelcomeMsg::New(ProjectTemplate::Beat));
    let name = "Router slow default";
    let file = Kept(welcome::template_file(name).unwrap());
    save_as(&mut app, name).await;
    assert!(file.0.is_file(), "{}", app.state.status_text);

    app.state.welcome.default_template = Some(TemplateRef::File(file.0.clone()));
    let loading = app.start_with_default_template();
    choose(&mut app, WelcomeMsg::New(ProjectTemplate::DrumAndBass));
    // The abandoned load delivers nothing.
    if let Some(mut actions) = iced_runtime::task::into_stream(loading) {
        use iced_runtime::futures::futures::StreamExt;
        while let Some(action) = actions.next().await {
            if let iced_runtime::Action::Output(message) = action {
                let _ = app.update(message);
            }
        }
    }

    assert_eq!(app.state.project_tracks.tracks.len(), 4);
}

#[tokio::test]
async fn pointing_at_a_template_shows_what_it_holds() {
    let mut app = app();
    choose(&mut app, WelcomeMsg::New(ProjectTemplate::LiveSet));
    let name = "Router preview";
    let file = Kept(welcome::template_file(name).unwrap());
    save_as(&mut app, name).await;
    choose(&mut app, WelcomeMsg::New(ProjectTemplate::Empty));
    app.open_welcome();

    let of = TemplateRef::File(file.0.clone());
    run_until_idle(&mut app, Message::Welcome(WelcomeMsg::Preview(of.clone()))).await;

    let (shown, summary) = app.state.welcome.preview.clone().unwrap();
    assert_eq!(shown, of);
    let summary = summary.unwrap().unwrap();
    assert_eq!(summary.scenes, 5);
    assert_eq!(summary.tracks, ["Drums", "Bass", "Chords", "Lead"]);
    assert!(app.state.project_tracks.tracks.is_empty(), "nothing opened");

    // A late answer about another template is dropped.
    let other = TemplateRef::BuiltIn(ProjectTemplate::Beat);
    choose(&mut app, WelcomeMsg::Preview(other.clone()));
    choose(&mut app, WelcomeMsg::Previewed(of, Err("late".into())));
    let (shown, summary) = app.state.welcome.preview.clone().unwrap();
    assert_eq!(shown, other);
    assert!(summary.unwrap().is_ok());
}

#[tokio::test]
async fn keys_do_not_reach_the_project_behind_a_dialog() {
    use iced::keyboard::{key, Event, Key, Location, Modifiers};
    let space = || Event::KeyPressed {
        key: Key::Named(key::Named::Space),
        modified_key: Key::Named(key::Named::Space),
        physical_key: key::Physical::Code(key::Code::Space),
        location: Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
    };
    let mut app = app();
    app.state.status_text.clear();
    let playing = |app: &App| app.state.transport.playback != crate::state::PlaybackPhase::Stopped;

    app.open_welcome();
    run_until_idle(
        &mut app,
        Message::KeyboardInput {
            event: space(),
            occurred_at: std::time::Instant::now(),
        },
    )
    .await;
    assert!(!playing(&app));
    close(&mut app);
    choose(&mut app, WelcomeMsg::NameTemplate);
    run_until_idle(
        &mut app,
        Message::KeyboardInput {
            event: space(),
            occurred_at: std::time::Instant::now(),
        },
    )
    .await;
    assert!(!playing(&app));
    choose(&mut app, WelcomeMsg::CancelName);
    run_until_idle(
        &mut app,
        Message::KeyboardInput {
            event: space(),
            occurred_at: std::time::Instant::now(),
        },
    )
    .await;
    assert!(playing(&app), "the control: Space plays the project");
}

#[test]
fn closing_the_screen_drops_a_rename_with_it() {
    let mut app = app();
    let file = Kept::new("Router closed rename", b"x");
    app.open_welcome();
    choose(&mut app, WelcomeMsg::StartRename(file.0.clone()));

    let _ = app.update(Message::dismiss_menu(MenuOverlay::Welcome));

    assert!(!app.keys_are_covered());
}

#[test]
fn a_file_outside_the_templates_folder_is_never_deleted() {
    let mut app = app();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("song.foniq");
    std::fs::write(&path, b"x").unwrap();

    choose(&mut app, WelcomeMsg::AskDelete(path.clone()));
    choose(&mut app, WelcomeMsg::Delete(path.clone()));

    assert!(path.is_file());
}

#[test]
fn escape_and_the_checkbox_are_honoured() {
    let mut app = app();
    app.open_welcome();
    assert_eq!(
        crate::app::menu_lifecycle::visible(&app.state),
        Some(MenuOverlay::Welcome)
    );
    choose(&mut app, WelcomeMsg::SetShowAtStartup(false));
    assert!(!app.state.welcome.show_at_startup);

    let _ = app.update(Message::dismiss_menu(MenuOverlay::Welcome));
    assert!(!app.state.welcome.open);
}

#[test]
fn the_screen_offers_templates_recent_projects_and_browsing() {
    let mut app = app();
    app.state.view.window_width = 1_200.0;
    app.state.view.window_height = 800.0;
    let recent = std::path::PathBuf::from("songs").join("first.foniq");
    app.state.project.recent_project_paths = vec![recent.clone()];
    app.open_welcome();

    // Clicks down the middle of each column.
    let mut sent = Vec::new();
    for x in [400.0, 660.0] {
        let mut y = 150.0;
        while y < 700.0 {
            let point = Point::new(x, y);
            sent.extend(
                events_at(
                    &app,
                    point,
                    &[
                        iced::Event::Mouse(mouse::Event::CursorMoved { position: point }),
                        iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                    ],
                )
                .iter()
                .map(|message| format!("{message:?}")),
            );
            y += 8.0;
        }
    }

    for wanted in ProjectTemplate::ALL
        .map(WelcomeMsg::New)
        .into_iter()
        .chain([WelcomeMsg::OpenRecent(recent), WelcomeMsg::Browse])
    {
        let wanted = format!("{:?}", Message::Welcome(wanted));
        assert!(sent.contains(&wanted), "{wanted}");
    }
}

#[test]
fn a_rendered_preview_plays_only_if_still_asked_for_and_stops_with_the_screen() {
    use crate::app::project_preview::PreviewAudio;
    use crate::domains::welcome::Listening;
    let mut app = app();
    app.open_welcome();
    let beat = TemplateRef::BuiltIn(ProjectTemplate::Beat);
    let live = TemplateRef::BuiltIn(ProjectTemplate::LiveSet);
    let heard = || PreviewAudio {
        audio: std::sync::Arc::new(foniq_core::audio_buffer::DecodedAudio {
            channels: vec![vec![0.1; 64], vec![0.1; 64]],
            sample_rate: 48_000,
        }),
        left_out: vec!["1 plugin silent".into()],
    };

    // A render that comes back for something no longer asked for is dropped.
    app.state.welcome.listening = Some((live.clone(), Listening::Rendering));
    choose(&mut app, WelcomeMsg::Listened(beat.clone(), Ok(heard())));
    assert_eq!(
        app.state.welcome.listening,
        Some((live.clone(), Listening::Rendering))
    );

    choose(&mut app, WelcomeMsg::Listened(live.clone(), Ok(heard())));
    assert_eq!(
        app.state.welcome.listening,
        Some((
            live.clone(),
            Listening::Playing(vec!["1 plugin silent".into()])
        ))
    );

    // Closing the screen stops it.
    close(&mut app);
    assert_eq!(app.state.welcome.listening, None);
}

#[test]
fn a_default_template_renamed_outside_the_application_stays_the_default() {
    let mut app = app();
    std::fs::create_dir_all(welcome::templates_dir()).unwrap();
    let before = Kept(welcome::template_file("Router outside before").unwrap());
    let after = Kept(welcome::template_file("Router outside after").unwrap());
    std::fs::write(
        &before.0,
        b"a default template renamed in the file explorer",
    )
    .unwrap();
    choose(
        &mut app,
        WelcomeMsg::SetDefault(Some(TemplateRef::File(before.0.clone()))),
    );
    assert!(app.state.welcome.default_print.is_some());

    std::fs::rename(&before.0, &after.0).unwrap();
    let _ = app.start_with_default_template();

    assert_eq!(
        app.state.welcome.default_template,
        Some(TemplateRef::File(after.0.clone()))
    );
    assert!(app.state.status_text.contains("Router outside after"));

    // Gone for good: no longer the default.
    std::fs::remove_file(&after.0).unwrap();
    let _ = app.start_with_default_template();
    assert_eq!(app.state.welcome.default_template, None);
    assert_eq!(app.state.welcome.default_print, None);
}
