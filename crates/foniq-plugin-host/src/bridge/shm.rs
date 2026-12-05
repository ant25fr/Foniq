//! The memory a plugin host and its bridge process share to exchange audio,
//! notes, parameter changes and results, with no lock and no heap call.
//!
//! The host writes a block and raises `request`; the bridge processes it in
//! place, writes the reply and raises `response` to the same number. Between
//! the two the block, the audio and the reply belong to the bridge, so the
//! host submits nothing more until the reply is in. Notes, parameter changes,
//! resets and stops travel in a single-producer ring that stays open while a
//! block is out. Whoever consumes the ring holds the bridge's instance lock.

use std::cell::UnsafeCell;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use foniq_core::audio_context::DeviceAudioContext;
use foniq_core::note_output::{BlockNote, NoteOutput};
use memmap2::MmapMut;

use super::wait::{self, Signal};

/// The largest block of one exchange, in frames.
pub const MAX_FRAMES: usize = 4_096;
/// Room for the processed audio: thirty-two channels of a full block.
pub const AUDIO_SAMPLES: usize = MAX_FRAMES * 32;
/// Room for every external input of a block together.
pub const INPUT_SAMPLES: usize = MAX_FRAMES * 128;
pub const MAX_INPUTS: usize = 64;
/// Parameters changed by the plugin itself that one reply reports; the rest
/// follow with the next blocks.
pub const MAX_CHANGES: usize = 64;
const EVENTS: usize = 4_096;
/// Places kept for releases, resets and stops when the ring is crowded.
const EVENT_RESERVE: usize = 256;

/// Something the plugin must hear, in the order it happened.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    NoteOn {
        pitch: u8,
        velocity: u8,
        frame: u32,
    },
    NoteOff {
        pitch: u8,
        frame: u32,
    },
    Param {
        index: u32,
        value: f32,
    },
    /// A pitch wheel, modulation wheel or aftertouch message, as its bytes.
    Expression {
        bytes: [u8; 3],
    },
    Reset,
    StopProcessing,
}

