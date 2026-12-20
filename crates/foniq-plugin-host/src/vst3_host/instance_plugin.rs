//! The PluginInstance trait implementation of a VST3 plugin.

use super::*;

impl PluginInstance for Vst3PluginInstance {
    fn set_audio_context(&mut self, context: foniq_core::audio_context::DeviceAudioContext) {
        if context.sample_rate as f64 != self.sample_rate {
            self.processing_failed = true;
            self.configuration_failed = true;
        }
        self.sleep.transport(context.playing);
        self.audio_context = Some(context);
    }

    fn processing_failure_is_local(&self) -> bool {
        self.active && self.processing_failed && !self.configuration_failed
    }

    fn processing_recovery_requested(&self) -> bool {
        self.active
            && self.processing_failed
            && !self.configuration_failed
            && self.recovery_attempts < crate::instance::MAX_PROCESSING_RECOVERIES
    }

    fn reconfiguration_requested(&self) -> bool {
        self.processing_recovery_requested()
            || self
                .component_handler
                .as_ref()
                .is_some_and(|handler| handler.requested())
    }

    fn stop_for_reconfiguration(&mut self) {
        self.stop_processing();
    }

    fn reconfigure_on_main_thread(&mut self) -> Result<(), String> {
        if self.main_thread != std::thread::current().id() {
            return Err(format!("{} requires its owning main thread", self.name));
        }
        if self.processing {
            return Err(format!("{} is still processing", self.name));
        }
        if let Some(handler) = &self.component_handler {
            handler.clear();
        }
        let _preparation = self
            .component_handler
            .as_ref()
            .map(|handler| handler.preparing());
        if self.processing_recovery_requested() {
            self.recovery_attempts += 1;
        }
        self.deactivate();
        self.latency_samples = 0;
        self.rebuild_ports()?;
        if !self.activate() {
            return Err(format!("{} failed to reactivate", self.name));
        }
        Ok(())
    }

