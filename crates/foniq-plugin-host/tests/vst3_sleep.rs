#![allow(clippy::undocumented_unsafe_blocks)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
//! A VST3 effect with nothing to do is left alone, and answers at once when
//! there is something again.

mod support;
#[global_allocator]
static ALLOCATOR: support::allocation::AllocationCounter = support::allocation::AllocationCounter;

use foniq_core::audio_context::DeviceAudioContext;
use foniq_plugin_host::instance::PluginInstance;

const FRAMES: usize = 4096;
/// Blocks of silence well past the ten seconds an effect is waited for.
const PAST_THE_WAIT: usize = 48_000 * 11 / FRAMES;

struct Calls(libloading::Library);

impl Calls {
    fn count(&self) -> u32 {
        unsafe {
            self.0
                .get::<unsafe extern "C" fn() -> u32>(b"fixture_vst3_process_calls")
                .unwrap()()
        }
    }
}

fn block(plugin: &mut dyn PluginInstance, level: f32) -> Vec<f32> {
    let mut block = vec![level; FRAMES * 2];
    let allocations =
        support::allocation::count_allocations(|| plugin.process_audio(&mut block, 2));
    assert_eq!(allocations, 0);
    block
}

fn context(playing: bool) -> DeviceAudioContext {
    DeviceAudioContext {
        musical_sample: 0,
        continuous_sample: 0,
        sample_rate: 48_000,
        bpm: 120.0,
        playing,
    }
}

#[test]
fn a_silent_effect_sleeps_until_sound_or_the_song_wakes_it() {
    let fixture = support::Fixture::new();
    let mut plugin = fixture.load("vst3", FRAMES as u32);
    let calls = Calls(unsafe { libloading::Library::new(&fixture.module).unwrap() });
    let silence = |plugin: &mut dyn PluginInstance| {
        for _ in 0..=PAST_THE_WAIT {
            block(plugin, 0.0);
        }
        let before = calls.count();
        assert_eq!(block(plugin, 0.0), vec![0.0; FRAMES * 2]);
        assert_eq!(calls.count(), before, "asleep");
        before
    };

    let asleep = silence(plugin.as_mut());
    assert_eq!(block(plugin.as_mut(), 0.5), vec![0.5; FRAMES * 2]);
    assert_eq!(calls.count(), asleep + 1, "sound wakes it");

    let asleep = silence(plugin.as_mut());
    plugin.set_audio_context(context(true));
    block(plugin.as_mut(), 0.0);
    assert_eq!(calls.count(), asleep + 1, "the song starting wakes it");
    plugin.stop_processing();
}

#[test]
fn an_instrument_sleeps_only_with_no_key_held_and_the_song_stopped() {
    let fixture = support::Fixture::new();
    let mut plugin = fixture.load_instrument("vst3", FRAMES as u32);
    let calls = Calls(unsafe { libloading::Library::new(&fixture.module).unwrap() });
    // Blocks handed to the plugin out of a long silence.
    let heard = |plugin: &mut dyn PluginInstance| {
        for _ in 0..=PAST_THE_WAIT {
            block(plugin, 0.0);
        }
        let before = calls.count();
        block(plugin, 0.0);
        calls.count() - before
    };

    assert_eq!(heard(plugin.as_mut()), 0, "idle");
    plugin.note_on(60, 100);
    assert!(block(plugin.as_mut(), 0.0).iter().any(|&s| s > 0.5));
    assert_eq!(heard(plugin.as_mut()), 1, "a key is held");
    plugin.note_off(60);
    block(plugin.as_mut(), 0.0);
    assert_eq!(heard(plugin.as_mut()), 0, "released");
    plugin.set_audio_context(context(true));
    assert_eq!(heard(plugin.as_mut()), 1, "the song plays");
    plugin.stop_processing();
}