impl Event {
    fn must_arrive(self) -> bool {
        matches!(
            self,
            Event::NoteOff { .. } | Event::Reset | Event::StopProcessing
        )
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawEvent {
    kind: u32,
    a: u32,
    b: u32,
    value: f32,
}

impl From<Event> for RawEvent {
    fn from(event: Event) -> Self {
        let (kind, a, b, value) = match event {
            Event::NoteOn {
                pitch,
                velocity,
                frame,
            } => (1, u32::from(pitch) | u32::from(velocity) << 8, frame, 0.0),
            Event::NoteOff { pitch, frame } => (2, u32::from(pitch), frame, 0.0),
            Event::Param { index, value } => (3, index, 0, value),
            Event::Expression { bytes } => (
                6,
                u32::from_le_bytes([bytes[0], bytes[1], bytes[2], 0]),
                0,
                0.0,
            ),
            Event::Reset => (4, 0, 0, 0.0),
            Event::StopProcessing => (5, 0, 0, 0.0),
        };
        Self { kind, a, b, value }
    }
}

impl RawEvent {
    fn event(self) -> Option<Event> {
        Some(match self.kind {
            1 => Event::NoteOn {
                pitch: self.a as u8,
                velocity: (self.a >> 8) as u8,
                frame: self.b,
            },
            2 => Event::NoteOff {
                pitch: self.a as u8,
                frame: self.b,
            },
            3 => Event::Param {
                index: self.a,
                value: self.value,
            },
            4 => Event::Reset,
            5 => Event::StopProcessing,
            6 => {
                let [status, first, second, _] = self.a.to_le_bytes();
                Event::Expression {
                    bytes: [status, first, second],
                }
            }
            _ => return None,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawNote {
    frame: u32,
    pitch: u8,
    velocity: u8,
    on: u8,
    pad: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawInput {
    id: u32,
    channels: u32,
    /// Where its samples start in the input area.
    start: u32,
    connected: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BlockHeader {
    channels: u32,
    frames: u32,
    /// The ring position up to which events come before this block.
    event_limit: u32,
    input_count: u32,
    inputs: [RawInput; MAX_INPUTS],
    has_context: u32,
    playing: u32,
    sample_rate: u32,
    musical_sample: u64,
    continuous_sample: u64,
    bpm: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ReplyHeader {
    ok: u32,
    latency: u32,
    restart: u32,
    note_count: u32,
    change_count: u32,
    dropped: u64,
}

/// A parameter the plugin moved, as its editor does.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ParamChange {
    pub index: u32,
    pub value: f32,
}

/// Everything in the shared file. Zeroed memory is a valid, idle region.
#[repr(C)]
struct Region {
    /// Raised and woken whenever the bridge has something new to look at.
    doorbell: AtomicU32,
    request: AtomicU32,
    response: AtomicU32,
    event_head: AtomicU32,
    event_tail: AtomicU32,
    /// Blocks the bridge answered too late to be heard.
    late: AtomicU64,
    block: UnsafeCell<BlockHeader>,
    reply: UnsafeCell<ReplyHeader>,
    events: [UnsafeCell<RawEvent>; EVENTS],
    notes: [UnsafeCell<RawNote>; NoteOutput::CAPACITY],
    changes: [UnsafeCell<ParamChange>; MAX_CHANGES],
    audio: UnsafeCell<[f32; AUDIO_SAMPLES]>,
    inputs: UnsafeCell<[f32; INPUT_SAMPLES]>,
}

/// One side's mapping of the shared file.
struct Mapping {
    _map: MmapMut,
    region: *const Region,
}

// SAFETY: the pointer stays valid as long as the mapping it points into, and
// every access follows the request and response protocol above.
unsafe impl Send for Mapping {}
// SAFETY: as for `Send`; the shared fields are atomics or are handed over by
// an Acquire load of the atomic that published them.
unsafe impl Sync for Mapping {}

impl Mapping {
    fn new(file: &File) -> io::Result<Self> {
        // SAFETY: the file was sized to hold a `Region`, and both processes
        // reach its contents only through the protocol above.
        let mut map = unsafe { MmapMut::map_mut(file)? };
        if map.len() < std::mem::size_of::<Region>()
            || map.as_ptr().align_offset(std::mem::align_of::<Region>()) != 0
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "shared audio memory has the wrong size",
            ));
        }
        let region = map.as_mut_ptr() as *const Region;
        Ok(Self { _map: map, region })
    }

    /// Writes every page once, so that the audio threads take no page fault
    /// on their first blocks. Only while nothing else uses the region.
    fn prefault(&mut self) {
        let length = self._map.len();
        self._map[..length].fill(0);
    }

    fn region(&self) -> &Region {
        // SAFETY: `new` checked the size and alignment, and the mapping lives
        // as long as `self`.
        unsafe { &*self.region }
    }
}

/// What the host hands the bridge for one block.
pub(crate) struct BlockInput<'a> {
    pub id: u32,
    pub channels: usize,
    pub samples: &'a [f32],
    pub connected: bool,
}

/// An external input as the bridge reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LentInput<'a> {
    pub id: u32,
    pub channels: usize,
    pub samples: &'a [f32],
    pub connected: bool,
}

/// How a block came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reply {
    pub ok: bool,
    pub latency: u32,
    /// The plugin waits to be deactivated and activated again.
    pub restart: bool,
}

/// The host's end: the only writer of blocks and events.
pub(crate) struct HostPort {
    shared: Mapping,
    path: PathBuf,
    submitted: u32,
    since: Instant,
    /// Rung by the host for a block or events, and by the bridge for a reply.
    bell: Signal,
    answered: Signal,
}

/// A directory kept in memory where there is one.
fn shared_directory() -> PathBuf {
    let memory = Path::new("/dev/shm");
    if cfg!(target_os = "linux") && memory.is_dir() {
        memory.to_path_buf()
    } else {
        std::env::temp_dir()
    }
}

/// The two wake-ups of the region at `path`, named after it.
fn signals(path: &Path) -> [Signal; 2] {
    let file = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    ["bell", "answer"].map(|kind| Signal::open(&format!("{file}-{kind}")))
}

impl HostPort {
    /// Creates the shared file, which only this user may open.
    pub fn create() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let moment = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let path = shared_directory().join(format!(
            "foniq-bridge-{}-{}-{moment}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(&path)?;
        let mapped = file
            .set_len(std::mem::size_of::<Region>() as u64)
            .and_then(|()| Mapping::new(&file));
        match mapped {
            Ok(mut shared) => {
                shared.prefault();
                let [bell, answered] = signals(&path);
                Ok(Self {
                    bell,
                    answered,
                    shared,
                    path,
                    submitted: 0,
                    since: Instant::now(),
                })
            }
            Err(error) => {
                let _ = std::fs::remove_file(&path);
                Err(error)
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the file's name once the bridge has mapped it, so nothing is
    /// left behind whatever happens to either process.
    pub fn unlink(&self) {
        let _ = std::fs::remove_file(&self.path);
    }

    /// Queues an event; false when the ring has no room for it.
    pub fn push(&self, event: Event) -> bool {
        let region = self.shared.region();
        let head = region.event_head.load(Ordering::Relaxed);
        let tail = region.event_tail.load(Ordering::Acquire);
        let used = head.wrapping_sub(tail) as usize;
        let room = if event.must_arrive() {
            EVENTS
        } else {
            EVENTS - EVENT_RESERVE
        };
        if used >= room {
            return false;
        }
        // SAFETY: the consumer has not reached this slot, and this is the
        // only producer.
        unsafe { *region.events[head as usize % EVENTS].get() = event.into() };
        region
            .event_head
            .store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// Wakes the bridge for events that no block will carry.
    pub fn ring(&self) {
        let region = self.shared.region();
        region.doorbell.fetch_add(1, Ordering::Release);
        self.bell.wake(&region.doorbell);
    }

    /// Whether a block is still out with the bridge.
    pub fn busy(&self) -> bool {
        self.shared.region().response.load(Ordering::Acquire) != self.submitted
    }

    /// How long the block that is out has been waiting.
    pub fn waiting_for(&self) -> Duration {
        self.since.elapsed()
    }

    /// Blocks the bridge answered after their deadline.
    pub fn late_blocks(&self) -> u64 {
        self.shared.region().late.load(Ordering::Relaxed)
    }

    /// Hands a block over. The caller has checked that none is out, that the
    /// audio fits, and passes at most [`MAX_INPUTS`] inputs; an input that no
    /// longer fits is left out.
    pub fn submit<'a>(
        &mut self,
        audio: &[f32],
        channels: usize,
        context: Option<DeviceAudioContext>,
        inputs: impl Iterator<Item = BlockInput<'a>>,
    ) {
        debug_assert!(!self.busy());
        let region = self.shared.region();
        let frames = audio.len() / channels;
        // SAFETY: no block is out, so the bridge touches none of these until
        // `request` publishes them.
        unsafe {
            (&mut *region.audio.get())[..audio.len()].copy_from_slice(audio);
            let block = &mut *region.block.get();
            block.channels = channels as u32;
            block.frames = frames as u32;
            block.event_limit = region.event_head.load(Ordering::Relaxed);
            block.has_context = u32::from(context.is_some());
            if let Some(context) = context {
                block.playing = u32::from(context.playing);
                block.sample_rate = context.sample_rate;
                block.musical_sample = context.musical_sample;
                block.continuous_sample = context.continuous_sample;
                block.bpm = context.bpm.to_bits();
            }
            let area = &mut *region.inputs.get();
            let mut used = 0;
            let mut count = 0;
            for input in inputs.take(MAX_INPUTS) {
                let length = frames * input.channels;
                if used + length > INPUT_SAMPLES {
                    continue;
                }
                let target = &mut area[used..used + length];
                let given = input.samples.len().min(length);
                target[..given].copy_from_slice(&input.samples[..given]);
                target[given..].fill(0.0);
                block.inputs[count] = RawInput {
                    id: input.id,
                    channels: input.channels as u32,
                    start: used as u32,
                    connected: u32::from(input.connected),
                };
                used += length;
                count += 1;
            }
            block.input_count = count as u32;
        }
        self.submitted = self.submitted.wrapping_add(1);
        self.since = Instant::now();
        region.request.store(self.submitted, Ordering::Release);
        self.ring();
    }

    /// Waits at most `limit` for the block that is out. `give_up` is asked
    /// now and then, so a dead bridge ends the wait early.
    pub fn wait(&self, limit: Duration, give_up: impl Fn() -> bool) -> bool {
        const SLICE: Duration = Duration::from_millis(10);
        let region = self.shared.region();
        let start = Instant::now();
        loop {
            let seen = region.response.load(Ordering::Acquire);
            if seen == self.submitted {
                return true;
            }
            wait::spin_while(&region.response, seen);
            let waited = start.elapsed();
            if waited >= limit || give_up() {
                return !self.busy();
            }
            self.answered
                .sleep_while(&region.response, seen, (limit - waited).min(SLICE));
        }
    }

    /// Calls `change` for each parameter the answered block reports.
    pub fn changes(&self, mut change: impl FnMut(ParamChange)) {
        debug_assert!(!self.busy());
        let region = self.shared.region();
        // SAFETY: as in `collect`, the reply is the host's until it submits.
        unsafe {
            let count = (*region.reply.get()).change_count as usize;
            for slot in &region.changes[..count.min(MAX_CHANGES)] {
                change(*slot.get());
            }
        }
    }

    /// The answered block: its audio into `audio`, its notes added to
    /// `notes` at `offset` frames.
    pub fn collect(&self, audio: &mut [f32], notes: &mut NoteOutput, offset: u32) -> Reply {
        debug_assert!(!self.busy());
        let region = self.shared.region();
        // SAFETY: the Acquire load that found no block out published the
        // reply, and the bridge writes nothing until the next submit.
        unsafe {
            audio.copy_from_slice(&(&*region.audio.get())[..audio.len()]);
            let reply = *region.reply.get();
            let count = (reply.note_count as usize).min(region.notes.len());
            for slot in &region.notes[..count] {
                let note = *slot.get();
                notes.push(BlockNote {
                    frame: note.frame.saturating_add(offset),
                    pitch: note.pitch,
                    velocity: note.velocity,
                    on: note.on != 0,
                });
            }
            notes.record_dropped(reply.dropped);
            Reply {
                ok: reply.ok != 0,
                latency: reply.latency,
                restart: reply.restart != 0,
            }
        }
    }

    /// Counts a block that missed its deadline.
    pub fn count_late(&self) {
        self.shared.region().late.fetch_add(1, Ordering::Relaxed);
    }
}

impl Drop for HostPort {
    fn drop(&mut self) {
        self.unlink();
    }
}

/// A block waiting to be processed.
pub(crate) struct Pending {
    number: u32,
    pub channels: usize,
    pub frames: usize,
    pub event_limit: u32,
    pub context: Option<DeviceAudioContext>,
}

/// The bridge's end.
pub(crate) struct BridgePort {
    shared: Mapping,
    bell: Signal,
    answered: Signal,
}

impl BridgePort {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        let mut shared = Mapping::new(&file)?;
        // The host sends nothing before this process has answered that it
        // mapped the region.
        shared.prefault();
        let [bell, answered] = signals(path);
        Ok(Self {
            shared,
            bell,
            answered,
        })
    }

    pub fn bell(&self) -> u32 {
        self.shared.region().doorbell.load(Ordering::Acquire)
    }

    /// Sleeps until the bell moves from `seen`, or for `limit`.
    pub fn sleep(&self, seen: u32, limit: Duration) {
        self.bell
            .sleep_while(&self.shared.region().doorbell, seen, limit);
    }

    /// The block waiting for an answer, if any.
    pub fn pending(&self) -> Option<Pending> {
        let region = self.shared.region();
        let number = region.request.load(Ordering::Acquire);
        if number == region.response.load(Ordering::Relaxed) {
            return None;
        }
        // SAFETY: the Acquire load of `request` published the header, which
        // the host leaves alone until this block is answered.
        let block = unsafe { *region.block.get() };
        let channels = (block.channels as usize).clamp(1, AUDIO_SAMPLES);
        Some(Pending {
            number,
            channels,
            frames: (block.frames as usize).min(AUDIO_SAMPLES / channels),
            event_limit: block.event_limit,
            context: (block.has_context != 0).then(|| DeviceAudioContext {
                musical_sample: block.musical_sample,
                continuous_sample: block.continuous_sample,
                sample_rate: block.sample_rate,
                bpm: f64::from_bits(block.bpm),
                playing: block.playing != 0,
            }),
        })
    }

    pub fn has_events(&self) -> bool {
        let region = self.shared.region();
        region.event_head.load(Ordering::Acquire) != region.event_tail.load(Ordering::Relaxed)
    }

    /// Passes on the queued events, up to the ring position `limit` or all of
    /// them. The caller holds the instance lock, so one drain runs at a time.
    pub fn drain(&self, limit: Option<u32>, mut apply: impl FnMut(Event)) {
        let region = self.shared.region();
        let head = region.event_head.load(Ordering::Acquire);
        let mut tail = region.event_tail.load(Ordering::Relaxed);
        let end = match limit {
            // A limit already passed takes nothing.
            Some(limit) if limit.wrapping_sub(tail) as usize <= EVENTS => limit,
            Some(_) => tail,
            None => head,
        };
        while tail != end && tail != head {
            // SAFETY: the producer published this slot with `event_head` and
            // does not reuse it before `event_tail` passes it.
            let raw = unsafe { *region.events[tail as usize % EVENTS].get() };
            tail = tail.wrapping_add(1);
            region.event_tail.store(tail, Ordering::Release);
            if let Some(event) = raw.event() {
                apply(event);
            }
        }
    }

    /// Lends the pending block to `process`: its audio, to change in place,
    /// and its inputs. Only the bridge's single processing thread calls it.
    pub fn process<R>(
        &self,
        pending: &Pending,
        process: impl FnOnce(&mut [f32], &[LentInput<'_>]) -> R,
    ) -> R {
        let region = self.shared.region();
        // SAFETY: a pending block belongs to the bridge's processing thread,
        // the only caller, until `answer`; the borrows end with `process`.
        let (audio, inputs, block) = unsafe {
            (
                &mut (&mut *region.audio.get())[..pending.frames * pending.channels],
                &*region.inputs.get(),
                *region.block.get(),
            )
        };
        let count = (block.input_count as usize).min(MAX_INPUTS);
        let lent: [LentInput<'_>; MAX_INPUTS] = std::array::from_fn(|index| {
            let raw = block.inputs[index];
            let channels = raw.channels as usize;
            let start = (raw.start as usize).min(inputs.len());
            let end = start
                .saturating_add(pending.frames.saturating_mul(channels))
                .min(inputs.len());
            LentInput {
                id: raw.id,
                channels,
                samples: &inputs[start..end],
                connected: raw.connected != 0,
            }
        });
        process(audio, &lent[..count])
    }

    pub fn answer(
        &self,
        pending: &Pending,
        ok: bool,
        latency: u32,
        restart: bool,
        notes: Option<&NoteOutput>,
        changes: &[ParamChange],
    ) {
        let region = self.shared.region();
        let played = notes.map_or(&[][..], NoteOutput::notes);
        let change_count = changes.len().min(MAX_CHANGES);
        // SAFETY: the block is still the bridge's until `response` is stored.
        unsafe {
            let count = played.len().min(region.notes.len());
            for (slot, note) in region.notes.iter().zip(&played[..count]) {
                *slot.get() = RawNote {
                    frame: note.frame,
                    pitch: note.pitch,
                    velocity: note.velocity,
                    on: u8::from(note.on),
                    pad: 0,
                };
            }
            for (slot, change) in region.changes.iter().zip(&changes[..change_count]) {
                *slot.get() = *change;
            }
            *region.reply.get() = ReplyHeader {
                ok: u32::from(ok),
                latency,
                restart: u32::from(restart),
                note_count: count as u32,
                change_count: change_count as u32,
                dropped: notes.map_or(0, NoteOutput::dropped),
            };
        }
        region.response.store(pending.number, Ordering::Release);
        self.answered.wake(&region.response);
    }
}

#[cfg(test)]
#[path = "shm_tests.rs"]
mod tests;
