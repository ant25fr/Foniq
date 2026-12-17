//! Native VST3 instance lifecycle and process calls.

use std::path::Path;

use super::abi::*;
use foniq_core::effect::ParamDescriptor;

use crate::instance::PluginInstance;

/// A loaded VST3 plugin instance.
///
/// Uses raw vtable calls for COM interop since the `vst3` crate's trait methods
/// require smart pointers. This is standard FFI practice for plugin hosts.
pub struct Vst3PluginInstance {
    name: String,
    is_instrument: bool,
    _lib: super::module::Vst3Module,
    /// Raw COM pointer to IComponent (also IPluginBase)
    component: *mut std::ffi::c_void,
    /// Raw COM pointer to IAudioProcessor
    processor: *mut std::ffi::c_void,
    /// Raw COM pointer to IEditController. For single-component
    /// plugins (DPF) this is the component itself; for dual-component
    /// plugins (JUCE) it is a separate object created from the factory.
    controller: *mut std::ffi::c_void,
    /// True when `controller` is a separate object that we created and
    /// initialized, and therefore must terminate on drop.
    controller_is_separate: bool,
    component_handler: Option<super::component_handler::ComponentHandler>,
    param_descriptors: Vec<ParamDescriptor>,
    param_values: Vec<f32>,
    /// VST3 ParamIDs, index-aligned with the descriptors.
    param_ids: Vec<u32>,
    /// (id, normalized value) queued for the next process block, at most one
    /// entry per parameter.
    pending_params: Vec<(u32, f64)>,
    /// Each parameter's position in `pending_params`, or `NOT_PENDING`.
    pending_slots: Vec<usize>,
    param_index: std::collections::HashMap<u32, usize>,
    /// Changes made in the plugin's own editor, bound for the processor.
    editor_edits: Option<super::component_handler::EditorEdits>,
    input_ports: Vec<(String, crate::audio_ports::AudioPort)>,
    output_ports: Vec<(String, crate::audio_ports::AudioPort)>,
    input_buses: Vec<AudioBusBuffersRaw>,
    output_buses: Vec<AudioBusBuffersRaw>,
    external_inputs: Vec<foniq_core::routing::ExternalInputDescriptor>,
    max_frames: usize,
    live_queues: Vec<LiveParamQueue>,
    /// The parameters the plugin maps the pitch wheel, the modulation wheel
    /// and aftertouch to (`IMidiMapping`), by `MidiExpression::slot`, and
    /// the latest value of each not yet sent.
    expression_params: [Option<u32>; 3],
    pending_expressions: [Option<f64>; 3],
    processing_error: Option<&'static str>,
    processing_failed: bool,
    configuration_failed: bool,
    recovery_attempts: u8,
    note_events: Vec<foniq_core::note_output::BlockNote>,
    note_output: foniq_core::note_output::NoteOutput,
    sample_rate: f64,
    latency_samples: u32,
    audio_context: Option<foniq_core::audio_context::DeviceAudioContext>,
    sleep: super::sleep::Sleep,
    main_thread: std::thread::ThreadId,
    active: bool,
    processing: bool,
    /// Ended first in `Drop`, so raw pointers held elsewhere can be refused.
    life: crate::PluginLife,
}

// SAFETY: the instance is created and used by one owner at a time (the engine moves it between
// threads but never shares it), and its COM pointers are only called from that owner.
unsafe impl Send for Vst3PluginInstance {}

/// Output of [`Vst3PluginInstance::load_partial`]: a dlopen'd module
/// with no plugin code executed yet.
pub struct PartialVst3Plugin {
    path: std::path::PathBuf,
    lib: libloading::Library,
    class_uid: String,
    is_instrument: bool,
}

