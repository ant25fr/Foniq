//! Application lifecycle, domain dispatch and engine-event consumer composition.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::{Subscription, Task, Theme};

use crate::domains::browser::BrowserMsg;
use crate::domains::perform::PerformMsg;
use crate::domains::view::ViewMsg;
use foniq_audio_io::audio_host::AudioBackend;
use foniq_audio_io::audio_stream::AudioOutputStream;
use foniq_core::constants::UI_TICK_MS;
use foniq_core::track::MediaSourceRef;
use foniq_engine::commands::EngineCommand;
use foniq_engine::engine::AudioEngine;
use foniq_engine::events::EngineEvent;
use foniq_plugin_host::gui::PluginGuiKey;
use rtrb::Consumer;

use crate::services::plugin_loader::{PluginInstrumentLoadResult, PluginLoadResult};

use crate::domains::audio_settings::AudioSettingsState;
use crate::message::{Message, ProjectLoadResult};
use crate::plugin_window::{PluginRawPtr, PluginWindowManager};
use crate::state::{AppState, AudioStreamHealth};
use crate::theme as th;
use crate::ui_settings::UiSettings;

pub(super) const RAW_AUDITION_PLAYING: &str = "RAW Audition playing";
pub(super) const WARP_AUDITION_PLAYING: &str = "WARP Audition playing";
pub(super) const WARP_AUDITION_PREPARING: &str = "Preparing WARP Audition";

/// How far MIDI input timing may be moved, in milliseconds either way.
pub(crate) const MIDI_OFFSET_LIMIT_MS: i32 = 200;