    fn activation_sample_rate(&self) -> Option<u32> {
        Some(self.sample_rate as u32)
    }
    fn processing_configuration_valid(&self) -> bool {
        self.active && !self.processing_failed
    }
    fn latency_samples(&self) -> u32 {
        self.latency_samples
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn save_state(&mut self) -> Option<Vec<u8>> {
        // SAFETY: `self.component` and `self.controller` are the live objects of this instance,
        // used on the thread that owns it.
        unsafe { crate::state::vst3_component_get_state(self.component) }
    }

    fn load_state(&mut self, data: &[u8]) -> bool {
        self.sleep.wake();
        // SAFETY: `self.component` and `self.controller` are the live objects of this instance,
        // used on the thread that owns it.
        unsafe { crate::state::vst3_set_state(self.component, self.controller, data) }
    }

    fn param_count(&self) -> usize {
        self.param_descriptors.len()
    }

    fn param_descriptors_vec(&self) -> Vec<ParamDescriptor> {
        self.param_descriptors.clone()
    }

    fn set_param(&mut self, index: usize, value: f32) -> bool {
        self.queue_param(index, value.clamp(0.0, 1.0) as f64)
    }

    fn get_param(&self, index: usize) -> f32 {
        self.param_values.get(index).copied().unwrap_or(0.0)
    }

    fn external_inputs(&self) -> &[foniq_core::routing::ExternalInputDescriptor] {
        &self.external_inputs
    }
    fn process_audio(&mut self, buffer: &mut [f32], channels: usize) {
        self.process_with_inputs(buffer, channels, &[]);
    }
    fn process_with_inputs(
        &mut self,
        buffer: &mut [f32],
        channels: usize,
        inputs: &[foniq_core::routing::ExternalInputBlock<'_>],
    ) {
        self.note_output.clear();
        if !self.active || self.processor.is_null() {
            buffer.fill(0.0);
            return;
        }
        if !self.processing_configuration_valid() {
            self.processing_failed = true;
            buffer.fill(0.0);
            return;
        }
        if !self.processing {
            type SetProcessingFn = unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32;
            // SAFETY: reads the vtable pointer of a live, non-null COM object this instance
            // owns a reference to.
            let proc_vtbl = unsafe { vtbl(self.processor) };
            // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
            let set_processing: SetProcessingFn = unsafe { std::mem::transmute(*proc_vtbl.add(8)) };
            // SAFETY: the call goes through the vtable of the live component or processor this
            // instance owns, on the thread that owns it, with arguments valid for the call.
            let result = unsafe { set_processing(self.processor, 1) };
            if result != 0 {
                self.processing_error = Some("VST3 setProcessing(true) failed");
                self.processing_failed = true;
                buffer.fill(0.0);
                return;
            }
            self.processing = true;
        }

        let frames = buffer.len() / channels.max(1);
        if frames == 0 || frames > self.max_frames {
            return;
        }

        // A plugin long without anything to do is left alone until it hears
        // something or is changed.
        self.take_editor_edits();
        for event in &self.note_events {
            self.sleep.key(event.pitch, event.on);
        }
        let nothing_in = self.note_events.is_empty()
            && (!self.is_instrument || self.sleep.instrument_idle())
            && silent(buffer)
            && inputs
                .iter()
                .all(|input| !input.connected || silent(input.samples));
        if self.sleep.rests(nothing_in)
            && !crate::vst3_host::editors::is_open(self.controller as usize)
        {
            buffer.fill(0.0);
            return;
        }

        crate::audio_ports::prepare_process_ports(
            &mut self.input_ports,
            &mut self.output_ports,
            buffer,
            channels,
            inputs,
            frames,
        );
        self.live_queues.clear();
        for (slot, value) in self.pending_expressions.iter_mut().enumerate() {
            if let (Some(id), Some(value)) = (self.expression_params[slot], value.take()) {
                self.live_queues.push(LiveParamQueue {
                    vtbl: &LIVE_PARAM_QUEUE_VTBL,
                    id,
                    value,
                });
            }
        }
        for (id, value) in self.pending_params.drain(..) {
            if let Some(&index) = self.param_index.get(&id) {
                self.pending_slots[index] = NOT_PENDING;
            }
            self.live_queues.push(LiveParamQueue {
                vtbl: &LIVE_PARAM_QUEUE_VTBL,
                id,
                value,
            });
        }
        let live_queues = &self.live_queues;
        let live_changes = LiveParamChanges {
            vtbl: &LIVE_PARAM_CHANGES_VTBL,
            queues: live_queues.as_ptr(),
            len: live_queues.len(),
        };
        // VST3 requires chronological input. At one offset the queue order
        // stands: EngineTrack queues a release before a retrigger, and a key
        // tapped within one block is pressed before it is let go.
        foniq_core::note_output::sort_by_frame(&mut self.note_events);
        let mut live_events = LiveEventList::new(&self.note_events);
        let mut note_output = crate::vst3_host::note_output::Vst3NoteOutput::new(
            &mut self.note_output,
            frames as u32,
        );

        let mut transport = self.audio_context.map(crate::process_context::vst3);
        let mut process_data = ProcessDataRaw {
            process_mode: 0,
            symbolic_sample_size: 0,
            num_samples: frames as i32,
            num_inputs: self.input_buses.len() as i32,
            num_outputs: self.output_buses.len() as i32,
            inputs: self.input_buses.as_mut_ptr(),
            outputs: self.output_buses.as_mut_ptr(),
            input_parameter_changes: if live_queues.is_empty() {
                param_changes_stub()
            } else {
                &live_changes as *const LiveParamChanges as *mut std::ffi::c_void
            },
            output_parameter_changes: param_changes_stub(),
            input_events: live_events.as_raw_mut(),
            output_events: note_output.as_raw_mut(),
            process_context: transport
                .as_mut()
                .map_or(std::ptr::null_mut(), |transport| {
                    (transport as *mut vst3::Steinberg::Vst::ProcessContext).cast()
                }),
        };

        // IAudioProcessor::process - vtable layout:
        //   FUnknown[0..2], then IAudioProcessor methods
        //   [3] setBusArrangements
        //   [4] getBusArrangement
        //   [5] canProcessSampleSize
        //   [6] getLatencySamples
        //   [7] setupProcessing
        //   [8] setProcessing
        //   [9] process
        type ProcessFn =
            unsafe extern "system" fn(*mut std::ffi::c_void, *mut ProcessDataRaw) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this instance owns a
        // reference to.
        let proc_vtbl = unsafe { vtbl(self.processor) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let process: ProcessFn = unsafe { std::mem::transmute(*proc_vtbl.add(9)) };
        // SAFETY: the call goes through the vtable of the live component or processor this
        // instance owns, on the thread that owns it, with arguments valid for the call.
        let hr = unsafe { process(self.processor, &mut process_data) };

        if hr == 0 {
            crate::audio_ports::copy_process_output(&self.output_ports, buffer, channels, frames);
            let nothing_out = silent(buffer) && self.note_output.notes().is_empty();
            self.sleep.note(nothing_in, nothing_out, frames);
        } else {
            if !self.processing_failed {
                self.processing_error = Some("VST3 process returned failure");
            }
            self.processing_failed = true;
            buffer.fill(0.0);
            self.note_output.clear();
        }
        self.note_events.clear();
    }

    fn note_on(&mut self, pitch: u8, velocity: u8) {
        foniq_core::note_output::queue_note(
            &mut self.note_events,
            foniq_core::note_output::BlockNote::on(0, pitch, velocity),
        );
    }

    fn note_off(&mut self, pitch: u8) {
        foniq_core::note_output::queue_note(
            &mut self.note_events,
            foniq_core::note_output::BlockNote::off(0, pitch),
        );
    }

    fn note_on_at(&mut self, pitch: u8, velocity: u8, frame_offset: u32) {
        foniq_core::note_output::queue_note(
            &mut self.note_events,
            foniq_core::note_output::BlockNote::on(frame_offset, pitch, velocity),
        );
    }

    fn note_off_at(&mut self, pitch: u8, frame_offset: u32) {
        foniq_core::note_output::queue_note(
            &mut self.note_events,
            foniq_core::note_output::BlockNote::off(frame_offset, pitch),
        );
    }

    fn note_output(&self) -> Option<&foniq_core::note_output::NoteOutput> {
        Some(&self.note_output)
    }

    fn expression(&mut self, expression: foniq_core::midi_expression::MidiExpression) {
        let slot = expression.slot();
        if self.expression_params[slot].is_some() {
            self.pending_expressions[slot] = Some(expression.normalized());
            self.sleep.wake();
        }
    }

    fn reset(&mut self) {
        self.note_events.clear();
        // VST3 exposes the processing boundary instead of a separate reset
        // entry point. The next render starts processing on this same thread.
        self.stop_processing();
        self.sleep.release_keys();
        self.sleep.wake();
    }

    fn is_instrument(&self) -> bool {
        self.is_instrument
    }

    fn prepare(&mut self, sample_rate: f64, max_buffer_size: u32) {
        if self.active || self.processing {
            if sample_rate != self.sample_rate || max_buffer_size != self.max_frames as u32 {
                self.processing_failed = true;
                self.configuration_failed = true;
            }
            return;
        }
        self.sample_rate = sample_rate;
        if !self.processor.is_null() {
            let mut setup = ProcessSetupRaw {
                process_mode: 0,
                symbolic_sample_size: 0,
                max_samples_per_block: max_buffer_size as i32,
                sample_rate,
            };
            // IAudioProcessor::setupProcessing - vtable [7]
            type SetupProcessingFn =
                unsafe extern "system" fn(*mut std::ffi::c_void, *mut ProcessSetupRaw) -> i32;
            // SAFETY: reads the vtable pointer of a live, non-null COM object this instance
            // owns a reference to.
            let proc_vtbl = unsafe { vtbl(self.processor) };
            let setup_processing: SetupProcessingFn =
                // SAFETY: this slot of the interface's vtable has this signature by the VST3
                // ABI.
                unsafe { std::mem::transmute(*proc_vtbl.add(7)) };
            // SAFETY: the call goes through the vtable of the live component or processor this
            // instance owns, on the thread that owns it, with arguments valid for the call.
            let hr = unsafe { setup_processing(self.processor, &mut setup) };
            if hr != 0 {
                eprintln!("foniq: {}: setupProcessing failed (hr={hr})", self.name);
            }
        }
    }

    fn activate(&mut self) -> bool {
        // The loader already activates, and a plugin may abort when it is
        // activated twice: a second call restarts it, which also reads its
        // latency again.
        if self.active {
            self.deactivate();
        }
        if self.component.is_null() {
            return false;
        }
        type SetActiveFn = unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this instance owns a
        // reference to.
        let comp_vtbl = unsafe { vtbl(self.component) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let set_active: SetActiveFn = unsafe { std::mem::transmute(*comp_vtbl.add(11)) };
        let _preparation = self
            .component_handler
            .as_ref()
            .map(|handler| handler.preparing());
        // SAFETY: the call goes through the vtable of the live component or processor this
        // instance owns, on the thread that owns it, with arguments valid for the call.
        let hr = unsafe { set_active(self.component, 1) };
        if hr != 0 {
            eprintln!("foniq: {}: setActive(1) failed (hr={hr})", self.name);
        }
        if hr == 0 {
            self.active = true;
            self.processing_failed = false;
            self.configuration_failed = false;
            // SAFETY: `self.processor` is the live IAudioProcessor of this instance; these only
            // read its latency and tail through the vtable.
            self.latency_samples = unsafe { crate::vst3_host::latency::query(self.processor) };
            // SAFETY: `self.processor` is the live IAudioProcessor of this instance; these only
            // read its latency and tail through the vtable.
            let tail = unsafe { crate::vst3_host::latency::tail(self.processor) };
            self.sleep
                .prepare(self.sample_rate, tail, self.latency_samples);
            true
        } else {
            self.latency_samples = 0;
            false
        }
    }

    fn take_processing_error(&mut self) -> Option<&'static str> {
        self.processing_error.take()
    }

    fn stop_processing(&mut self) {
        // VST3 permits this exclusive boundary on UI or audio after the last process call.

        if self.processor.is_null() || !self.processing {
            return;
        }
        type SetProcessingFn = unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this instance owns a
        // reference to.
        let proc_vtbl = unsafe { vtbl(self.processor) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let set_processing: SetProcessingFn = unsafe { std::mem::transmute(*proc_vtbl.add(8)) };
        // SAFETY: the call goes through the vtable of the live component or processor this
        // instance owns, on the thread that owns it, with arguments valid for the call.
        unsafe { set_processing(self.processor, 0) };
        self.processing = false;
    }

    fn deactivate(&mut self) {
        if !self.active {
            return;
        }
        self.stop_processing();
        if !self.component.is_null() {
            type SetActiveFn = unsafe extern "system" fn(*mut std::ffi::c_void, i32) -> i32;
            // SAFETY: reads the vtable pointer of a live, non-null COM object this instance
            // owns a reference to.
            let comp_vtbl = unsafe { vtbl(self.component) };
            // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
            let set_active: SetActiveFn = unsafe { std::mem::transmute(*comp_vtbl.add(11)) };
            // SAFETY: the call goes through the vtable of the live component or processor this
            // instance owns, on the thread that owns it, with arguments valid for the call.
            unsafe { set_active(self.component, 0) };
        }
        self.active = false;
    }
}