impl Vst3PluginInstance {
    fn rebuild_ports(&mut self) -> Result<(), String> {
        type GetBusCount = unsafe extern "system" fn(*mut std::ffi::c_void, i32, i32) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let count: GetBusCount = unsafe { std::mem::transmute(*vtbl(self.component).add(7)) };
        type ActivateBus =
            unsafe extern "system" fn(*mut std::ffi::c_void, i32, i32, i32, u8) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let activate: ActivateBus = unsafe { std::mem::transmute(*vtbl(self.component).add(10)) };
        for direction in [0, 1] {
            // SAFETY: `self.component` is live, and `count` is its `getBusCount` from the
            // vtable slot read above.
            for index in 0..unsafe { count(self.component, 1, direction) } {
                // Event output is optional for the host, as in initial loading.
                // SAFETY: `activate` is the component's `activateBus` from the vtable slot read
                // above; `self.component` is live.
                unsafe { activate(self.component, 1, direction, index, 1) };
            }
        }
        // SAFETY: `self.component` is the live component created at load; `query` only reads
        // its bus info through the vtable and owns nothing.
        self.input_ports = unsafe {
            super::audio_ports::query(
                self.component,
                0,
                count(self.component, 0, 0),
                self.max_frames,
            )
        }?;
        // SAFETY: `self.component` is the live component created at load; `query` only reads
        // its bus info through the vtable and owns nothing.
        self.output_ports = unsafe {
            super::audio_ports::query(
                self.component,
                1,
                count(self.component, 0, 1),
                self.max_frames,
            )
        }?;
        self.external_inputs = crate::audio_ports::descriptors(&self.input_ports);
        let buses = |ports: &mut Vec<(String, crate::audio_ports::AudioPort)>| {
            ports
                .iter_mut()
                .map(|(_, port)| AudioBusBuffersRaw {
                    num_channels: port.channels as i32,
                    silence_flags: 0,
                    channel_buffers32: port.pointers.as_mut_ptr(),
                })
                .collect()
        };
        self.input_buses = buses(&mut self.input_ports);
        self.output_buses = buses(&mut self.output_ports);
        Ok(())
    }

    /// The flag that ends when this instance drops.
    pub fn life(&self) -> crate::PluginLife {
        self.life.clone()
    }

    /// Return the raw IComponent COM pointer (for GUI handle extraction).
    pub fn component_ptr(&self) -> *mut std::ffi::c_void {
        self.component
    }

    /// Raw IEditController pointer resolved at load time, or null when
    /// the plugin exposed none (GUI unavailable).
    pub fn controller_ptr(&self) -> *mut std::ffi::c_void {
        self.controller
    }

    /// Extract a GUI handle (IEditController) from this instance.
    /// Must be called on the main thread before wrapping for the audio thread.
    pub fn extract_gui_handle(&self) -> Option<crate::gui::Vst3GuiHandle> {
        // SAFETY: `self.controller` is the live IEditController resolved at load, or null
        // (which `new` accepts); `new` takes its own reference.
        unsafe { crate::gui::Vst3GuiHandle::new(self.controller) }
    }

    /// Load and instantiate a VST3 plugin by its class ID from a `.vst3` bundle.
    ///
    /// Everything after the dlopen runs plugin code that may pin
    /// itself to the calling thread (JUCE creates its MessageManager
    /// on the instantiating thread); call this on the UI thread, or
    /// use [`Self::load_partial`] + [`Self::init_on_main_thread`].
    pub fn load(
        path: &Path,
        class_uid: &str,
        is_instrument: bool,
        sample_rate: f64,
        max_buffer_size: u32,
    ) -> Result<Self, String> {
        let partial = Self::load_partial(path, class_uid, is_instrument)?;
        Self::init_on_main_thread(partial, sample_rate, max_buffer_size)
    }

    /// Phase 1: locate and dlopen the module. Safe on a background
    /// thread; runs no VST3 API calls (mirrors the CLAP two-phase
    /// load that exists for JUCE MessageManager thread affinity).
    pub fn load_partial(
        path: &Path,
        class_uid: &str,
        is_instrument: bool,
    ) -> Result<PartialVst3Plugin, String> {
        let module_path = super::scanner::find_vst3_module(path)?;
        // SAFETY: loading a plugin bundle runs its initialisers; the user asked for this
        // plugin, and the path was resolved by `find_vst3_module`.
        let lib = unsafe {
            libloading::Library::new(&module_path)
                .map_err(|e| format!("Failed to load VST3 module: {e}"))?
        };
        Ok(PartialVst3Plugin {
            path: path.to_path_buf(),
            lib,
            class_uid: class_uid.to_string(),
            is_instrument,
        })
    }