struct App {
    state: AppState,
    sidechain_sync_inputs: Option<sidechain_sync::RoutingInputs>,
    track_meter_peaks: std::collections::HashMap<foniq_core::id::TrackId, (f32, f32)>,
    /// When each channel last clipped at digital full scale, for the meters'
    /// clip witness.
    track_clip_at: std::collections::HashMap<foniq_core::id::TrackId, std::time::Instant>,
    /// The Visual Mix's zoom and centre, kept while its tab is away.
    visual_mix_view: crate::widgets::visual_mixer::View,
    /// When the meters last fell.
    meters_fell_at: Option<std::time::Instant>,
    /// Follows the pointer during another app's drag.
    pointer_poll: desktop_pointer::PointerPoll,
    edge_shortcuts: EdgeShortcutState,
    /// Stops the project being loaded.
    load_abort: Option<iced::task::Handle>,
    /// Effective key bindings (defaults + user overrides from ui.json).
    /// The global key handler routes through this, and Settings →
    /// Shortcuts edits it.
    pub(crate) shortcuts: crate::shortcuts::Shortcuts,
    cmd_tx: crate::domains::EngineCommandQueue,
    event_rx: Option<Consumer<EngineEvent>>,
    _stream: Option<AudioOutputStream>,
    sample_retirement: sample_retirement::SampleRetirement,
    input_bridge: Arc<foniq_audio_io::audio_input::AudioInputBridge>,
    /// Open only while one Audio Track is armed or explicitly monitors input.
    _input_stream: Option<foniq_audio_io::audio_input::AudioInputStream>,
    // Channels for receiving loaded plugins from background threads
    plugin_effect_rx: std::sync::mpsc::Receiver<PluginLoadResult>,
    plugin_effect_tx: std::sync::mpsc::Sender<PluginLoadResult>,
    plugin_instrument_rx: std::sync::mpsc::Receiver<PluginInstrumentLoadResult>,
    plugin_instrument_tx: std::sync::mpsc::Sender<PluginInstrumentLoadResult>,
    plugin_load_requests: plugin_load_requests::PluginLoadRequests,
    device_meters: device_meters::DeviceMeters,
    gain_devices: gain_devices::GainDevices,
    eq_devices: eq_devices::EqDevices,
    widener_devices: widener_devices::WidenerDevices,
    compressor_devices: compressor_devices::CompressorDevices,
    filter_panels: device_panels::DevicePanels<crate::domains::filter::FilterPanelState>,
    gate_panels: device_panels::DevicePanels<crate::domains::gate::GatePanelState>,
    card_panels: device_panels::DevicePanels<crate::domains::device_card::CardPanelState>,
    /// The device whose scope is sent over the arrangement, if any.
    scope: Option<foniq_core::id::EffectId>,
    /// The track whose Sampler waveform is over the arrangement; never set
    /// along with `scope`.
    sampler_scope: Option<foniq_core::id::TrackId>,
    /// The open wavetable library.
    wavetable_library: Option<wavetable_library::WavetableLibrary>,
    multiband_panels:
        device_panels::DevicePanels<crate::domains::multiband_dynamics::MultibandPanelState>,
    instrument_panels: std::collections::HashMap<
        foniq_core::id::TrackId,
        crate::domains::instrument_card::InstrumentPanel,
    >,
    param_entry: Option<crate::domains::param_entry::ValueEntry>,
    device_presets: device_presets::DevicePresetRuntime,
    // Plugin GUI support
    plugin_window_manager: Option<PluginWindowManager>,
    plugin_gui_raw_ptrs: std::collections::HashMap<PluginGuiKey, PluginRawPtr>,
    /// Raw pointers for live state capture at save time, keyed like
    /// the GUI pointers. Entries live exactly as long as the device.
    plugin_state_ptrs: std::collections::HashMap<PluginGuiKey, foniq_plugin_host::PluginStatePtr>,
    /// The last state each sandboxed plugin gave, kept so that capturing a
    /// device never asks a bridge on the interface thread (a hung plugin
    /// would freeze it). Saves refresh it first, off the thread.
    remote_plugin_states: std::collections::HashMap<PluginGuiKey, String>,
    /// Set while a save resumes after refreshing `remote_plugin_states`.
    remote_states_ready: bool,
    /// The sandboxed plugins are being asked for their states for a save.
    remote_states_pending: bool,
    /// When the sandboxed plugins were last asked in the background, and
    /// whether that read is still out. Apart from `remote_states_pending`, so
    /// that a save never waits behind it or is dropped for it.
    remote_states_refreshed_at: Option<std::time::Instant>,
    remote_states_refreshing: bool,
    /// Sandboxed plugin instances: bridge subprocess handles kept for GUI
    /// commands and live state capture. Dropping the last reference kills
    /// the subprocess.
    plugin_remote_handles: std::collections::HashMap<
        PluginGuiKey,
        std::sync::Arc<foniq_plugin_host::bridge::BridgeChild>,
    >,
    /// The silent blocks of each sandboxed plugin already said, and when the
    /// last message was.
    silent_blocks_said: std::collections::HashMap<PluginGuiKey, u64>,
    late_plugins_said_at: Option<std::time::Instant>,
    /// Plugin preflight and render progress for the one active project export.
    export_job: Option<project_export::ExportJob>,
    export_render_progress: Option<Arc<std::sync::atomic::AtomicU8>>,
    /// The stem separation in flight, which the status bar shows and stops.
    stem_job: Option<Arc<stems::StemJob>>,
    /// Install was pressed with unsaved changes: the update goes in once
    /// the save it started is done.
    install_after_save: bool,
    export_plugin_return_rx:
        Option<std::sync::mpsc::Receiver<foniq_engine::render::OfflinePlugins>>,

    /// Generation for the whole Browser import pipeline. Bumped on
    /// cancellation and project reset so an in-flight WARP preparation
    /// cannot land a clip afterwards.
    browser_import_request: tracked_request::RequestBatch,
    /// Prepared files of a multi-file drop that wait for the ones selected
    /// before them, by drop number.
    drop_gates: std::collections::HashMap<
        u64,
        drop_gate::DropGate<(
            crate::message::BrowserImportTarget,
            crate::message::PreparedBrowserImport,
        )>,
    >,

