//! Main-thread VST3 component and controller destruction ordering.

use super::*;

impl Drop for Vst3PluginInstance {
    fn drop(&mut self) {
        self.life.end();
        if self.active {
            self.deactivate();
        }
        // SAFETY: the component, processor and controller are this instance's own references,
        // released once here in the order VST3 requires, on the main thread.
        unsafe {
            release_interfaces(
                self.component,
                self.processor,
                self.controller,
                self.controller_is_separate,
            );
        }
    }
}

pub(super) unsafe fn release_interfaces(
    component: *mut std::ffi::c_void,
    processor: *mut std::ffi::c_void,
    controller: *mut std::ffi::c_void,
    controller_is_separate: bool,
) {
    if !controller.is_null() {
        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let ctrl_vtbl = unsafe { vtbl(controller) };
        if controller_is_separate {
            // IPluginBase::terminate - vtable [4]
            type TerminateFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
            // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
            let terminate: TerminateFn = unsafe { std::mem::transmute(*ctrl_vtbl.add(4)) };
            // SAFETY: the call goes through the vtable of a live COM object this code owns a
            // reference to, on the thread that created it, with arguments valid for the call.
            unsafe { terminate(controller) };
        }
        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let release: ReleaseFn = unsafe { std::mem::transmute(*ctrl_vtbl.add(2)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe { release(controller) };
    }
    // Release the processor interface before terminating the
    // component: DPF warns (and may misbehave) if the audio
    // processor ref is still held at component teardown.
    if !processor.is_null() {
        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let proc_vtbl = unsafe { vtbl(processor) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let release: ReleaseFn = unsafe { std::mem::transmute(*proc_vtbl.add(2)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe { release(processor) };
    }
    if !component.is_null() {
        // IPluginBase::terminate - vtable [4]
        type TerminateFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> i32;
        // SAFETY: reads the vtable pointer of a live, non-null COM object this code owns a
        // reference to.
        let comp_vtbl = unsafe { vtbl(component) };
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let terminate: TerminateFn = unsafe { std::mem::transmute(*comp_vtbl.add(4)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe { terminate(component) };

        // Release component
        type ReleaseFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
        // SAFETY: this slot of the interface's vtable has this signature by the VST3 ABI.
        let release: ReleaseFn = unsafe { std::mem::transmute(*comp_vtbl.add(2)) };
        // SAFETY: the call goes through the vtable of a live COM object this code owns a
        // reference to, on the thread that created it, with arguments valid for the call.
        unsafe { release(component) };
    }
}