    /// Phase 2: run module init, factory, instantiation, and
    /// activation. MUST run on the UI thread: JUCE plugins bind their
    /// MessageManager to this thread, and the GUI plus teardown must
    /// happen on the same one.
    pub fn init_on_main_thread(
        partial: PartialVst3Plugin,
        sample_rate: f64,
        max_buffer_size: u32,
    ) -> Result<Self, String> {
        Self::init_on_main_thread_with_state(partial, sample_rate, max_buffer_size, None, false)
    }

    /// Restores state while inactive so ports and latency describe the first activation.
    pub fn init_on_main_thread_with_state(
        partial: PartialVst3Plugin,
        sample_rate: f64,
        max_buffer_size: u32,
        saved_state: Option<&[u8]>,
        strict_state_restore: bool,
    ) -> Result<Self, String> {
        let PartialVst3Plugin {
            path,
            lib,
            class_uid,
            is_instrument,
        } = partial;
        let class_uid = class_uid.as_str();
        let lib = super::module::Vst3Module::init(lib, &path)?;

        type GetFactoryFn = unsafe extern "system" fn() -> *mut std::ffi::c_void;

        // SAFETY: `GetPluginFactory` is the entry point every VST3 module exports, with this
        // signature in the VST3 ABI; the symbol stays valid while `lib` is loaded.
        let get_factory: libloading::Symbol<'_, GetFactoryFn> = unsafe {
            lib.get(b"GetPluginFactory\0")
                .map_err(|e| format!("No GetPluginFactory: {e}"))?
        };

        // SAFETY: the entry point takes no argument and returns the module's factory, or null
        // (checked just below).
        let factory_ptr = unsafe { get_factory() };
        if factory_ptr.is_null() {
            return Err("GetPluginFactory returned null".into());
        }

        // Give the factory our IHostApplication (IPluginFactory3).
        // DPF-based plugins fall back to this context when initialize
        // received none; best effort, older factories lack it.
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe {
            type QueryInterfaceFn = unsafe extern "system" fn(
                *mut std::ffi::c_void,
                *const u8,
                *mut *mut std::ffi::c_void,
            ) -> i32;
            let qi: QueryInterfaceFn =
                std::mem::transmute(**(factory_ptr as *const *const *const std::ffi::c_void));
            let mut f3: *mut std::ffi::c_void = std::ptr::null_mut();
            if qi(
                factory_ptr,
                super::host_context::IPLUGINFACTORY3_IID.as_ptr(),
                &mut f3,
            ) == 0
                && !f3.is_null()
            {
                type SetHostContextFn =
                    unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> i32;
                let f3_vtbl = vtbl(f3);
                let set_host_context: SetHostContextFn = std::mem::transmute(*f3_vtbl.add(9));
                set_host_context(f3, super::host_context::host_application());
                type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
                let release: ReleaseFn = std::mem::transmute(*f3_vtbl.add(2));
                release(f3);
            }
        }

        let cid_bytes = parse_uid(class_uid)?;

        // IPluginFactory::createInstance(cid, iid, &mut obj)
        // vtable offset: [6]
        type CreateInstanceFn = unsafe extern "system" fn(
            *mut std::ffi::c_void,
            *const u8,
            *const u8,
            *mut *mut std::ffi::c_void,
        ) -> i32;

        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let factory_vtbl = unsafe { vtbl(factory_ptr) };
        let create_instance: CreateInstanceFn =
            // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
            unsafe { std::mem::transmute(*factory_vtbl.add(6)) };

        let mut component: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let hr = unsafe {
            create_instance(
                factory_ptr,
                cid_bytes.as_ptr(),
                ICOMPONENT_IID.as_ptr(),
                &mut component,
            )
        };
        if hr != 0 || component.is_null() {
            return Err(format!("Failed to create VST3 component (hr={hr})"));
        }