    // External MIDI input (USB keyboard, Ableton Push, virtual cable...).
    // Dropping the handle closes the port.
    midi_ports: midi_ports::MidiPorts,
    /// Ableton Link: the tempo and start and stop shared with other apps.
    link: link::LinkState,
    /// The Arrange header being dragged.
    dragged_header: Option<header_drag::HeaderDrag>,
    /// The device being dragged along its chain.
    dragged_device_card: Option<device_drag::DeviceDrag>,
    /// The device title pressed last, to tell a double-click on it.
    device_title_clicks: (
        Option<foniq_core::effect::FoldedDevice>,
        crate::widgets::double_click::DoubleClick,
    ),
    /// The freeze or bounce in place being rendered.
    pending_track_render: Option<track_freeze::TrackRender>,
    /// The project whose audio the running bounce or freeze was made of.
    bounce_document: u64,
    /// The project the running sample rate conversion was made from.
    converting_document: Option<u64>,
    midi_learn: midi_mapping::MidiLearn,
    midi_out: midi_out::MidiOut,
    direct_midi: live_midi::DirectMidi,
    /// Cached list of port names last seen by `list_midi_input_ports`.
    /// Populated when the user opens the MIDI picker; used so the UI
    /// can show a dropdown without re-scanning on every frame.
    midi_input_ports: Vec<String>,

    /// Multiplier iced applies to the whole logical coordinate space.
    /// It lives on the shell rather than in `AppState` because it
    /// describes the window the project is viewed through, not the
    /// project or the view layout, and nothing about it is undoable.
    interface_scale: f32,
    /// Debounce, revision, and in-flight coordination for project saves.
    save_runtime: save_runtime::SaveRuntime,
    // Undo / redo
}

pub fn run() -> iced::Result {
    // Raw 64x64 RGBA (assets/icon/foniq-64.rgba, generated from
    // assets/icon/foniq-small.svg) so the window icon needs no image
    // decoder in the dependency tree.
    let icon = iced::window::icon::from_rgba(
        include_bytes!("../../../../assets/icon/foniq-64.rgba").to_vec(),
        64,
        64,
    )
    .ok();
    crate::typography::load_bundled_fonts();
    #[cfg(not(any(target_os = "macos", windows)))]
    crate::plugin_window::outlive_editor_errors();
    crate::ui_stall::start(crate::ui_settings::settings_folder().join("ui-stalls.log"));
    let result = iced::application(App::title, App::update_watched, App::view_watched)
        .theme(App::theme)
        .scale_factor(App::scale_factor)
        .antialiasing(true)
        .subscription(App::subscription)
        // Unsaved edits get a confirmation instead of a silent exit, so the
        // close request has to reach `update` rather than the window itself.
        .exit_on_close_request(false)
        .window({
            #[allow(unused_mut)]
            let mut settings = iced::window::Settings {
                icon,
                min_size: Some(iced::Size::new(900.0, 600.0)),
                ..Default::default()
            };
            // WM_CLASS / app_id: lets docks and taskbars match the
            // window to a foniq.desktop entry instead of guessing.
            // The field only exists in the Linux settings variant.
            #[cfg(target_os = "linux")]
            {
                settings.platform_specific.application_id = "foniq".to_string();
            }
            settings
        })
        .window_size((1400.0, 900.0))
        .run_with(App::new);
    // Whatever way the window went, the preferences land before the process.
    crate::background_save::flush(std::time::Duration::from_secs(5));
    result
}

mod actions;
mod audio_join_preparation;
mod audio_recording;
mod audio_settings;
mod audio_take_finalization;
mod audio_tasks;
mod auto_pan_devices;
mod automation_takeover;
mod bitcrush_devices;
mod bounce;
mod capture;
mod card_devices;
mod channel_name_press;
mod compensation;
mod compressor_devices;
mod computer_keyboard;
mod daw_export;
mod delay_devices;
mod device_meters;
mod device_panels;
pub(crate) mod device_presets;
mod drive_devices;
mod drum_kits;
mod drum_rack_devices;
mod drum_rack_preparation;
mod engine_events;
mod eq_devices;
mod filter_devices;
mod fm_devices;
mod follow_playhead;
mod gain_devices;
mod gate_devices;
mod generated_media;
mod instrument_devices;
mod keyboard;
mod late_plugins;
mod local_watcher;
mod menu_lifecycle;
mod midi_from;
#[cfg(test)]
mod midi_from_tests;
#[cfg(test)]
mod midi_out_tests;

