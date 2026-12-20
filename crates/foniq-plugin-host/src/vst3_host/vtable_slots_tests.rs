//! Every vtable slot this host reaches by index (`*vtbl.add(N)` cast to a
//! function type) is checked against the layout the `vst3` bindings generate
//! from the VST3 headers. A wrong index would call a different method with
//! the wrong arguments, so the whole table is pinned here.

use std::mem::{offset_of, size_of};
use vst3::Steinberg::Vst::{
    IAudioProcessorVtbl, IComponentVtbl, IConnectionPointVtbl, IEditControllerVtbl,
};
use vst3::Steinberg::{
    FUnknownVtbl, IPlugViewVtbl, IPluginBaseVtbl, IPluginFactory2Vtbl, IPluginFactory3Vtbl,
    IPluginFactoryVtbl,
};

const SLOT: usize = size_of::<usize>();

macro_rules! slot {
    ($vtbl:ty, $field:ident, $index:expr) => {
        assert_eq!(
            offset_of!($vtbl, $field),
            $index * SLOT,
            "{}::{} is not vtable slot {}",
            stringify!($vtbl),
            stringify!($field),
            $index
        );
    };
}

#[test]
fn funknown_slots() {
    slot!(FUnknownVtbl, queryInterface, 0);
    slot!(FUnknownVtbl, addRef, 1);
    slot!(FUnknownVtbl, release, 2);
}

#[test]
fn plugin_base_and_component_slots() {
    slot!(IPluginBaseVtbl, initialize, 3);
    slot!(IPluginBaseVtbl, terminate, 4);
    slot!(IComponentVtbl, getControllerClassId, 5);
    slot!(IComponentVtbl, getBusCount, 7);
    slot!(IComponentVtbl, getBusInfo, 8);
    slot!(IComponentVtbl, activateBus, 10);
    slot!(IComponentVtbl, setActive, 11);
}

#[test]
fn audio_processor_slots() {
    slot!(IAudioProcessorVtbl, getLatencySamples, 6);
    slot!(IAudioProcessorVtbl, setupProcessing, 7);
    slot!(IAudioProcessorVtbl, setProcessing, 8);
    slot!(IAudioProcessorVtbl, process, 9);
    slot!(IAudioProcessorVtbl, getTailSamples, 10);
}

#[test]
fn edit_controller_slots() {
    slot!(IEditControllerVtbl, getParameterCount, 8);
    slot!(IEditControllerVtbl, getParameterInfo, 9);
    slot!(IEditControllerVtbl, getParamNormalized, 14);
    slot!(IEditControllerVtbl, setComponentHandler, 16);
    slot!(IEditControllerVtbl, createView, 17);
}

#[test]
fn plug_view_slots() {
    slot!(IPlugViewVtbl, isPlatformTypeSupported, 3);
    slot!(IPlugViewVtbl, attached, 4);
    slot!(IPlugViewVtbl, removed, 5);
    slot!(IPlugViewVtbl, getSize, 9);
    slot!(IPlugViewVtbl, onSize, 10);
    slot!(IPlugViewVtbl, setFrame, 12);
    slot!(IPlugViewVtbl, canResize, 13);
    slot!(IPlugViewVtbl, checkSizeConstraint, 14);
}

#[test]
fn factory_and_connection_slots() {
    slot!(IPluginFactoryVtbl, countClasses, 4);
    slot!(IPluginFactoryVtbl, getClassInfo, 5);
    slot!(IPluginFactoryVtbl, createInstance, 6);
    slot!(IPluginFactory2Vtbl, getClassInfo2, 7);
    slot!(IPluginFactory3Vtbl, setHostContext, 9);
    slot!(IConnectionPointVtbl, connect, 3);
}

mod layouts {
    //! The hand-written `#[repr(C)]` structs the host passes across the ABI
    //! must match, field by field, the ones the bindings generate.

    use super::SLOT;
    use crate::vst3_host::abi::{
        AudioBusBuffersRaw, EventListVtbl, ParamChangesVtbl, ParamQueueVtbl, ProcessDataRaw,
        ProcessSetupRaw,
    };
    use std::mem::{offset_of, size_of};
    use vst3::Steinberg::Vst::{
        AudioBusBuffers, IEventListVtbl, IParamValueQueueVtbl, IParameterChangesVtbl, ProcessData,
        ProcessSetup,
    };
    use vst3::Steinberg::{PClassInfo, PClassInfo2};

    #[test]
    fn process_setup_matches() {
        assert_eq!(size_of::<ProcessSetupRaw>(), size_of::<ProcessSetup>());
        assert_eq!(
            offset_of!(ProcessSetupRaw, process_mode),
            offset_of!(ProcessSetup, processMode)
        );
        assert_eq!(
            offset_of!(ProcessSetupRaw, symbolic_sample_size),
            offset_of!(ProcessSetup, symbolicSampleSize)
        );
        assert_eq!(
            offset_of!(ProcessSetupRaw, max_samples_per_block),
            offset_of!(ProcessSetup, maxSamplesPerBlock)
        );
        assert_eq!(
            offset_of!(ProcessSetupRaw, sample_rate),
            offset_of!(ProcessSetup, sampleRate)
        );
    }

