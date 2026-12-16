//! Pointer and keyboard handling of the audio clip detail canvas.

use super::*;

impl AudioClipDetailWidget {
    pub(super) fn handle_event(
        &self,
        state: &mut AudioClipDetailState,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        match event {
            canvas::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(modifiers)) => {
                state.shift_held = modifiers.shift();
                state.alt_held = modifiers.alt();
                state.modifiers = modifiers;
                (canvas::event::Status::Ignored, None)
            }
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta })
                if cursor.is_over(bounds) =>
            {
                let width = bounds.width.max(1.0);
                let anchor_x = cursor
                    .position_in(bounds)
                    .map_or(width / 2.0, |position| position.x);
                let view = self.clip_view();
                let (_, dy) = crate::timeline_geometry::wheel_delta_pixels(delta);
                let zoom_bound = self.wheel_zoom.matches(dy > 0.0, cfg!(target_os = "macos"));
                let viewport = match wheel_intent(delta, state.shift_held || zoom_bound) {
                    WheelIntent::Zoom(factor) => view.zoomed(factor, anchor_x, width),
                    WheelIntent::ScrollTime(pixels) => view.scrolled(pixels, width),
                    // Down goes later, as along the timeline.
                    WheelIntent::Plain(pixels) => view.scrolled(-pixels, width),
                };
                (
                    canvas::event::Status::Captured,
                    Some(self.store_view(viewport)),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let Some(position) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                let source_frame = self.transient_source_from_x(position.x, &bounds);
                let transient_marker = self.hit_test_transient_marker(position, &bounds);
                let warp_marker = self.hit_test_warp_marker(position, &bounds);
                (
                    canvas::event::Status::Captured,
                    Some(Message::View(ViewMsg::ShowContextMenu {
                        x: crate::domains::view::AT_POINTER,
                        y: crate::domains::view::AT_POINTER,
                        target: ContextMenuTarget::AudioClipDetail {
                            location: self.location,
                            track_id: self.track_id,
                            clip_id: self.clip_id,
                            source_frame,
                            timeline_frame: self.timeline_frame_at_source(source_frame),
                            transient_marker,
                            warp_marker,
                        },
                    })),
                )
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(position) = cursor.position_in(bounds) else {
                    return (canvas::event::Status::Ignored, None);
                };
                if let Some((drag, message)) = self.grab_scrollbar(position, &bounds) {
                    state.double_click.clear();
                    state.drag = Some(AudioMarkerDrag::Scrollbar(drag));
                    return (canvas::event::Status::Captured, message);
                }
                let envelope_gesture = self.envelope_gesture.matching(
                    mouse::Button::Left,
                    state.modifiers,
                    cfg!(target_os = "macos"),
                );
                if let Some(message) =
                    self.press_envelope(&mut state.envelope, position, &bounds, envelope_gesture)
                {
                    state.double_click.clear();
                    return (canvas::event::Status::Captured, message);
                }
                if let Some(drag) = self.grab_stretch_marker(position, &bounds) {
                    state.double_click.clear();
                    state.drag = Some(AudioMarkerDrag::Stretch(drag));
                    return (canvas::event::Status::Captured, None);
                }
                if let Some(source_frame) = self.hit_test_warp_marker(position, &bounds) {
                    let current_timeline_frame = self
                        .warp_markers
                        .interior()
                        .iter()
                        .find(|marker| marker.source_frame() == source_frame)
                        .map(|marker| marker.timeline_frame())
                        .unwrap_or_default();
                    state.double_click.clear();
                    state.drag = Some(AudioMarkerDrag::Warp {
                        source_frame,
                        current_timeline_frame,
                        undo_gesture: UndoGestureId::new(),
                    });
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::Arrangement(ArrangementMsg::SelectWarpMarker {
                            track_id: self.track_id,
                            clip_id: self.clip_id,
                            source_frame: Some(source_frame),
                        })),
                    );
                }
                if let Some(source_frame) = self.hit_test_transient_marker(position, &bounds) {
                    let double = state.double_click.press(
                        Instant::now(),
                        position,
                        DOUBLE_CLICK_WINDOW,
                        Some(8.0),
                    );
                    if double {
                        state.double_click.clear();
                        state.drag = None;
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::Arrangement(ArrangementMsg::AddWarpMarker {
                                track_id: self.track_id,
                                clip_id: self.clip_id,
                                source_frame,
                                timeline_frame: self.timeline_frame_at_source(source_frame),
                            })),
                        );
                    }
                    let undo_gesture = UndoGestureId::new();
                    state.drag = Some(if Self::is_transient_handle(position) {
                        AudioMarkerDrag::TransientWarp {
                            source_frame,
                            current_timeline_frame: self.timeline_frame_at_source(source_frame),
                            undo_gesture,
                        }
                    } else {
                        AudioMarkerDrag::Transient {
                            current_source_frame: source_frame,
                            undo_gesture,
                        }
                    });
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::Arrangement(
                            ArrangementMsg::SelectTransientMarker {
                                track_id: self.track_id,
                                clip_id: self.clip_id,
                                source_frame: Some(source_frame),
                            },
                        )),
                    );
                }
                if position.y >= AUDIO_RULER_HEIGHT && self.pitch_shows_notes() {
                    let double = state.double_click.press(
                        Instant::now(),
                        position,
                        DOUBLE_CLICK_WINDOW,
                        Some(8.0),
                    );
                    match self.grab_pitch_note(position, &bounds, state.shift_held, double) {
                        Some(PitchGrab::Hold(drag)) => {
                            state.drag = Some(AudioMarkerDrag::Pitch(drag));
                            return (canvas::event::Status::Captured, None);
                        }
                        Some(PitchGrab::Straighten(note)) => {
                            state.double_click.clear();
                            return (
                                canvas::event::Status::Captured,
                                Some(self.pitch_edit(note, crate::state::PitchEdit::Straighten)),
                            );
                        }
                        Some(PitchGrab::Snap(note)) => {
                            state.double_click.clear();
                            state.drag = None;
                            return (
                                canvas::event::Status::Captured,
                                Some(self.pitch_edit(note, crate::state::PitchEdit::Snap)),
                            );
                        }
                        None => {}
                    }
                }
                if position.y >= AUDIO_RULER_HEIGHT {
                    let double = state.double_click.press(
                        Instant::now(),
                        position,
                        DOUBLE_CLICK_WINDOW,
                        Some(8.0),
                    );
                    if double {
                        state.double_click.clear();
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::Arrangement(ArrangementMsg::AddTransientMarker {
                                track_id: self.track_id,
                                clip_id: self.clip_id,
                                source_frame: self.transient_source_from_x(position.x, &bounds),
                            })),
                        );
                    }
                    return (
                        canvas::event::Status::Captured,
                        Some(Message::Arrangement(
                            ArrangementMsg::SelectTransientMarker {
                                track_id: self.track_id,
                                clip_id: self.clip_id,
                                source_frame: None,
                            },
                        )),
                    );
                }
                state.drag = if self.hit_test_start_marker(position, &bounds) {
                    Some(AudioMarkerDrag::Start(UndoGestureId::new()))
                } else if let Some(marker) = self.hit_test_loop_marker(position, &bounds) {
                    Some(AudioMarkerDrag::Loop(LoopDrag::begin(
                        marker,
                        self.loop_start.saturating_sub(self.first_frame()) as f64,
                        self.loop_end.saturating_sub(self.first_frame()) as f64,
                        (self.x_to_frame(position.x, &bounds, state.alt_held) - self.first_frame())
                            as f64,
                    )))
                } else {
                    Some(AudioMarkerDrag::Ruler(RulerZoom::begin(
                        self.clip_view(),
                        position,
                        bounds.width.max(1.0),
                    )))
                };
                let pin = self
                    .clip_view()
                    .pin(bounds.width.max(1.0))
                    .map(|viewport| self.store_view(viewport));
                (canvas::event::Status::Captured, pin)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) if state.envelope.dragging() => {
                let message =
                    LocalDrag::unclamped()
                        .position(cursor, bounds)
                        .and_then(|position| {
                            self.drag_envelope(&mut state.envelope, position, &bounds)
                        });
                (canvas::event::Status::Captured, message)
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.envelope.take_drag() =>
            {
                (canvas::event::Status::Captured, None)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let Some(drag) = state.drag else {
                    return (canvas::event::Status::Ignored, None);
                };
                let Some(position) = LocalDrag::unclamped().position(cursor, bounds) else {
                    return (canvas::event::Status::Captured, None);
                };
                let message = match drag {
                    AudioMarkerDrag::Stretch(drag) => {
                        state.drag = Some(AudioMarkerDrag::Stretch(self.drag_stretch_marker(
                            drag,
                            position.x,
                            &bounds,
                            state.alt_held,
                        )));
                        None
                    }
                    AudioMarkerDrag::Ruler(zoom) => {
                        let viewport = zoom.drag_to(position, bounds.width.max(1.0));
                        Some(self.store_view(viewport))
                    }
                    AudioMarkerDrag::Scrollbar(drag) => {
                        Some(self.drag_scrollbar(drag, position.x, &bounds))
                    }
                    AudioMarkerDrag::Pitch(drag) => {
                        state.drag = Some(AudioMarkerDrag::Pitch(
                            self.drag_pitch_note(drag, position.y),
                        ));
                        None
                    }
                    AudioMarkerDrag::Start(undo_gesture) => {
                        let start_marker =
                            self.start_marker_from_x(position.x, &bounds, state.alt_held);
                        (start_marker != self.start_marker).then(|| {
                            Message::Arrangement(ArrangementMsg::SetClipStartMarker {
                                track_id: self.track_id,
                                clip_id: self.clip_id,
                                start_marker,
                            })
                            .in_undo_gesture(undo_gesture)
                        })
                    }
                    AudioMarkerDrag::Loop(drag) => {
                        let max = self.loop_content_end.saturating_sub(self.first_frame());
                        let pointer = (self.x_to_frame(position.x, &bounds, state.alt_held)
                            - self.first_frame())
                        .min(max);
                        let min_length = self.minimum_loop_frames(&bounds, state.alt_held).min(max);
                        let (loop_start, loop_end) =
                            drag.resolve(pointer as f64, min_length as f64, max as f64);
                        let loop_start = self.first_frame() + loop_start.round() as u64;
                        let loop_end = self.first_frame() + loop_end.round() as u64;
                        ((loop_start, loop_end) != (self.loop_start, self.loop_end)).then(|| {
                            Message::Arrangement(ArrangementMsg::SetClipLoopRegion {
                                track_id: self.track_id,
                                clip_id: self.clip_id,
                                loop_start,
                                loop_end,
                            })
                            .in_undo_gesture(drag.undo_gesture())
                        })
                    }
                    AudioMarkerDrag::Transient {
                        current_source_frame,
                        undo_gesture,
                    } => {
                        state.double_click.clear();
                        let to = self.transient_source_from_x(position.x, &bounds);
                        if to == current_source_frame {
                            None
                        } else {
                            state.drag = Some(AudioMarkerDrag::Transient {
                                current_source_frame: to,
                                undo_gesture,
                            });
                            Some(
                                Message::Arrangement(ArrangementMsg::MoveTransientMarker {
                                    track_id: self.track_id,
                                    clip_id: self.clip_id,
                                    from: current_source_frame,
                                    to,
                                })
                                .in_undo_gesture(undo_gesture),
                            )
                        }
                    }
                    AudioMarkerDrag::TransientWarp {
                        source_frame,
                        current_timeline_frame,
                        undo_gesture,
                    } => {
                        state.double_click.clear();
                        let timeline_frame = self.x_to_window_frame(position.x, &bounds, false);
                        if timeline_frame == current_timeline_frame {
                            None
                        } else {
                            state.drag = Some(AudioMarkerDrag::Warp {
                                source_frame,
                                current_timeline_frame: timeline_frame,
                                undo_gesture,
                            });
                            Some(
                                Message::Arrangement(ArrangementMsg::AddWarpMarker {
                                    track_id: self.track_id,
                                    clip_id: self.clip_id,
                                    source_frame,
                                    timeline_frame,
                                })
                                .in_undo_gesture(undo_gesture),
                            )
                        }
                    }
                    AudioMarkerDrag::Warp {
                        source_frame,
                        current_timeline_frame,
                        undo_gesture,
                    } => {
                        let timeline_frame = self.x_to_window_frame(position.x, &bounds, false);
                        if timeline_frame == current_timeline_frame {
                            None
                        } else {
                            state.drag = Some(AudioMarkerDrag::Warp {
                                source_frame,
                                current_timeline_frame: timeline_frame,
                                undo_gesture,
                            });
                            // The domain can refuse the Add this drag started
                            // with (collision, window edge): retry it instead
                            // of moving a marker that was never created, so
                            // the drag lives once the pointer reaches a free
                            // spot.
                            let edit = if self
                                .warp_markers
                                .interior()
                                .iter()
                                .any(|marker| marker.source_frame() == source_frame)
                            {
                                ArrangementMsg::MoveWarpMarker {
                                    track_id: self.track_id,
                                    clip_id: self.clip_id,
                                    source_frame,
                                    timeline_frame,
                                }
                            } else {
                                ArrangementMsg::AddWarpMarker {
                                    track_id: self.track_id,
                                    clip_id: self.clip_id,
                                    source_frame,
                                    timeline_frame,
                                }
                            };
                            Some(Message::Arrangement(edit).in_undo_gesture(undo_gesture))
                        }
                    }
                };
                (canvas::event::Status::Captured, message)
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.is_some() =>
            {
                let message = match state.drag.take() {
                    Some(AudioMarkerDrag::Stretch(drag)) => self.stretch_marker_message(drag),
                    Some(AudioMarkerDrag::Pitch(drag)) => self.drop_pitch_note(drag),
                    _ => None,
                };
                (canvas::event::Status::Captured, message)
            }
            // Escape lets go of the stretch marker without stretching.
            canvas::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                ..
            }) if matches!(state.drag, Some(AudioMarkerDrag::Stretch(_))) => {
                state.drag = None;
                (canvas::event::Status::Captured, None)
            }
            _ => (canvas::event::Status::Ignored, None),
        }
    }
}
