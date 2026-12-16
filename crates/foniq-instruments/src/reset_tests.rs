//! A reset instrument sounds as a new one does: a transport that stops and
//! starts again must not play the notes differently from the first start, or
//! an offline render would not match what was heard.

use foniq_core::midi::InstrumentKind;

use crate::create_instrument;

const KINDS: [InstrumentKind; 10] = [
    InstrumentKind::SubtractiveSynth,
    InstrumentKind::WavetableSynth,
    InstrumentKind::FmSynth,
    InstrumentKind::PluckedString,
    InstrumentKind::AnalogDrums,
    InstrumentKind::Mallets,
    InstrumentKind::HybridSynth,
    InstrumentKind::GranularSynth,
    InstrumentKind::Sampler,
    InstrumentKind::DrumRack,
];

#[test]
fn a_reset_instrument_plays_a_note_as_a_new_one_does() {
    for kind in KINDS {
        let play = |instrument: &mut Box<dyn crate::Instrument>| {
            instrument.note_on(60, 100);
            let mut buffer = vec![0.0; 2 * 4_800];
            instrument.render(&mut buffer, 2);
            instrument.note_off(60);
            buffer
        };
        let mut used = create_instrument(kind, 48_000.0);
        play(&mut used);
        used.note_on(67, 90);
        used.render(&mut vec![0.0; 2 * 9_600], 2);
        used.reset();
        let mut fresh = create_instrument(kind, 48_000.0);
        assert_eq!(play(&mut used), play(&mut fresh), "{kind:?}");
    }
}