mod missing_files;
#[cfg(all(test, windows))]
#[path = "remote_states_tests.rs"]
mod remote_states_tests;
mod stem_model;
mod stems;
mod unchanged_edits;
pub(crate) use stems::Separated;
mod param_entry;
mod phaser_devices;
mod piano_roll_framing;
mod plucked_devices;
mod rack_presets;
mod rename_focus;
mod reverb_devices;
mod sampler_devices;
mod synth_devices;
mod tasks;
mod tracked_request;
mod wavetable_devices;
mod widener_devices;

pub(crate) use audio_tasks::*;
use drum_rack_preparation::*;
pub(crate) use keyboard::*;
use tasks::*;
mod grid_presets;
#[cfg(test)]
mod grid_tests;
mod media;
mod media_import;
mod plugins;
mod project_export;
mod project_io;
pub(crate) mod project_preview;
#[cfg(test)]
mod project_replacement_tests;
mod project_replay;
mod project_sample_rate;
mod project_sections;
mod project_serialization;
#[cfg(test)]
mod quantize_apply_tests;
mod quick_add;
mod save_runtime;
mod sidechain;
mod timeline_results;
#[cfg(test)]
mod track_tempo_fix_tests;
mod transient_markers;
mod update;
mod update_audio_edits;
mod update_media;
mod update_part_1;
mod update_part_2;
mod update_part_3;
mod update_part_4;
mod update_policy;
mod update_project;
mod update_services;
mod update_timeline;
mod update_view;
mod views_about;
mod views_arrangement;
mod views_audio_clip;
mod views_automation;
mod views_browser;
mod views_browser_audition;
mod views_browser_category;
mod views_browser_places;
mod views_browser_style;
mod views_clip_swing;
mod views_close_confirm;
mod views_control_bar;
mod views_control_bar_style;
mod views_control_status;
mod views_detail;
mod views_devices;
mod views_dialog;
mod views_file_menu;
mod views_grid;
mod views_grid_menu;
mod views_midi_file_layout;
mod views_mixer;
mod views_overlays;
mod views_perform_header;
mod views_quick_add;
mod views_scope;
mod views_settings;
mod views_settings_appearance;
mod views_settings_audio;
mod views_settings_midi;
mod views_settings_perform;
mod views_settings_project;
mod views_settings_rows;
mod views_settings_shortcuts;
mod views_settings_updates;
mod views_shell;
mod views_step_sequencer;
mod views_takes;
mod views_transient_analysis;
mod views_transport;
mod views_welcome;
pub(crate) mod wavetable_library;
mod welcome;
mod window_policy;

mod sample_retirement;

mod desktop_drop;
mod drop_batch_placement;
mod drop_gate;

mod desktop_pointer;
pub(crate) use desktop_pointer::PointerWindow;
#[cfg(target_os = "macos")]
mod desktop_pointer_macos;
#[cfg(windows)]
mod desktop_pointer_windows;
#[cfg(all(test, windows))]
mod desktop_pointer_windows_tests;
#[cfg(not(any(target_os = "macos", windows)))]
mod desktop_pointer_x11;
mod drop_target_probe;

#[cfg(test)]
mod agent_reopen_tests;
#[cfg(test)]
mod arrange_fixes_tests;
#[cfg(test)]
mod demo_project_tests;
#[cfg(test)]
mod demo_stop_load_tests;
#[cfg(test)]
mod desktop_pointer_tests;
#[cfg(test)]
mod interface_fixes_tests;

mod drag_ghost;

#[cfg(test)]
mod drag_ghost_tests;

#[cfg(test)]
mod new_track_drop_tests;