        // IPluginBase::initialize(context) - vtable offset: [3] (after FUnknown[0..2])
        type InitializeFn =
            unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let comp_vtbl = unsafe { vtbl(component) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let initialize: InitializeFn = unsafe { std::mem::transmute(*comp_vtbl.add(3)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let hr = unsafe { initialize(component, super::host_context::host_application()) };
        if hr != 0 {
            return Err(format!("Component initialize failed (hr={hr})"));
        }

        // FUnknown::queryInterface(iid, &mut obj) - vtable offset: [0]
        type QueryInterfaceFn = unsafe extern "system" fn(
            *mut std::ffi::c_void,
            *const u8,
            *mut *mut std::ffi::c_void,
        ) -> i32;
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let query_interface: QueryInterfaceFn = unsafe { std::mem::transmute(*comp_vtbl.add(0)) };

        let mut processor: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr =
            // SAFETY: the call goes through the vtable of a live COM object this code owns a
            // reference to, on the thread that created it, with arguments valid for the call.
            unsafe { query_interface(component, IAUDIOPROCESSOR_IID.as_ptr(), &mut processor) };
        if hr != 0 || processor.is_null() {
            // Clean up: terminate and release the component before returning,
            // otherwise dropping `lib` unloads the DSO while the COM object
            // is still alive, causing a segfault.
            type TerminateFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
            // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
            let terminate: TerminateFn = unsafe { std::mem::transmute(*comp_vtbl.add(4)) };
            // SAFETY: the call goes through the vtable of a live COM object this code owns a
            // reference to, on the thread that created it, with arguments valid for the call.
            unsafe { terminate(component) };

            type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
            // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
            let release: ReleaseFn = unsafe { std::mem::transmute(*comp_vtbl.add(2)) };
            // SAFETY: the call goes through the vtable of a live COM object this code owns a
            // reference to, on the thread that created it, with arguments valid for the call.
            unsafe { release(component) };

            return Err("Component does not implement IAudioProcessor".into());
        }

        // Resolve the edit controller while the factory is still alive.
        // Single-component plugins (DPF: Dragonfly, Surge) expose it on
        // the component; dual-component plugins (JUCE: ZL, Vital) hand
        // out a separate class id that must be instantiated from the
        // factory, initialized, and connected to the component.
        let mut controller: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut controller_is_separate = false;
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let hr = unsafe {
            query_interface(
                component,
                crate::gui::IEDIT_CONTROLLER_IID.as_ptr(),
                &mut controller,
            )
        };
        if hr != 0 || controller.is_null() {
            controller = std::ptr::null_mut();
            // IComponent::getControllerClassId(&mut TUID) - vtable [5]
            type GetControllerClassIdFn =
                unsafe extern "system" fn(*mut std::ffi::c_void, *mut u8) -> i32;
            let get_ctrl_cid: GetControllerClassIdFn =
                // SAFETY: this slot of the interface's vtable has this signature by the VST3
                // ABI.
                unsafe { std::mem::transmute(*comp_vtbl.add(5)) };
            let mut ctrl_cid = [0u8; 16];
            // SAFETY: the call goes through the vtable of a live COM object this code owns a
            // reference to, on the thread that created it, with arguments valid for the call.
            if unsafe { get_ctrl_cid(component, ctrl_cid.as_mut_ptr()) } == 0 {
                // SAFETY: the call goes through the vtable of a live COM object this code owns
                // a reference to, on the thread that created it, with arguments valid for the
                // call.
                let hr = unsafe {
                    create_instance(
                        factory_ptr,
                        ctrl_cid.as_ptr(),
                        crate::gui::IEDIT_CONTROLLER_IID.as_ptr(),
                        &mut controller,
                    )
                };
                if hr == 0 && !controller.is_null() {
                    // SAFETY: reads the vtable pointer of a live, non-null COM object this code
                    // owns a reference to.
                    let ctrl_vtbl = unsafe { vtbl(controller) };
                    // SAFETY: this slot of the interface's vtable has this signature by the
                    // VST3 ABI.
                    let ctrl_init: InitializeFn = unsafe { std::mem::transmute(*ctrl_vtbl.add(3)) };
                    // SAFETY: the call goes through the vtable of a live COM object this code
                    // owns a reference to, on the thread that created it, with arguments valid
                    // for the call.
                    if unsafe { ctrl_init(controller, std::ptr::null_mut()) } == 0 {
                        controller_is_separate = true;
                        // SAFETY: both pointers are live objects of this instance, initialised
                        // just above.
                        unsafe { connect_component_and_controller(component, controller) };
                        // TODO: sync state (component getState ->
                        // controller setComponentState) once we have an
                        // IBStream implementation.
                    } else {
                        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
                        // SAFETY: this slot of the interface's vtable has this signature by the
                        // VST3 ABI.
                        let release: ReleaseFn = unsafe { std::mem::transmute(*ctrl_vtbl.add(2)) };
                        // SAFETY: the call goes through the vtable of a live COM object this
                        // code owns a reference to, on the thread that created it, with
                        // arguments valid for the call.
                        unsafe { release(controller) };
                        controller = std::ptr::null_mut();
                    }
                } else {
                    controller = std::ptr::null_mut();
                }
            }
        }

        // Get name
        let name = get_class_name_raw(factory_ptr, &cid_bytes);
        if controller.is_null() {
            eprintln!("foniq: no IEditController for {name}: plugin GUI unavailable");
        }

        // SAFETY: `factory_ptr` is the live factory of the loaded module and `cid_bytes` a
        // 16-byte class id.
        let generator = unsafe { super::scanner::subcategories(factory_ptr, &cid_bytes) }
            .is_some_and(|all| all.split('|').any(|one| one.trim() == "Generator"));

        // Release factory
        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let release: ReleaseFn = unsafe { std::mem::transmute(*factory_vtbl.add(2)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe { release(factory_ptr) };

        let mut instance = Self {
            name,
            is_instrument,
            _lib: lib,
            component,
            processor,
            controller,
            controller_is_separate,
            component_handler: None,
            param_descriptors: Vec::new(),
            param_values: Vec::new(),
            param_ids: Vec::new(),
            pending_params: Vec::with_capacity(2048),
            pending_slots: Vec::new(),
            param_index: std::collections::HashMap::new(),
            editor_edits: None,
            input_ports: Vec::new(),
            output_ports: Vec::new(),
            input_buses: Vec::new(),
            output_buses: Vec::new(),
            external_inputs: Vec::new(),
            max_frames: max_buffer_size as usize,
            live_queues: Vec::with_capacity(2048 + 3),
            expression_params: [None; 3],
            pending_expressions: [None; 3],
            processing_error: None,
            processing_failed: false,
            configuration_failed: false,
            recovery_attempts: 0,
            note_events: Vec::with_capacity(2048),
            note_output: foniq_core::note_output::NoteOutput::default(),
            sample_rate,
            latency_samples: 0,
            audio_context: None,
            sleep: Default::default(),
            main_thread: std::thread::current().id(),
            active: false,
            processing: false,
            life: crate::PluginLife::new(),
        };

        if generator {
            instance.sleep.never_sleeps();
        }

        if let Some(state) = saved_state {
            if !instance.load_state(state) {
                if strict_state_restore {
                    return Err(format!("{} rejected its saved state", instance.name));
                }
                eprintln!("foniq: {} rejected saved state", instance.name);
            }
        }
        instance.rebuild_ports()?;

        // Enumerate parameters from the edit controller (VST3 params
        // are always normalized 0..1).
        if !instance.controller.is_null() {
            let (descriptors, values, ids) = query_vst3_params(instance.controller);
            instance.param_descriptors = descriptors;
            instance.param_values = values;
            instance.param_ids = ids;
        }
        let count = instance.param_ids.len();
        instance.pending_slots = vec![NOT_PENDING; count];
        instance.param_index = instance
            .param_ids
            .iter()
            .enumerate()
            .map(|(index, id)| (*id, index))
            .collect();
        instance.pending_params.reserve(count.saturating_sub(2048));
        instance.live_queues.reserve(count.saturating_sub(2048));
        if !instance.controller.is_null() {
            // SAFETY: `instance.controller` was just checked non-null and is the live
            // IEditController of this instance.
            instance.expression_params = unsafe { midi_mapped_params(instance.controller) };
        }

        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let (handler, edits) = unsafe {
            super::component_handler::ComponentHandler::install(
                controller,
                instance.param_ids.clone(),
            )
        };
        instance.component_handler = Some(handler);
        instance.editor_edits = Some(edits);
        let _preparation = instance
            .component_handler
            .as_ref()
            .map(|handler| handler.preparing());
        instance.prepare(sample_rate, max_buffer_size);
        if !instance.activate() {
            return Err(format!("{} failed activation", instance.name));
        }

        Ok(instance)
    }
}

fn get_class_name_raw(factory: *mut std::ffi::c_void, target_cid: &[u8; 16]) -> String {
    // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
    // reference to.
    let factory_vtbl = unsafe { vtbl(factory) };

    type CountClassesFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
    // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
    let count_classes: CountClassesFn = unsafe { std::mem::transmute(*factory_vtbl.add(4)) };
    // SAFETY: the call goes through the vtable of a live COM object this code owns a reference
    // to, on the thread that created it, with arguments valid for the call.
    let count = unsafe { count_classes(factory) } as usize;

    type GetClassInfoFn = unsafe extern "system" fn(
        *mut std::ffi::c_void,
        i32,
        *mut super::scanner::PClassInfoRaw,
    ) -> i32;
    // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
    let get_class_info: GetClassInfoFn = unsafe { std::mem::transmute(*factory_vtbl.add(5)) };

    for i in 0..count {
        let mut info = super::scanner::PClassInfoRaw::zeroed();
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        let hr = unsafe { get_class_info(factory, i as i32, &mut info) };
        if hr == 0 && info.cid == *target_cid {
            let bytes: Vec<u8> = info.name.iter().take_while(|&&b| b != 0).copied().collect();
            return String::from_utf8_lossy(&bytes).to_string();
        }
    }
    "Unknown".to_string()
}

fn parse_uid(uid_str: &str) -> Result<[u8; 16], String> {
    let hex: String = uid_str.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return Err(format!("Invalid UID: {uid_str}"));
    }
    let mut bytes = [0u8; 16];
    for i in 0..16 {
        bytes[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)
            .map_err(|e| format!("UID parse: {e}"))?;
    }
    Ok(bytes)
}

#[path = "instance_plugin.rs"]
mod plugin_trait;



#[path = "instance_lifecycle.rs"]
mod lifecycle;

const NOT_PENDING: usize = usize::MAX;

/// A level 180 dB under full scale or less is nothing.
fn silent(samples: &[f32]) -> bool {
    samples.iter().all(|sample| sample.abs() <= 1e-9)
}

/// `IMidiMapping` controller numbers of channel aftertouch and the pitch
/// wheel, after the 128 MIDI controllers.
const VST3_AFTERTOUCH: i16 = 128;
const VST3_PITCH_BEND: i16 = 129;

/// The parameters the plugin's controller maps the pitch wheel, the
/// modulation wheel and aftertouch to, on its first event bus and channel,
/// in `MidiExpression::slot` order. VST3 has no MIDI messages for them: a
/// plugin that reads them declares a parameter for each.
///
/// # Safety
/// `controller` must be a live `IEditController`, on the main thread.
unsafe fn midi_mapped_params(controller: *mut std::ffi::c_void) -> [Option<u32>; 3] {
    use vst3::Steinberg::Vst::{IMidiMapping, IMidiMapping_iid};
    type QueryInterfaceFn = unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const u8,
        *mut *mut std::ffi::c_void,
    ) -> i32;
    let query: QueryInterfaceFn = std::mem::transmute(*vtbl(controller).add(0));
    let mut mapping: *mut std::ffi::c_void = std::ptr::null_mut();
    if query(
        controller,
        IMidiMapping_iid.as_ptr() as *const u8,
        &mut mapping,
    ) != 0
        || mapping.is_null()
    {
        return [None; 3];
    }
    let interface = mapping as *mut IMidiMapping;
    let vtable = &*(*interface).vtbl;
    let assigned = |controller_number: i16| {
        let mut id = 0u32;
        let found =
            (vtable.getMidiControllerAssignment)(interface, 0, 0, controller_number, &mut id);
        (found == 0).then_some(id)
    };
    let params = [
        assigned(VST3_PITCH_BEND),
        assigned(i16::from(foniq_core::midi_expression::MODULATION_WHEEL_CC)),
        assigned(VST3_AFTERTOUCH),
    ];
    (vtable.base.release)(interface as *mut vst3::Steinberg::FUnknown);
    params
}

impl Vst3PluginInstance {
    /// Queues a normalized value for the next block. A parameter changed
    /// twice before then keeps one entry with its latest value.
    fn queue_param(&mut self, index: usize, value: f64) -> bool {
        let Some(&id) = self.param_ids.get(index) else {
            return false;
        };
        let slot = self.pending_slots[index];
        if slot != NOT_PENDING {
            self.pending_params[slot].1 = value;
        } else if self.pending_params.len() == self.pending_params.capacity() {
            return false;
        } else {
            self.pending_slots[index] = self.pending_params.len();
            self.pending_params.push((id, value));
        }
        if self.param_values[index] != value as f32 {
            self.sleep.wake();
        }
        self.param_values[index] = value as f32;
        true
    }

    /// Moves editor changes into this block's parameter changes and the
    /// host's readback. Runs on the audio thread: no locks or allocation.
    fn take_editor_edits(&mut self) {
        let Some(mut edits) = self.editor_edits.take() else {
            return;
        };
        while let Ok((id, value)) = edits.pop() {
            if let Some(&index) = self.param_index.get(&id) {
                self.queue_param(index, value);
            }
        }
        self.editor_edits = Some(edits);
    }
}

/// Best-effort IConnectionPoint wiring between a dual-component
/// plugin's processor and controller. JUCE plugins use this channel to
/// keep the editor in sync with the processor; opening the GUI works
/// without it, but parameter changes would not propagate.
///
/// # Safety
/// Both pointers must be valid COM objects.
unsafe fn connect_component_and_controller(
    component: *mut std::ffi::c_void,
    controller: *mut std::ffi::c_void,
) {
    type QueryInterfaceFn = unsafe extern "system" fn(
        *mut std::ffi::c_void,
        *const u8,
        *mut *mut std::ffi::c_void,
    ) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
    // IConnectionPoint::connect(other) - vtable [3]
    type ConnectFn = unsafe extern "system" fn(*mut std::ffi::c_void, *mut std::ffi::c_void) -> i32;

    let get_cp = |obj: *mut std::ffi::c_void| -> Option<*mut std::ffi::c_void> {
        let v = vtbl(obj);
        let qi: QueryInterfaceFn = std::mem::transmute(*v.add(0));
        let mut cp: *mut std::ffi::c_void = std::ptr::null_mut();
        if qi(obj, ICONNECTIONPOINT_IID.as_ptr(), &mut cp) == 0 && !cp.is_null() {
            Some(cp)
        } else {
            None
        }
    };

    let (Some(comp_cp), Some(ctrl_cp)) = (get_cp(component), get_cp(controller)) else {
        return;
    };
    let comp_connect: ConnectFn = std::mem::transmute(*vtbl(comp_cp).add(3));
    let ctrl_connect: ConnectFn = std::mem::transmute(*vtbl(ctrl_cp).add(3));
    comp_connect(comp_cp, ctrl_cp);
    ctrl_connect(ctrl_cp, comp_cp);
    let release_comp: ReleaseFn = std::mem::transmute(*vtbl(comp_cp).add(2));
    let release_ctrl: ReleaseFn = std::mem::transmute(*vtbl(ctrl_cp).add(2));
    release_comp(comp_cp);
    release_ctrl(ctrl_cp);
}
