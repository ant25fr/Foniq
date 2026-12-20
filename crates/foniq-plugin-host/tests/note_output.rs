#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
//! Hosted plugins report the notes they output, timed inside the block that played them.

mod support;
#[global_allocator]
static ALLOCATOR: support::allocation::AllocationCounter = support::allocation::AllocationCounter;

use foniq_core::note_output::{BlockNote, NoteOutput};

fn reports_output_notes_with_their_frames(format: &str) {
    let fixture = support::Fixture::new();
    let mut plugin = fixture.load_instrument(format, 64);
    plugin.note_on_at(60, 100, 5);
    plugin.note_off_at(60, 20);
    let mut buffer = [0.0; 128];

    let activity = support::allocation::count_activity(|| plugin.process_audio(&mut buffer, 2));

    assert_eq!(activity, (0, 0), "{format}");
    assert_eq!(
        plugin.note_output().map(NoteOutput::notes),
        Some(&[BlockNote::on(5, 72, 100), BlockNote::off(20, 72)][..]),
        "{format}"
    );
    plugin.process_audio(&mut buffer, 2);
    assert_eq!(
        plugin.note_output().map(NoteOutput::notes),
        Some(&[][..]),
        "{format} keeps only the last block's notes"
    );
    plugin.stop_processing();
    plugin.deactivate();
}

#[test]
fn a_clap_plugin_reports_the_notes_it_outputs_with_their_frames() {
    reports_output_notes_with_their_frames("clap");
}

#[test]
fn a_vst3_plugin_reports_the_notes_it_outputs_with_their_frames() {
    reports_output_notes_with_their_frames("vst3");
}

#[test]
fn a_hosted_instrument_reports_its_plugins_notes_after_each_render() {
    use foniq_instruments::Instrument;
    let fixture = support::Fixture::new();
    for format in ["clap", "vst3"] {
        let mut instrument =
            foniq_plugin_host::PluginInstrumentWrapper::new(fixture.load_instrument(format, 64));
        instrument.note_on_at(48, 90, 7);
        instrument.render(&mut [0.0; 128], 2);

        assert_eq!(
            instrument.note_output().map(NoteOutput::notes),
            Some(&[BlockNote::on(7, 60, 90)][..]),
            "{format}"
        );
        instrument.stop_processing();
    }
}

#[test]
fn a_failed_process_call_reports_no_notes() {
    let fixture = support::Fixture::new();
    for format in ["clap", "vst3"] {
        let mut plugin = fixture.load_instrument(format, 64);
        let fail_next_process = support::state(0, 0, support::FAIL_NEXT_PROCESS);
        assert!(plugin.load_state(&fail_next_process), "{format}");
        plugin.note_on_at(60, 100, 5);
        plugin.process_audio(&mut [0.0; 128], 2);

        assert_eq!(
            plugin.note_output().map(NoteOutput::notes),
            Some(&[][..]),
            "{format}"
        );
        plugin.stop_processing();
        plugin.deactivate();
    }
}

#[test]
fn a_clap_instrument_hears_the_wheels_and_aftertouch_as_midi() {
    use foniq_core::midi_expression::MidiExpression;
    use foniq_instruments::Instrument;
    let fixture = support::Fixture::new();
    let mut instrument =
        foniq_plugin_host::PluginInstrumentWrapper::new(fixture.load_instrument("clap", 64));
    instrument.expression(MidiExpression::PitchBend(8191));
    instrument.expression(MidiExpression::PitchBend(-1));
    instrument.expression(MidiExpression::ModWheel(90));
    instrument.expression(MidiExpression::Pressure(30));
    let mut buffer = [0.0; 128];
    let activity = support::allocation::count_activity(|| instrument.render(&mut buffer, 2));
    assert_eq!(activity, (0, 0));
    // The fixture echoes each message as a note: its status nibble as the
    // key, its value as the velocity. Only the latest bend is sent.
    assert_eq!(
        instrument.note_output().map(NoteOutput::notes),
        Some(
            &[
                BlockNote::on(0, 0xE, 63),
                BlockNote::on(0, 0xB, 90),
                BlockNote::on(0, 0xD, 30)
            ][..]
        )
    );
    instrument.render(&mut buffer, 2);
    assert_eq!(
        instrument.note_output().map(NoteOutput::notes),
        Some(&[][..]),
        "a gesture is sent once"
    );
    instrument.stop_processing();
}

#[test]
fn a_vst3_instrument_hears_the_wheels_and_aftertouch_on_its_mapped_parameters() {
    use foniq_core::midi_expression::MidiExpression;
    use foniq_instruments::Instrument;
    let fixture = support::Fixture::new();
    let module = unsafe { libloading::Library::new(&fixture.module).unwrap() };
    let received = |slot: u32| unsafe {
        module
            .get::<unsafe extern "C" fn(u32) -> f64>(b"fixture_expression_value")
            .unwrap()(slot)
    };
    let mut instrument =
        foniq_plugin_host::PluginInstrumentWrapper::new(fixture.load_instrument("vst3", 64));
    instrument.expression(MidiExpression::PitchBend(8191));
    instrument.expression(MidiExpression::ModWheel(127));
    instrument.expression(MidiExpression::Pressure(0));
    let mut buffer = [0.0; 128];
    let activity = support::allocation::count_activity(|| instrument.render(&mut buffer, 2));
    assert_eq!(activity, (0, 0));
    assert_eq!(received(0), 1.0, "pitch wheel at the top");
    assert_eq!(received(1), 1.0, "modulation wheel at the top");
    assert_eq!(received(2), 0.0, "no aftertouch");
    instrument.expression(MidiExpression::PitchBend(0));
    instrument.render(&mut buffer, 2);
    assert!((received(0) - 0.5).abs() < 1e-4, "the wheel back at rest");
    instrument.stop_processing();
}