#[cfg(test)]
mod arrange_panes_tests;
#[cfg(test)]
mod clip_color_menu_tests;
#[cfg(test)]
mod empty_space_drop_tests;
#[cfg(test)]
mod fullscreen_tests;
#[cfg(test)]
mod new_track_volume_tests;
#[cfg(test)]
mod scene_tests;
#[cfg(test)]
mod software_canvas_tests;
#[cfg(test)]
mod stale_stretch_tests;
#[cfg(test)]
mod step_sequencer_tests;
#[cfg(test)]
mod stretch_render_tests;
#[cfg(test)]
mod undo_redo_view_tests;
#[cfg(test)]
mod view_harness;
#[cfg(test)]
mod visual_mix_tests;
#[cfg(test)]
mod wheel_zoom_view_tests;

mod midi_audition;
mod midi_file_drop;

#[cfg(test)]
mod device_panel_drop_tests;

#[cfg(test)]
mod midi_file_drop_tests;

#[cfg(test)]
mod browser_midi_audition_tests;

#[cfg(test)]
mod desktop_drop_tests;

#[cfg(test)]
mod instrument_media_retirement_tests;

#[cfg(test)]
mod instrument_media_shutdown_tests;

#[cfg(test)]
mod instrument_media_ui_flow_tests;

#[cfg(test)]
mod damaged_project_fuzz_tests;
#[cfg(test)]
mod hostile_project_tests;
#[cfg(test)]
mod instrument_placement_tests;
#[cfg(test)]
mod loop_region_persistence_tests;
#[cfg(test)]
mod message_fuzz_tests;
#[cfg(test)]
mod project_format_v1_tests;
#[cfg(test)]
mod sample_rate_import_tests;
#[cfg(test)]
mod sample_rate_reopen_tests;
#[cfg(test)]
mod save_round_trip_tests;
#[cfg(test)]
mod track_height_tests;
#[cfg(test)]
mod user_files_fuzz_tests;

impl Drop for App {
    fn drop(&mut self) {
        // Editor callbacks must finish before the stream, engine event queues,
        // or other fields can drop plugin instances and unload their libraries.
        if let Some(manager) = self.plugin_window_manager.as_mut() {
            manager.close_all();
        }
        // Guards must outlive every callback and the engine's last voice owners.
        drop(self._stream.take());
    }
}

#[path = "mod_new.rs"]
mod new_app;

impl App {
    /// Find a theme by name: built-ins first, then the scanned user
    /// collection.
    pub(crate) fn resolve_theme(&self, name: &str) -> Option<crate::theme::ThemePalette> {
        crate::themes::builtin_by_name(name).or_else(|| {
            self.state
                .user_themes
                .iter()
                .find(|t| t.palette.name == name)
                .map(|t| t.palette.clone())
        })
    }

    fn send_command(&mut self, cmd: EngineCommand) {
        // A sample loaded anew starts without its slices.
        if let EngineCommand::LoadSamplerSample { track_id, .. } = &cmd {
            if let Some(slices) = self.state.sampler_slices.get_mut(track_id) {
                slices.sent = false;
            }
        }
        crate::domains::EngineHandle::send(&mut self.cmd_tx, cmd);
    }

    fn insert_built_in_effect(
        &mut self,
        track_id: foniq_core::id::TrackId,
        effect_id: foniq_core::id::EffectId,
        effect_type: foniq_core::effect::EffectType,
    ) {
        crate::domains::EngineHandle::insert_built_in_effect(
            &mut self.cmd_tx,
            track_id,
            effect_id,
            effect_type,
        );
    }

    fn set_built_in_instrument(
        &mut self,
        track_id: foniq_core::id::TrackId,
        kind: foniq_core::midi::InstrumentKind,
    ) {
        crate::domains::EngineHandle::set_built_in_instrument(&mut self.cmd_tx, track_id, kind);
    }

    /// Puts a Grid instrument playing `patch` on a track.
    fn send_grid_instrument(
        &mut self,
        track_id: foniq_core::id::TrackId,
        patch: &foniq_core::grid::GridPatch,
        params: &[f32],
    ) {
        let sample_rate = self.state.transport.sample_rate as f32;
        self.send_command(foniq_engine::commands::EngineCommand::SetInstrument {
            track_id,
            instrument: foniq_instruments::create_grid(patch, sample_rate, params),
        });
    }

