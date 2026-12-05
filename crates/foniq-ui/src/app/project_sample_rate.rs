//! Reloading the open project when the device's sample rate changes.
//!
//! Audio clips count their frames at the project's sample rate and their
//! audio must match the engine's, so a switch reloads the project through
//! the same conversion opening one uses. Instruments and effects are made
//! for one rate too: the engine silences a device activated at another rate
//! (a plugin, the Delay, the Exciter...), so a project holding devices is
//! reloaded as well, which makes them again at the new rate.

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
        self.rebuild_from_loaded_project(converted.loaded);
        self.state.project.current_path = converted.path;
        self.state.project.dirty = false;
        if converted.dirty {
            self.mark_project_dirty();
        }
        self.state.status_text = format!("Converted project to {sample_rate} Hz");
    }
}

/// Any instrument or effect, on a track or on the master.
fn holds_devices(project: &Project) -> bool {
    project
        .tracks
        .iter()
        .chain(project.master.as_ref())
        .any(|track| {
            !track.effects.is_empty()
                || track.instrument.is_some()
                || track.native_instrument.is_some()
                || track.plugin_instrument.is_some()
        })
}
