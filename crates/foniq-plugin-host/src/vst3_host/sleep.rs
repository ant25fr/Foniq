//! Leaving a VST3 plugin alone once it has long heard and given nothing, as
//! Cubase suspends processing without an input signal. VST3 gives a plugin no
//! way to ask for sleep, so the host waits out the tail it declares, and never
//! less than [`LEAST_SECONDS`]. A generator never sleeps, nor a plugin whose
//! editor is on screen, and an instrument only with no key held and the song
//! stopped.

/// The wait for a plugin that declares a short tail or none: many declare
/// none and still hold echoes some seconds apart.
const LEAST_SECONDS: f64 = 10.0;
/// What `getTailSamples` answers for a tail that never ends.
const ENDLESS_TAIL: u32 = u32::MAX;

#[derive(Default)]
pub(super) struct Sleep {
    /// Frames since anything went in, came out or was changed.
    quiet: u64,
    /// The quiet a plugin must reach, in frames; `None` never lets it sleep.
    hold: Option<u64>,
    playing: bool,
    /// The plugin makes sound unasked, by its own account.
    generator: bool,
    /// Keys held on an instrument, a bit each.
    held: u128,
}

impl Sleep {
    /// Read again at each activation, with the plugin's declared delays.
    pub(super) fn prepare(&mut self, sample_rate: f64, tail: u32, latency: u32) {
        let least = (LEAST_SECONDS * sample_rate) as u64;
        self.hold = (tail != ENDLESS_TAIL).then(|| least.max(u64::from(tail)) + u64::from(latency));
        self.wake();
    }

    /// A setting or a state changed, or processing starts again.
    pub(super) fn wake(&mut self) {
        self.quiet = 0;
    }

    /// A song that starts may start the plugin with it.
    pub(super) fn transport(&mut self, playing: bool) {
        if playing && !self.playing {
            self.wake();
        }
        self.playing = playing;
    }

    /// For a plugin whose categories say it plays on its own.
    pub(super) fn never_sleeps(&mut self) {
        self.generator = true;
    }

    /// A key went down or came up.
    pub(super) fn key(&mut self, pitch: u8, down: bool) {
        let bit = 1u128 << (pitch & 127);
        if down {
            self.held |= bit;
        } else {
            self.held &= !bit;
        }
    }

    /// Forgets the keys, as when everything is reset.
    pub(super) fn release_keys(&mut self) {
        self.held = 0;
    }

    /// Whether an instrument has nothing it was asked to play: its own
    /// sequencer may start at any moment of a running song.
    pub(super) fn instrument_idle(&self) -> bool {
        self.held == 0 && !self.playing
    }

    /// Whether a block that brings nothing may be left unprocessed.
    pub(super) fn rests(&self, nothing_in: bool) -> bool {
        nothing_in && !self.generator && self.hold.is_some_and(|hold| self.quiet >= hold)
    }

    /// Counts a processed block.
    pub(super) fn note(&mut self, nothing_in: bool, nothing_out: bool, frames: usize) {
        if nothing_in && nothing_out {
            self.quiet = self.quiet.saturating_add(frames as u64);
        } else {
            self.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet_for(sleep: &mut Sleep, frames: usize) {
        sleep.note(true, true, frames);
    }

    #[test]
    fn it_sleeps_only_after_the_longer_of_the_tail_and_the_least_wait() {
        for (tail, wait) in [(0, 480_000), (960_000, 960_000)] {
            let mut sleep = Sleep::default();
            sleep.prepare(48_000.0, tail, 100);
            quiet_for(&mut sleep, wait + 99);
            assert!(!sleep.rests(true), "tail {tail}");
            quiet_for(&mut sleep, 1);
            assert!(sleep.rests(true), "tail {tail}");
            assert!(!sleep.rests(false), "sound wakes it");
        }
    }

    #[test]
    fn a_generator_never_sleeps_and_an_instrument_only_when_idle() {
        let mut sleep = Sleep::default();
        sleep.prepare(48_000.0, 0, 0);
        assert!(sleep.instrument_idle());
        sleep.key(60, true);
        sleep.key(127, true);
        sleep.key(60, false);
        assert!(!sleep.instrument_idle(), "a key is still held");
        sleep.release_keys();
        assert!(sleep.instrument_idle());
        sleep.transport(true);
        assert!(!sleep.instrument_idle(), "the song plays");
        sleep.never_sleeps();
        quiet_for(&mut sleep, 1 << 30);
        assert!(!sleep.rests(true));
    }

    #[test]
    fn an_endless_tail_or_an_unprepared_plugin_never_sleeps() {
        let mut sleep = Sleep::default();
        quiet_for(&mut sleep, 1 << 30);
        assert!(!sleep.rests(true));
        sleep.prepare(48_000.0, ENDLESS_TAIL, 0);
        quiet_for(&mut sleep, 1 << 30);
        assert!(!sleep.rests(true));
    }

    #[test]
    fn sound_a_change_or_the_song_starting_begins_the_wait_again() {
        let mut sleep = Sleep::default();
        sleep.prepare(48_000.0, 0, 0);
        let wakes: [fn(&mut Sleep); 4] = [
            |sleep| sleep.note(true, false, 64),
            |sleep| sleep.note(false, true, 64),
            Sleep::wake,
            |sleep| sleep.transport(true),
        ];
        for wake in wakes {
            quiet_for(&mut sleep, 480_000);
            assert!(sleep.rests(true));
            wake(&mut sleep);
            assert!(!sleep.rests(true));
        }
        // Playing on is no new start.
        quiet_for(&mut sleep, 480_000);
        sleep.transport(true);
        assert!(sleep.rests(true));
    }
}
