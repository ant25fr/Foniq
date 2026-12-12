//! A Browser preview that does not wait for the whole file. The first
//! seconds are decoded at once and start playing; the whole file is decoded
//! beside them, and takes their place at the point the playback has reached.

use std::path::PathBuf;
use std::sync::Arc;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::track::MediaSourceRef;
use foniq_engine::commands::EngineCommand;

use crate::message::{AnalysedBrowserAudio, Message};
use crate::state::{AuditionHead, AuditionMode};

use super::tasks::{
    decode_head_for_preview_async, decode_local_for_preview_async, whole_at_engine_rate_async,
};
use super::*;

/// How much of the file is decoded to start on, then to go on with: the first
/// stage starts the sound at once, the next is there long before the first
/// runs out, and the whole file long before the next does. Each takes far
/// less than the one before lasts, even when it must be converted to the
/// engine's rate (about fifty times faster than playback).
const STAGE_SECONDS: [f64; 3] = [3.0, 30.0, 120.0];

impl App {
    /// The decoding of a file about to be auditioned: its first seconds, to
    /// start on, and the whole file beside them.
    pub(super) fn decode_for_audition(
        &mut self,
        source: MediaSourceRef,
        generation: u64,
        path: PathBuf,
    ) -> Task<Message> {
        let rate = self.state.transport.sample_rate;
        self.state.browser.audition_head = AuditionHead::Waiting(generation);
        let heads = STAGE_SECONDS.map(|seconds| {
            let source = source.clone();
            Task::perform(
                decode_head_for_preview_async(path.clone(), seconds, rate),
                move |result| Message::BrowserAuditionHeadReady {
                    source: source.clone(),
                    generation,
                    result,
                },
            )
        });
        let whole = Task::perform(decode_local_for_preview_async(path), move |result| {
            Message::LocalSamplePreviewReady(
                source.clone(),
                generation,
                result.map(|(audio, _name)| AnalysedBrowserAudio {
                    audio,
                    loop_fit: None,
                }),
            )
        });
        Task::batch(heads.into_iter().chain([whole]))
    }