    fn mark_project_dirty(&mut self) {
        self.state.project.dirty = true;
        self.save_runtime.project_changed(
            self.state.auto_save_enabled,
            self.state.project.current_path.is_some(),
            std::time::Instant::now(),
        );
    }
    /// Whether an Arrange timeline is on screen.
    pub(super) fn timeline_on_screen(&self) -> bool {
        self.state.view.workspace == crate::state::Workspace::Arrange
    }

    /// Zoom of the Arrange timeline.
    pub(super) fn timeline_pixels_per_beat(&self) -> f32 {
        self.state.view.viewport.geometry().pixels_per_beat()
    }

    /// Auto-scroll the arrangement when a clip's right edge nears the visible boundary.
    /// Called from resize/move handlers so the view follows the drag.
    fn auto_scroll_to_beat(&mut self, clip_end_beat: f64) {
        // Conservative estimate of canvas width (window minus track headers)
        let canvas_width = 1400.0_f32;
        let geometry = self.state.view.viewport.geometry();
        let visible_beats = geometry.visible_beats(canvas_width);
        let visible_end = self.state.view.viewport.scroll_offset_beats + visible_beats;
        let margin = 2.0_f64;

        if clip_end_beat > visible_end - margin {
            let delta = clip_end_beat - visible_end + margin * 2.0;
            let total = self.state.total_beats();
            self.state.view.viewport.scroll_offset_beats =
                (self.state.view.viewport.scroll_offset_beats + delta).clamp(0.0, total);
        }
        // Also scroll left when dragging toward the left edge
        if clip_end_beat < self.state.view.viewport.scroll_offset_beats + margin
            && self.state.view.viewport.scroll_offset_beats > 0.0
        {
            let delta = self.state.view.viewport.scroll_offset_beats + margin - clip_end_beat;
            self.state.view.viewport.scroll_offset_beats =
                (self.state.view.viewport.scroll_offset_beats - delta).max(0.0);
        }
    }

    /// Re-evaluated by iced after every update, so the title tracks the open
    /// project and its dirty flag without anything having to push it.
    fn title(&self) -> String {
        window_policy::window_title(
            self.state.project.current_path.as_deref(),
            self.state.project.dirty,
        )
    }

    fn theme(&self) -> Theme {
        th::foniq_theme()
    }

    /// Scale of the logical coordinate space the whole interface is
    /// laid out in. iced re-lays-out on change, and widgets keep
    /// working in logical units, so canvases (timeline, piano roll,
    /// meters) receive already-descaled cursor positions and need no
    /// per-widget adjustment.
    fn scale_factor(&self) -> f64 {
        self.interface_scale as f64
    }

