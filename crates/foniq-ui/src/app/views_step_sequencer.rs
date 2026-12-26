//! The detail panel's Step Sequencer tab.

use iced::widget::{button, canvas, center, column, pick_list, row, text};
use iced::{Color, Element, Length};

use foniq_core::id::{ClipId, TrackId};
use foniq_core::midi::pitch_name;

use crate::domains::piano_roll::steps::{
    step_count, step_span, StepLane, StepMsg, StepRate, MOST_STEPS, PAGE_STEPS,
};
use crate::domains::piano_roll::PianoRollMsg;
use crate::message::Message;
use crate::state::{UiNoteClip, Workspace};
use crate::theme as th;
use crate::widgets::control_style;
use crate::widgets::help::help;
use crate::widgets::step_sequencer::StepGrid;

use super::*;

const STEP_COUNTS: [usize; 5] = [8, 16, 32, 64, MOST_STEPS];

fn steps_msg(msg: StepMsg) -> Message {
    Message::PianoRoll(PianoRollMsg::Steps(msg))
}

fn note_message<'a>(message: &'a str) -> Element<'a, Message> {
    center(text(message).size(12).color(th::text_dim()))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

impl App {
    pub(super) fn view_step_sequencer(
        &self,
        track_id: TrackId,
        track_color: Color,
    ) -> Element<'_, Message> {
        let midi = self
            .state
            .find_track(track_id)
            .is_some_and(|track| track.kind.is_midi());
        if !midi {
            return note_message("The step sequencer writes notes: select a MIDI track");
        }
        let Some(clip) = self.step_sequencer_clip(track_id) else {
            // Perform's launcher makes its clips in its own cells.
            if self.state.view.workspace == Workspace::Perform
                && !self.state.perform.has_selected_timeline()
            {
                return note_message("Select a MIDI clip to write its steps");
            }
            return center(
                column![
                    text("Select a MIDI clip to write its steps")
                        .size(12)
                        .color(th::text_dim()),
                    button(text("Create step clip").size(11))
                        .on_press(Message::PianoRoll(PianoRollMsg::AddNoteClipToTrack(
                            track_id
                        )))
                        .padding([4, 10])
                        .style(control_style::style(Some(th::accent()))),
                ]
                .spacing(8)
                .align_x(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        };

        let state = self.state.piano_roll.steps;
        let span = step_span(clip);
        let step = state.rate.beats();
        let rows = self.step_rows(track_id, clip);
        let row_shown = state
            .row
            .filter(|row| rows.iter().any(|(pitch, _)| pitch == row))
            // The lowest row, the kick of a kit, until one is chosen.
            .or_else(|| rows.last().map(|(pitch, _)| *pitch));
        let playhead = clip
            .content_beat_at(self.detail_playhead_beats())
            .unwrap_or(-1.0);
        let grid = StepGrid {
            track_id,
            clip_id: clip.id,
            rows,
            notes: clip.notes.clone(),
            span: span.clone(),
            step,
            bar_beats: self
                .state
                .transport
                .meter
                .bar_length_at(clip.position_beats),
            page: state.page,
            lane: state.lane,
            row: row_shown,
            playhead,
            color: track_color,
            rows_below: state.rows_below,
        };

        column![
            self.step_toolbar(track_id, clip.id, clip, step_count(&span, step)),
            canvas(grid).width(Length::Fill).height(Length::Fill),
        ]
        .spacing(6)
        .height(Length::Fill)
        .into()
    }

    /// The rows from the top: a drum track's loaded pads, else an octave of the
    /// clip's scale; with any pitch the clip already plays, so none is hidden.
    pub(super) fn step_rows(&self, track_id: TrackId, clip: &UiNoteClip) -> Vec<(u8, String)> {
        let labels = self.drum_pad_labels(track_id);
        let mut rows: Vec<(u8, String)> = if labels.is_empty() {
            let base = self.state.piano_roll.steps.base_pitch;
            let scale = clip.scale.or(self.state.project_tracks.key);
            (base..base.saturating_add(12).min(128))
                .filter(|&pitch| scale.is_none_or(|scale| scale.snap(pitch) == pitch))
                .map(|pitch| (pitch, pitch_name(pitch)))
                .collect()
        } else {
            // A rack holds 64 pads, most of them empty once a kit is in:
            // only those with a sound, or the first bank of an empty rack.
            let loaded = self.state.find_track(track_id).map(|track| {
                track
                    .drum_rack_pads
                    .iter()
                    .map(|pad| pad.source.is_some() || pad.audio.is_some() || pad.name.is_some())
                    .collect::<Vec<_>>()
            });
            let loaded = loaded
                .filter(|_| {
                    self.state
                        .find_track(track_id)
                        .is_some_and(crate::domains::sampler::is_native_drum_rack)
                })
                .unwrap_or_default();
            let analog = loaded.is_empty();
            let empty = !loaded.contains(&true);
            (foniq_core::track::DRUM_RACK_BASE_NOTE..)
                .zip(&labels)
                .enumerate()
                .filter(|&(index, _)| {
                    analog
                        || loaded.get(index) == Some(&true)
                        || empty && index < foniq_core::track::DRUM_RACK_BANK_SIZE
                })
                .map(|(_, (pitch, label))| (pitch, label.clone()))
                .collect()
        };
        for note in &clip.notes {
            if !rows.iter().any(|(pitch, _)| *pitch == note.pitch) {
                let label = foniq_core::track::drum_rack_pad_index(note.pitch)
                    .and_then(|index| labels.get(index).cloned())
                    .unwrap_or_else(|| pitch_name(note.pitch));
                rows.push((note.pitch, label));
            }
        }
        rows.sort_by_key(|row| std::cmp::Reverse(row.0));
        rows
    }

    fn step_toolbar(
        &self,
        track_id: TrackId,
        clip_id: ClipId,
        clip: &UiNoteClip,
        total: usize,
    ) -> Element<'_, Message> {
        let state = self.state.piano_roll.steps;
        let step = state.rate.beats();
        let label = |content: &'static str| text(content).size(10).color(th::text_dim());
        let rate = pick_list(StepRate::ALL, Some(state.rate), |rate| {
            steps_msg(StepMsg::SetRate(rate))
        })
        .text_size(11)
        .padding([2, 8])
        .style(control_style::list(th::accent()));
        let rate = help(rate, "The time one step lasts");
        let mut bar = row![label("Step:"), rate]
            .spacing(6)
            .align_y(iced::Alignment::Center);

        // The number of steps is the loop's length.
        if clip.loop_enabled {
            let start = clip.loop_start_beats;
            let count = pick_list(
                STEP_COUNTS,
                STEP_COUNTS.into_iter().find(|&count| count == total),
                move |count| {
                    Message::PianoRoll(PianoRollMsg::SetStepLoopEnd {
                        track_id,
                        clip_id,
                        loop_end_beats: start + count as f64 * step,
                    })
                },
            )
            .placeholder(total.to_string())
            .text_size(11)
            .padding([2, 8])
            .style(control_style::list(th::accent()));
            bar = bar.push(label("Steps:")).push(help(
                count,
                "The number of steps: the clip's loop takes that length",
            ));
        }

        let lanes = StepLane::ALL
            .into_iter()
            .map(|lane| crate::widgets::segment_group::Choice {
                label: lane.label(),
                shortcut: None,
                selected: state.lane == lane,
                on_press: steps_msg(StepMsg::ShowLane(lane)),
            });
        bar = bar.push(help(
            crate::widgets::segment_group::compact_switch(lanes),
            "What the lane under the steps draws for the selected row; drag in it to set it",
        ));

        let small = |content: &'static str, message: Option<Message>| {
            button(text(content).size(11))
                .on_press_maybe(message)
                .padding([2, 8])
                .style(control_style::style(None))
        };
        if self.drum_pad_labels(track_id).is_empty() {
            bar = bar
                .push(small("Octave -", Some(steps_msg(StepMsg::OctaveDown))))
                .push(small("Octave +", Some(steps_msg(StepMsg::OctaveUp))));
        }
        if total > PAGE_STEPS {
            let pages = total.div_ceil(PAGE_STEPS);
            let page = state.page.min(pages - 1);
            bar = bar
                .push(small(
                    "<",
                    (page > 0).then(|| steps_msg(StepMsg::ShowPage(page - 1))),
                ))
                .push(label("Page"))
                .push(text(format!("{}/{pages}", page + 1)).size(10))
                .push(small(
                    ">",
                    (page + 1 < pages).then(|| steps_msg(StepMsg::ShowPage(page + 1))),
                ));
        }
        bar.wrap().into()
    }
}
