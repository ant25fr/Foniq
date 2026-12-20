//! One audio callback: the commands, the clocks, the render and the meters.

use super::*;

impl AudioEngine {
    pub fn process_block(&mut self, block: AudioProcessBlock<'_>) {
        let AudioProcessBlock {
            output,
            channels,
            live_input,
            mut track_output_capture,
        } = block;
        self.block_started = std::time::Instant::now();
        self.hardware_frame_base = 0;
        self.compensation_callback_heard_start = self.heard_capture_position();
        self.flush_processing_errors();
        self.resync_clip_events();
        // A musical boundary due at this block start owns the same timestamp
        // as commands drained below. Publish the recording start first so a
        // first pad strike at the boundary cannot reach consumers while the
        // take still appears armed.
        self.apply_clip_record_boundary(self.performance_position);

        // Ahead of the commands, which start the Clips due at this block's start.
        let block_frames = output.len().checked_div(channels).unwrap_or(0) as u64;
        self.apply_due_scene_change(self.performance_position.saturating_add(block_frames));

        // ---- 1. Drain commands ------------------------------------------
        self.drain_commands();
        // The keys that came during the last block are taken: the driver's
        // thread places the next ones from this block's start.
        self.live_clock
            .stamp(self.block_started, block_frames as usize, self.sample_rate);
        if !self.transport.is_playing() {
            self.arrange_loop_pass = 0;
        }
        self.release_routed_notes_after_stop();
        self.rendered_callback_frames = 0;
        self.begin_device_reconfiguration();
        self.validate_compensation();

        let frames = output.len().checked_div(channels).unwrap_or(0);

        // ---- 2. Zero output buffer --------------------------------------
        output.iter_mut().for_each(|s| *s = 0.0);
        if let Some(capture) = track_output_capture.as_mut() {
            capture.samples.fill(0.0);
        }

        self.sequence_midi_audition(frames);
        // A count-in holds the transport for the head of this block, or all
        // of it: instruments and monitored input sound meanwhile.
        let counted = self.claim_count_in(frames);
        let held = counted.map_or(0, |counted| counted.frames);
        if held == 0 {
            self.process_multitrack(
                output,
                frames,
                channels,
                live_input,
                track_output_capture.as_mut(),
            );
        } else {
            let split = held * channels;
            let (mut head, mut tail) =
                render_paths::split_track_output_capture(track_output_capture.as_mut(), split);
            self.render_idle_instruments(
                &mut output[..split],
                held,
                channels,
                self.performance_position,
                live_input.map(|input| input.slice(0, held, channels)),
                head.as_mut(),
            );
            if held < frames {
                self.process_multitrack(
                    &mut output[split..],
                    frames - held,
                    channels,
                    live_input.map(|input| input.slice(held, frames - held, channels)),
                    tail.as_mut(),
                );
            }
        }

        self.hardware_frame_base = held as u32;
        self.emit_hardware_notes();
        self.hardware_frame_base = 0;
        self.validate_compensation();
        let project_muted = self.project_processing_muted();
        if project_muted {
            output.fill(0.0);
            if let Some(capture) = track_output_capture.as_mut() {
                capture.samples.fill(0.0);
            }
        }
        self.apply_compensation_transition(output, channels, project_muted);
        self.flush_processing_errors();
        if self
            .loudness
            .process(output, channels, self.transport.is_playing())
        {
            let _ = self
                .event_tx
                .push(EngineEvent::Loudness(self.loudness.reading()));
        }

        // ---- 4.5 Audition Bus (post-master, outside project graph) ------
        self.audition.process(
            output,
            frames,
            channels,
            &self.transport,
            self.sample_rate,
            &mut self.event_tx,
        );
        self.audition
            .midi
            .render_preview_voice(output, frames, channels, self.audition.gain);

        // After the audition bus, before the transport moves on.
        let moving = frames - held;
        let advance = self.tempo_advance.take().unwrap_or(moving as u64);
        if let Some(counted) = counted {
            self.mix_count_in(output, channels, counted);
        }
        self.mix_metronome(&mut output[held * channels..], moving, channels, advance);

        // ---- 5. Advance transport and send events -----------------------
        let was_playing = self.transport.is_playing();
        let pos_before = self.transport.position();
        let performance_before = self.performance_position;
        let performing = self.clock_domain == ClockDomain::Perform;
        let new_pos = if performing {
            self.transport.position()
        } else {
            self.transport.advance(advance)
        };
        if was_playing && !performing && !self.transport.is_playing() {
            self.present_natural_playback_stop_after(self.mix_latency());
        }
        self.performance_position = if was_playing {
            if performing {
                self.performance_position.saturating_add(frames as u64)
            } else {
                new_pos
            }
        } else {
            self.performance_position.saturating_add(frames as u64)
        };

        // Clock, transport messages and time code for what just played.
        let (start_position, moved) = if performing {
            (performance_before, moving as u64)
        } else {
            (pos_before, advance)
        };
        self.emit_midi_sync(midi_out_blocks::SyncSpan {
            playing: was_playing,
            start_position,
            advance: moved,
            frames: moving as u32,
            offset: held as u32,
        });

        // Discontinuous jump NOT already handled by the loop-boundary
        // split (auto-stop at project end, loop region moved behind
        // the playhead): kill sounding notes, otherwise they hang
        // forever because the note schedulers only reason about
        // adjacent positions. When the split ran, notes started
        // after the wrap are legitimately sounding and must survive.
        if was_playing
            && !performing
            && !self.split_wrap_handled
            && new_pos != pos_before.saturating_add(advance)
        {
            for track in &mut self.tracks {
                track.flush_notes();
            }
        }
        self.split_wrap_handled = false;

        // Position event.
        let audible = (self.routing.compensation.output_latency > 0)
            .then(|| {
                self.routing
                    .presentation
                    .audible()
                    .map(|position| (position, true))
                    .or_else(|| {
                        self.routing
                            .presentation_start
                            .map(|position| (position, false))
                    })
            })
            .flatten();
        let audible_arrange = audible.map_or(new_pos, |(position, advanced)| {
            position
                .arrange
                .saturating_add(u64::from(advanced && !performing))
        });
        let audible_arrange = if was_playing {
            audible_arrange
        } else {
            audible_arrange.min(new_pos)
        };
        let _ = self
            .event_tx
            .push(EngineEvent::PlaybackPosition(audible_arrange));
        if performing {
            let _ = self.event_tx.push(EngineEvent::PerformancePosition(
                audible.map_or(self.performance_position, |(position, advanced)| {
                    position.perform.saturating_add(u64::from(advanced))
                }),
            ));
        }

        self.output_position = self.output_position.saturating_add(frames as u64);
        self.rendered_callback_frames = 0;
        self.flush_presentation();
        self.continue_capture_replay();
        self.flush_presentation();
        self.publish_effect_meters(frames);

        // Master metering event.
        let meters = metering::calculate_meters(output, channels);
        let _ = self.event_tx.push(EngineEvent::Metering(MeteringEvent {
            peak_l: meters.peak_l,
            peak_r: meters.peak_r,
            rms_l: meters.rms_l,
            rms_r: meters.rms_r,
        }));
    }
}