    /// Wall-clock interval for the UI tick. iced rebuilds the whole view
    /// and redraws the window after every message, so the tick rate is
    /// the redraw rate: a 60 fps tick costs a full redraw 60 times a
    /// second even when nothing moves. The interval therefore follows
    /// what the UI actually has to animate:
    ///
    /// - [`UI_TICK_MS`] (60 fps) while interacting: an edit drag, a
    ///   recording, an export, an open plugin GUI window, or an open
    ///   hardware MIDI input (key latency must stay sub-frame-ish), or a
    ///   moving LFO plot, so edge auto-scroll, plugin timers, MIDI and the
    ///   LFO's dot stay smooth;
    /// - 33 ms (30 fps) while the transport plays: the playhead and
    ///   meters still move smoothly, at half the redraw cost;
    /// - 100 ms (10 fps) when idle: only time-based housekeeping runs
    ///   (meter decay, pad flashes, auto-save, draining the engine event
    ///   ring, which is empty of position changes while stopped).
    ///
    /// Every poll the tick performs still runs on every tick — only less
    /// often — so behavior is unchanged, just sampled less frequently.
    fn ui_tick_interval(&self) -> std::time::Duration {
        /// Playback tick: 30 fps.
        const PLAY_TICK_MS: u64 = 33;
        /// Idle tick: 10 fps.
        const IDLE_TICK_MS: u64 = 100;
        let playing = !matches!(
            self.state.transport.playback,
            crate::state::PlaybackPhase::Stopped,
        );
        let hot = self.state.audio_recording.is_recording()
            || self.state.perform.clip_record.session.is_some()
            || self.state.arrangement.edit_drag.is_active()
            || self.dragged_device_card.is_some()
            || (self.state.view.workspace == crate::state::Workspace::Perform
                && self.state.perform.timeline_editor().edit_drag.is_active())
            || self.export_render_progress.is_some()
            || self
                .plugin_window_manager
                .as_ref()
                .is_some_and(|manager| manager.any_open())
            || !self.midi_ports.open.is_empty()
            // A moving LFO dot jumps less, and its trail is shorter.
            || self.lfo_plot_shown();
        let ms = if hot {
            UI_TICK_MS
        } else if playing {
            PLAY_TICK_MS
        } else {
            IDLE_TICK_MS
        };
        std::time::Duration::from_millis(ms)
    }
    /// The rebindable wheel-zoom bindings plus the modifiers currently
    /// held, handed to the timeline widgets (overview, ruler, lanes, clip
    /// editors) so the same wheel gesture zooms everywhere.
    pub(super) fn wheel_zoom(&self) -> crate::shortcuts::WheelZoom {
        crate::shortcuts::wheel_zoom(&self.shortcuts, self.state.view.held_modifiers)
    }

    /// The rebindable envelope-point gesture of the audio editor's waveform.
    pub(super) fn envelope_gesture(&self) -> crate::shortcuts::EnvelopeGesture {
        crate::shortcuts::envelope_gesture(&self.shortcuts)
    }

    /// The rebindable clip-copy gestures, handed to the timeline lanes.
    pub(super) fn copy_gestures(&self) -> crate::shortcuts::CopyGestures {
        crate::shortcuts::copy_gestures(&self.shortcuts)
    }

    /// Binds `combo` to the action being captured, saves it and says so.
    pub(super) fn finish_shortcut_capture(
        &mut self,
        action: crate::shortcuts::ShortcutAction,
        combo: crate::shortcuts::KeyCombo,
    ) {
        let on_macos = cfg!(target_os = "macos");
        self.shortcuts.set_binding(action, vec![combo]);
        self.state.view.shortcut_capture = None;
        self.persist_ui_settings();
        let binding = self
            .shortcuts
            .combos_for(action)
            .iter()
            .map(|combo| combo.label(on_macos))
            .collect::<Vec<_>>()
            .join(" / ");
        self.state.status_text = format!("{} → {binding}", action.label());
    }

    /// A message the moment a MIDI event arrives, while a port is open: the
    /// keys are played then, not at the next tick (16 ms away at best).
    fn midi_wake_subscription(&self) -> Subscription<Message> {
        if self.midi_ports.open.is_empty() {
            return Subscription::none();
        }
        let events = iced::stream::channel(8, |mut output| async move {
            use iced::futures::SinkExt;
            // One wake waits at most: a burst of events is read by one poll.
            let (wake, mut woken) = tokio::sync::mpsc::channel::<()>(1);
            foniq_audio_io::midi_input::set_midi_wake(Some(std::sync::Arc::new(move || {
                let _ = wake.try_send(());
            })));
            while woken.recv().await.is_some() {
                if output.send(Message::MidiArrived).await.is_err() {
                    break;
                }
            }
            foniq_audio_io::midi_input::set_midi_wake(None);
        });
        Subscription::run_with_id("midi-wake", events)
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            iced::time::every(self.ui_tick_interval()).map(|_| Message::Tick),
            self.midi_wake_subscription(),
            local_watcher::subscription(self.state.browser.roots.clone()),
            iced::event::listen_with(|event, _status, _id| match event {
                iced::Event::Keyboard(event) => keyboard_input_message(event, _status),
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::View(ViewMsg::CursorMoved(position.x, position.y)))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
                    iced::mouse::Button::Left,
                )) => Some(Message::View(ViewMsg::MouseReleased)),
                iced::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                    Some(Message::GlobalWheelScrolled(delta))
                }
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
                    button @ (iced::mouse::Button::Left
                    | iced::mouse::Button::Right
                    | iced::mouse::Button::Middle),
                )) => Some(Message::GlobalPointerPressed(button)),
                iced::Event::Window(iced::window::Event::Resized(size)) => Some(Message::View(
                    ViewMsg::WindowResized(size.width, size.height),
                )),
                iced::Event::Window(iced::window::Event::Unfocused) => {
                    Some(Message::Perform(PerformMsg::WindowUnfocused))
                }
                iced::Event::Window(iced::window::Event::CloseRequested) => {
                    Some(Message::WindowCloseRequested)
                }
                iced::Event::Window(event) => desktop_drop::desktop_drop_message(&event),
                _ => None,
            }),
        ])
    }
}

