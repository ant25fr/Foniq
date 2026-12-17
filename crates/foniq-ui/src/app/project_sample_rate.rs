//! Reloading the open project when the device's sample rate changes.
//!
//! Audio clips count their frames at the project's sample rate and their
//! audio must match the engine's, so a switch reloads the project through
//! the same conversion opening one uses. Instruments and effects are made
//! for one rate too: the engine silences a device activated at another rate
//! (a plugin, the Delay, the Exciter...), so a project holding devices is
//! reloaded as well, which makes them again at the new rate.

use foniq_engine::commands::EngineCommand;
use foniq_project::Project;
use iced::Task;

use super::tasks::{convert_project_sample_rate_async, SampleRateConversion};
use super::App;
use crate::message::{ConvertedProject, Message};

impl App {
    pub(super) fn sample_rate_conversion(
        &self,
        at_previous_rate: Project,
    ) -> Option<SampleRateConversion> {
        let sample_rate = self.state.transport.sample_rate;
        let rebuilt = at_previous_rate.holds_audio() || holds_devices(&at_previous_rate);
        (at_previous_rate.sample_rate != sample_rate && rebuilt).then(|| SampleRateConversion {
            project: at_previous_rate,
            path: self.state.project.current_path.clone(),
            dirty: self.state.project.dirty,
            sample_rate,
        })
    }

    pub(super) fn convert_project_sample_rate(
        &mut self,
        at_previous_rate: Project,
    ) -> Task<Message> {
        let Some(conversion) = self.sample_rate_conversion(at_previous_rate) else {
            return Task::none();
        };
        self.converting_document = Some(self.save_runtime.project_revision().0);
        self.state.status_text = format!("Converting project to {} Hz...", conversion.sample_rate);
        Task::perform(convert_project_sample_rate_async(conversion), |converted| {
            Message::ProjectSampleRateConverted(Box::new(converted))
        })
    }

    pub(super) fn finish_sample_rate_conversion(&mut self, converted: ConvertedProject) {
        let sample_rate = converted.loaded.project.sample_rate;
        // A later switch has its own conversion on the way.
        if sample_rate != self.state.transport.sample_rate {
            return;
        }
        // Another project has taken this one's place since.
        let document = self.save_runtime.project_revision().0;
        if self
            .converting_document
            .is_some_and(|asked| asked != document)
        {
            return;
        }
        // The same project on another device: its loop is not in the file.
        let transport = &self.state.transport;
        let (looping, start, end) = (
            transport.loop_enabled,
            transport.loop_start_beats,
            transport.loop_end_beats,
        );
        self.rebuild_from_loaded_project(converted.loaded);
        self.restore_arrangement_loop(looping, start, end);
        self.state.project.current_path = converted.path;
        self.state.project.dirty = false;
        if converted.dirty {
            self.mark_project_dirty();
        }
        self.state.status_text = format!("Converted project to {sample_rate} Hz");
    }
}

impl App {
    fn restore_arrangement_loop(&mut self, looping: bool, start: f64, end: f64) {
        self.state.transport.loop_enabled = looping;
        self.state.transport.loop_start_beats = start;
        self.state.transport.loop_end_beats = end;
        let start = self.state.transport.beats_to_samples(start);
        let end = self.state.transport.beats_to_samples(end);
        self.send_command(EngineCommand::SetArrangementLoopRegion { start, end });
        self.send_command(EngineCommand::SetArrangementLoop(looping));
    }
}

/// Any instrument or effect, on a track or on the master.
fn holds_devices(project: &Project) -> bool {
    project
        .tracks
        .iter()
        .chain(&project.buses)
        .chain(project.master.as_ref())
        .any(|track| {
            !track.effects.is_empty()
                || track.instrument.is_some()
                || track.native_instrument.is_some()
                || track.plugin_instrument.is_some()
        })
}

#[cfg(test)]
mod loop_tests {
    use super::*;

    #[test]
    fn a_conversion_of_a_project_since_left_is_dropped() {
        let mut app = super::super::test_support::app();
        let _ = app.update(Message::Arrangement(
            crate::domains::arrangement::ArrangementMsg::AddTrack,
        ));
        let mut project = app.project_for_save();
        project.sample_rate = app.state.transport.sample_rate;
        app.converting_document = Some(app.save_runtime.project_revision().0);
        app.reset_to_new_project();
        let tracks = app.state.project_tracks.tracks.len();

        app.finish_sample_rate_conversion(ConvertedProject {
            loaded: crate::message::ProjectLoadResult {
                path: "old.foniq".into(),
                project,
                clips: Vec::new(),
                unresolved_clips: Vec::new(),
                sampler_samples: Vec::new(),
                sampler_zones: Vec::new(),
                drum_rack_pad_samples: Vec::new(),
                warnings: Vec::new(),
            },
            path: Some("old.foniq".into()),
            dirty: false,
        });

        assert_eq!(app.state.project_tracks.tracks.len(), tracks);
        assert_ne!(app.state.project.current_path, Some("old.foniq".into()));
    }

    #[test]
    fn a_change_of_device_rate_keeps_the_arrangement_loop() {
        let mut app = super::super::test_support::app();
        app.state.transport.loop_enabled = true;
        app.state.transport.loop_start_beats = 8.0;
        app.state.transport.loop_end_beats = 16.0;
        app.state.transport.sample_rate = 96_000;
        let mut project = app.project_for_save();
        project.sample_rate = 96_000;
        app.finish_sample_rate_conversion(ConvertedProject {
            loaded: crate::message::ProjectLoadResult {
                path: "rate.foniq".into(),
                project,
                clips: Vec::new(),
                unresolved_clips: Vec::new(),
                sampler_samples: Vec::new(),
                sampler_zones: Vec::new(),
                drum_rack_pad_samples: Vec::new(),
                warnings: Vec::new(),
            },
            path: None,
            dirty: false,
        });
        assert!(app.state.transport.loop_enabled);
        assert_eq!(app.state.transport.loop_start_beats, 8.0);
        assert_eq!(app.state.transport.loop_end_beats, 16.0);
    }
}