    /// A stage of a file is decoded: the first to arrive plays now, a longer
    /// one goes under what plays, unless the whole file got there first or the
    /// request was stopped or replaced.
    pub(super) fn on_audition_head_ready(
        &mut self,
        generation: u64,
        result: Result<Arc<DecodedAudio>, String>,
    ) -> Task<Message> {
        // A stage that cannot be read is not said: the whole file will say
        // what is wrong with it. What makes a stage stale is the staging it
        // belongs to ending (a Stop, another sample, another voice started),
        // not a treatment being prepared beside it: that bumps the request
        // while the head still plays on.
        let (true, Ok(head)) = (self.state.browser.audition_enabled, result) else {
            return Task::none();
        };
        match self.state.browser.audition_head {
            AuditionHead::Waiting(waited) if waited == generation => {
                // A playhead left beyond this stage: it cannot start there.
                let beyond = self
                    .state
                    .browser
                    .audition_start_at
                    .is_some_and(|at| at >= head.num_frames() as u64);
                if !beyond {
                    self.start_browser_audition(head, AuditionMode::Raw);
                    self.state.browser.audition_head = AuditionHead::Playing(generation);
                }
            }
            AuditionHead::Playing(playing) if playing == generation => {
                let heard = self
                    .state
                    .browser
                    .audition_audio
                    .current()
                    .map_or(0, |audio| audio.num_frames());
                if self.state.browser.audition_playing && head.num_frames() > heard {
                    self.put_under_playing(head);
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// Decodes `source` ahead, so its preview starts from memory when the
    /// arrow keys get to it. One file at a time, and nothing that is already
    /// kept or that has no waveform to play.
    pub(super) fn prefetch_preview(&mut self, source: Option<MediaSourceRef>) -> Task<Message> {
        let browser = &self.state.browser;
        let Some(MediaSourceRef::LocalFile { path }) = source else {
            return Task::none();
        };
        if !browser.audition_enabled
            || browser.cached_preview(&path).is_some()
            || browser.prefetching.as_ref() == Some(&path)
            || crate::domains::browser::DragMedia::of(&MediaSourceRef::LocalFile {
                path: path.clone(),
            }) != crate::domains::browser::DragMedia::Audio
        {
            return Task::none();
        }
        self.state.browser.prefetching = Some(path.clone());
        let kept = path.clone();
        Task::perform(decode_local_for_preview_async(path), move |result| {
            Message::BrowserPreviewPrefetched {
                path: kept.clone(),
                result: result.map(|(audio, _name)| audio),
            }
        })
    }

    pub(super) fn on_preview_prefetched(
        &mut self,
        path: PathBuf,
        result: Result<Arc<DecodedAudio>, String>,
    ) {
        if self.state.browser.prefetching.as_ref() == Some(&path) {
            self.state.browser.prefetching = None;
        }
        // A file that cannot be decoded ahead says so when it is played.
        if let Ok(audio) = result {
            if self.state.browser.cached_preview(&path).is_none() {
                self.state.browser.remember_preview(
                    path,
                    AnalysedBrowserAudio {
                        audio,
                        loop_fit: None,
                    },
                );
            }
        }
    }

    /// The whole file of audition `generation` is decoded. When its head is
    /// playing, the whole file goes under it; otherwise nothing is playing
    /// yet and the caller starts it as it always did.
    pub(super) fn take_over_from_head(
        &mut self,
        generation: u64,
        whole: &Arc<DecodedAudio>,
    ) -> Option<Task<Message>> {
        let browser = &mut self.state.browser;
        if browser.audition_head != AuditionHead::Playing(generation) || !browser.audition_playing {
            browser.audition_head = AuditionHead::None;
            return None;
        }
        let rate = self.state.transport.sample_rate;
        if whole.sample_rate == rate {
            self.put_whole_under_head(Arc::clone(whole));
            return Some(Task::none());
        }
        // The whole file is converted to the engine's rate beside the head,
        // which goes on being taken over by the longer stages that are still
        // on their way: the head alone is over in seconds.
        let whole = Arc::clone(whole);
        Some(Task::perform(
            whole_at_engine_rate_async(whole, rate),
            move |result| Message::BrowserAuditionWholeReady { generation, result },
        ))
    }

    pub(super) fn on_audition_whole_ready(
        &mut self,
        generation: u64,
        result: Result<Arc<DecodedAudio>, String>,
    ) -> Task<Message> {
        let browser = &self.state.browser;
        let staged = browser.audition_head == AuditionHead::Playing(generation);
        if !staged && !browser.audition_request_is_current(generation) {
            return Task::none();
        }
        match result {
            Ok(whole) if staged && browser.audition_playing => self.put_whole_under_head(whole),
            // Another voice took the place of the staged one meanwhile.
            Ok(_) if browser.audition_playing => {}
            // What played ran out before the whole file was ready: the file
            // plays from its beginning rather than leaving silence.
            Ok(whole) => {
                self.state.browser.audition_head = AuditionHead::None;
                self.state.browser.audition_loading = false;
                self.start_browser_audition(whole, AuditionMode::Raw);
            }
            Err(error) => self.state.status_text = format!("Audition error: {error}"),
        }
        Task::none()
    }

    fn put_whole_under_head(&mut self, whole: Arc<DecodedAudio>) {
        self.state.browser.audition_head = AuditionHead::None;
        self.state.browser.audition_loading = false;
        self.put_under_playing(whole);
    }

    /// `longer` goes under the audition that plays, at the place it has reached.
    fn put_under_playing(&mut self, longer: Arc<DecodedAudio>) {
        self.state.browser.audition_audio.hand(Arc::clone(&longer));
        self.send_command(EngineCommand::ReplaceAuditionAudio { audio: longer });
    }
}

#[cfg(test)]
#[path = "audition_head_tests.rs"]
mod tests;