#[cfg(test)]
mod browser_multi_drag_tests;
#[cfg(test)]
mod browser_places_tests;
#[cfg(test)]
mod browser_taggable_drag_tests;
#[cfg(test)]
mod browser_tags_tests;
#[cfg(test)]
mod clip_launch_options_tests;
mod clip_launcher;
#[cfg(test)]
mod clip_launcher_resume_tests;
mod clip_record;
#[cfg(test)]
mod quick_add_tests;
#[cfg(test)]
mod ui_tick_tests;
mod views_clip_launcher;
mod views_clip_launcher_new_track;
mod views_session;

#[cfg(test)]
mod clip_project_tests;

#[cfg(test)]
mod capture_then_play_tests;

#[cfg(test)]
mod clip_drag_undo_tests;

#[cfg(test)]
mod clip_drag_cancel_tests;
#[cfg(test)]
mod fade_drag_cancel_tests;

#[cfg(test)]
mod clip_shortcut_tests;
#[cfg(test)]
mod duplicate_shortcut_tests;

#[cfg(test)]
mod grid_shortcut_tests;

#[cfg(test)]
mod note_clip_insertion_tests;

#[cfg(test)]
mod compensation_persistence_tests;
#[cfg(test)]
mod gain_persistence_tests;

#[cfg(test)]
mod plugin_load_tests;
#[cfg(test)]
mod test_support;

pub(crate) mod plugin_load_requests;
mod plugin_loading;

mod sidechain_sync;

#[cfg(test)]
mod sidechain_sync_tests;

#[cfg(test)]
mod browser_preview_flow_tests;
#[cfg(test)]
mod browser_replay_tests;

#[cfg(test)]
mod compensation_bridge_tests;

#[cfg(test)]
mod compensation_live_timing_tests;

#[cfg(test)]
mod compensation_selection_tests;

#[cfg(test)]
mod undo_replay_routing_tests;

#[cfg(test)]
mod undo_content_swap_tests;

#[cfg(test)]
mod drag_cost_tests;

mod area_help;
mod audition_head;
#[cfg(test)]
mod automation_lane_resize_tests;
mod convert_to_midi;
mod cue_marker_views;
mod device_drag;
mod frozen_guard;
mod header_drag;
mod link;
mod live_midi;
mod midi_effect_devices;
mod midi_input;
pub(crate) mod midi_mapping;
pub(crate) mod midi_out;
mod midi_ports;
mod midi_recording;
mod modulator_devices;
mod perform_clips_adoption;
mod pitch_edit;
mod pitch_view;
mod rack_chains;
mod rack_drop;
mod scene_midi;
mod stem_export;
mod step_input;
mod track_freeze;

#[cfg(test)]
mod clip_insertion_tests;

#[cfg(test)]
mod auto_warp_undo_tests;
#[cfg(test)]
mod browser_regression_tests;
#[cfg(test)]
mod import_overwrite_tests;
#[cfg(test)]
mod musical_tools_tests;
#[cfg(test)]
mod signature_escape_tests;
#[cfg(test)]
mod take_audition_tests;
#[cfg(test)]
mod tempo_modulation_tests;

#[cfg(test)]
mod round_four_tests;

#[cfg(test)]
mod round_five_tests;