    #[test]
    fn audio_bus_buffers_match() {
        assert_eq!(
            size_of::<AudioBusBuffersRaw>(),
            size_of::<AudioBusBuffers>()
        );
        assert_eq!(
            offset_of!(AudioBusBuffersRaw, num_channels),
            offset_of!(AudioBusBuffers, numChannels)
        );
        assert_eq!(
            offset_of!(AudioBusBuffersRaw, silence_flags),
            offset_of!(AudioBusBuffers, silenceFlags)
        );
        assert_eq!(
            offset_of!(AudioBusBuffersRaw, channel_buffers32),
            offset_of!(AudioBusBuffers, __field0)
        );
    }

    #[test]
    fn process_data_matches() {
        assert_eq!(size_of::<ProcessDataRaw>(), size_of::<ProcessData>());
        assert_eq!(
            offset_of!(ProcessDataRaw, process_mode),
            offset_of!(ProcessData, processMode)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, symbolic_sample_size),
            offset_of!(ProcessData, symbolicSampleSize)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, num_samples),
            offset_of!(ProcessData, numSamples)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, num_inputs),
            offset_of!(ProcessData, numInputs)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, num_outputs),
            offset_of!(ProcessData, numOutputs)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, inputs),
            offset_of!(ProcessData, inputs)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, outputs),
            offset_of!(ProcessData, outputs)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, input_parameter_changes),
            offset_of!(ProcessData, inputParameterChanges)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, output_parameter_changes),
            offset_of!(ProcessData, outputParameterChanges)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, input_events),
            offset_of!(ProcessData, inputEvents)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, output_events),
            offset_of!(ProcessData, outputEvents)
        );
        assert_eq!(
            offset_of!(ProcessDataRaw, process_context),
            offset_of!(ProcessData, processContext)
        );
    }

    #[test]
    fn class_infos_match() {
        use crate::vst3_host::scanner::PClassInfoRaw;
        assert_eq!(size_of::<PClassInfoRaw>(), size_of::<PClassInfo>());
        assert_eq!(offset_of!(PClassInfoRaw, cid), offset_of!(PClassInfo, cid));
        assert_eq!(
            offset_of!(PClassInfoRaw, cardinality),
            offset_of!(PClassInfo, cardinality)
        );
        assert_eq!(
            offset_of!(PClassInfoRaw, category),
            offset_of!(PClassInfo, category)
        );
        assert_eq!(
            offset_of!(PClassInfoRaw, name),
            offset_of!(PClassInfo, name)
        );
        assert!(size_of::<PClassInfo2>() >= size_of::<PClassInfo>());
    }

    #[test]
    fn host_side_vtables_match() {
        assert_eq!(offset_of!(ParamChangesVtbl, get_parameter_count), 3 * SLOT);
        assert_eq!(
            offset_of!(ParamChangesVtbl, get_parameter_count),
            offset_of!(IParameterChangesVtbl, getParameterCount)
        );
        assert_eq!(
            offset_of!(ParamChangesVtbl, get_parameter_data),
            offset_of!(IParameterChangesVtbl, getParameterData)
        );
        assert_eq!(
            offset_of!(ParamChangesVtbl, add_parameter_data),
            offset_of!(IParameterChangesVtbl, addParameterData)
        );
        assert_eq!(
            offset_of!(ParamQueueVtbl, get_parameter_id),
            offset_of!(IParamValueQueueVtbl, getParameterId)
        );
        assert_eq!(
            offset_of!(ParamQueueVtbl, get_point_count),
            offset_of!(IParamValueQueueVtbl, getPointCount)
        );
        assert_eq!(
            offset_of!(ParamQueueVtbl, get_point),
            offset_of!(IParamValueQueueVtbl, getPoint)
        );
        assert_eq!(
            offset_of!(ParamQueueVtbl, add_point),
            offset_of!(IParamValueQueueVtbl, addPoint)
        );
        assert_eq!(
            offset_of!(EventListVtbl, get_event_count),
            offset_of!(IEventListVtbl, getEventCount)
        );
        assert_eq!(
            offset_of!(EventListVtbl, get_event),
            offset_of!(IEventListVtbl, getEvent)
        );
        assert_eq!(
            offset_of!(EventListVtbl, add_event),
            offset_of!(IEventListVtbl, addEvent)
        );
        assert_eq!(size_of::<EventListVtbl>(), size_of::<IEventListVtbl>());
        assert_eq!(
            size_of::<ParamQueueVtbl>(),
            size_of::<IParamValueQueueVtbl>()
        );
        assert_eq!(
            size_of::<ParamChangesVtbl>(),
            size_of::<IParameterChangesVtbl>()
        );
    }
}
