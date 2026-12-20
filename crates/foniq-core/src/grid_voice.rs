//! Playing a Grid patch: a program compiled from it on the sender's thread,
//! and the state of one voice running it. [`GridVoice::tick`] runs on the
//! audio thread and allocates nothing.

use std::f32::consts::{FRAC_PI_2, PI, SQRT_2, TAU};

use std::sync::Arc;

use crate::audio_buffer::DecodedAudio;
use crate::grid::{GridPatch, ModuleKind, MAX_INPUTS, MAX_OUTPUTS, MODULE_PARAMS};
use crate::wavetables::{level_for, table, tables, Wavetable};

/// The longest a Delay module holds.
const DELAY_SECONDS: f32 = 1.0;
const MIDDLE_C_HZ: f32 = 261.625_58;
/// How long a sample takes to come in and leave at the ends of what is
/// played, so neither clicks.
const SAMPLE_FADE_SECONDS: f32 = 0.002;
/// How long a Sampler's loop blends its end into its start.
const SAMPLE_LOOP_SECONDS: f64 = 0.01;
/// The most readings averaged for one frame of a transposed-up sample.
const SAMPLE_READINGS: usize = 8;
/// The Sampler's modes, as [`crate::grid::PLAY_NAMES`] lists them.
const LOOP: u8 = 1;
const REVERSE: u8 = 2;

type Signal = [f32; 2];
const SILENCE: Signal = [0.0; 2];

#[derive(Debug, Clone, Copy)]
struct Node {
    id: u8,
    kind: ModuleKind,
    params: [f32; MODULE_PARAMS],
    /// Which node and output feeds each input.
    inputs: [Option<(u8, u8)>; MAX_INPUTS],
    /// Which node and output moves each parameter, and how far.
    mods: [Option<(u8, u8, f32)>; MODULE_PARAMS],
}

/// A patch ready to play: its modules in the order they are computed.
#[derive(Debug, Clone)]
pub struct GridProgram {
    nodes: Vec<Node>,
    echoes_ring_out: bool,
    makes_sound_alone: bool,
    /// The sound of each node, for the Samplers that have one.
    samples: Vec<Option<Arc<DecodedAudio>>>,
    /// Built here, never on the audio thread; `None` with no Wavetable.
    tables: Option<&'static [Wavetable; table::COUNT]>,
}

impl GridProgram {
    pub fn new(patch: &GridPatch) -> Self {
        let patch = patch.sanitized();
        let order = patch.order();
        let place = |id: u8| {
            order
                .iter()
                .position(|&index| patch.modules[index].id == id)
                .and_then(|position| u8::try_from(position).ok())
        };
        let nodes: Vec<Node> = order
            .iter()
            .map(|&index| {
                let module = patch.modules[index];
                Node {
                    id: module.id,
                    kind: module.kind,
                    params: module.params,
                    inputs: std::array::from_fn(|input| {
                        patch
                            .cable_into(module.id, input as u8)
                            .and_then(|cable| Some((place(cable.from)?, cable.output)))
                    }),
                    mods: std::array::from_fn(|param| {
                        patch
                            .modulation(module.id, param)
                            .and_then(|held| Some((place(held.from)?, held.output, held.amount)))
                    }),
                }
            })
            .collect();
        let echoes_ring_out = echoes_ring_out(&nodes);
        let makes_sound_alone = makes_sound_alone(&nodes);
        let samples = nodes
            .iter()
            .map(|node| {
                let sound = patch.sample(node.id)?.audio.as_ref()?;
                Some(Arc::clone(&sound.audio))
            })
            .collect();
        let tables = nodes
            .iter()
            .any(|node| node.kind == ModuleKind::Wavetable)
            .then(tables);
        Self {
            nodes,
            echoes_ring_out,
            makes_sound_alone,
            samples,
            tables,
        }
    }

    /// Whether echoes ring on once the envelopes are done: there is a Delay,
    /// and every sound reaching the output was shaped by an envelope, so the
    /// voice falls silent on its own.
    pub fn echoes_ring_out(&self) -> bool {
        self.echoes_ring_out
    }

    /// Sets a module parameter while playing.
    pub fn set_param(&mut self, id: u8, param: usize, value: f32) -> bool {
        let Some(node) = self.nodes.iter_mut().find(|node| node.id == id) else {
            return false;
        };
        let Some(value) = node.kind.accepted(param, value) else {
            return false;
        };
        node.params[param] = value;
        true
    }

    pub fn param(&self, id: u8, param: usize) -> Option<f32> {
        let node = self.nodes.iter().find(|node| node.id == id)?;
        node.params.get(param).copied()
    }

    /// Sets how far a modulation swings its parameter while playing.
    pub fn set_amount(&mut self, id: u8, param: usize, amount: f32) -> bool {
        let held = self
            .nodes
            .iter_mut()
            .find(|node| node.id == id)
            .and_then(|node| node.mods.get_mut(param)?.as_mut());
        match held {
            Some(held) if amount.is_finite() => {
                held.2 = amount.clamp(-1.0, 1.0);
                true
            }
            _ => false,
        }
    }

    pub fn amount(&self, id: u8, param: usize) -> Option<f32> {
        let node = self.nodes.iter().find(|node| node.id == id)?;
        node.mods.get(param)?.map(|held| held.2)
    }

    /// Whether the patch sounds with nothing coming in and no key down.
    pub fn makes_sound_alone(&self) -> bool {
        self.makes_sound_alone
    }
}

/// What [`GridProgram::makes_sound_alone`] answers, for nodes in the order
/// they are computed: whether a signal born inside the patch reaches its
/// output. Silence coming in stays silent through the modules that only
/// shape what they are given.
fn makes_sound_alone(nodes: &[Node]) -> bool {
    let mut born: Vec<bool> = Vec::with_capacity(nodes.len());
    for node in nodes {
        let fed = |slot: usize| {
            node.inputs[slot].is_some_and(|(from, _)| born.get(usize::from(from)) == Some(&true))
        };
        let any_fed = (0..MAX_INPUTS).any(fed);
        born.push(match node.kind {
            ModuleKind::Oscillator
            | ModuleKind::Wavetable
            | ModuleKind::Sampler
            | ModuleKind::Noise
            | ModuleKind::Delay
            | ModuleKind::Envelope
            | ModuleKind::Adsr
            | ModuleKind::Lfo
            | ModuleKind::NoteIn
            | ModuleKind::Math
            | ModuleKind::Steps
            | ModuleKind::Clock
            | ModuleKind::Random
            | ModuleKind::Folder => true,
            ModuleKind::AudioIn => false,
            // What a modulator does to silence is still silence.
            ModuleKind::Amp => fed(0),
            _ => any_fed,
        });
    }
    nodes
        .iter()
        .zip(born)
        .any(|(node, born)| node.kind == ModuleKind::Output && born)
}

/// What [`GridProgram::echoes_ring_out`] answers, for nodes in the order they
/// are computed.
fn echoes_ring_out(nodes: &[Node]) -> bool {
    // Whether each node's signal can go on sounding with the key up.
    let mut endless = Vec::with_capacity(nodes.len());
    for node in nodes {
        let source = |slot: usize| node.inputs[slot].map(|(from, _)| usize::from(from));
        let fed = (0..MAX_INPUTS)
            .filter_map(source)
            .any(|from| endless.get(from) == Some(&true));
        let envelope = |from: usize| nodes.get(from).map(|n| n.kind).is_some_and(ModuleKind::is_envelope);
        // An Amp closed by its knob and opened by an envelope is as shaped.
        let enveloped = node.kind == ModuleKind::Amp
            && (source(1).is_some_and(envelope)
                || node.params[0] == 0.0
                    && node.mods[0].is_some_and(|(from, _, amount)| {
                        amount > 0.0 && envelope(usize::from(from))
                    }));
        endless.push(match node.kind {
            ModuleKind::Oscillator
            | ModuleKind::Wavetable
            | ModuleKind::Sampler
            | ModuleKind::Noise => true,
            ModuleKind::Output => false,
            _ => fed && !enveloped,
        });
    }
    let heard_endless = nodes.iter().any(|node| {
        node.kind == ModuleKind::Output
            && node.inputs[0].is_some_and(|(from, _)| endless[usize::from(from)])
    });
    !heard_endless && nodes.iter().any(|node| node.kind == ModuleKind::Delay)
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Release,
}

#[derive(Debug, Clone, Default)]
struct NodeState {
    phase: f32,
    /// The state of a filter, per side.
    ic1: Signal,
    ic2: Signal,
    level: f32,
    stage: Stage,
    release_step: f32,
    noise: u32,
    /// Only a Delay module has one.
    line: Vec<Signal>,
    write: usize,
    /// Where a Sampler reads, in frames of its file.
    position: f64,
    playing: bool,
    /// The gate a Sampler heard last.
    held: bool,
}

/// What a voice hears for one frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct GridInput {
    pub audio: Signal,
    /// Octaves from middle C.
    pub pitch: f32,
    pub gate: bool,
    pub velocity: f32,
}

pub struct GridVoice {
    states: Vec<NodeState>,
    outputs: Vec<[Signal; MAX_OUTPUTS]>,
    sample_rate: f32,
}

impl GridVoice {
    pub fn new(program: &GridProgram, sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let frames = (sample_rate * DELAY_SECONDS) as usize + 1;
        let states = program
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| NodeState {
                noise: 0x9E37_79B9 ^ (index as u32 + 1).wrapping_mul(2_654_435_761),
                line: if node.kind == ModuleKind::Delay {
                    vec![SILENCE; frames]
                } else {
                    Vec::new()
                },
                ..NodeState::default()
            })
            .collect();
        Self {
            states,
            outputs: vec![[SILENCE; MAX_OUTPUTS]; program.nodes.len()],
            sample_rate,
        }
    }

    pub fn reset(&mut self) {
        for state in &mut self.states {
            let mut line = std::mem::take(&mut state.line);
            line.fill(SILENCE);
            *state = NodeState {
                line,
                noise: state.noise,
                ..NodeState::default()
            };
        }
        self.outputs.fill([SILENCE; MAX_OUTPUTS]);
    }

    /// Starts a note over: envelopes, oscillators and filters, keeping what
    /// envelopes hold so a stolen voice does not click.
    pub fn restart(&mut self) {
        for state in &mut self.states {
            state.phase = 0.0;
            state.ic1 = SILENCE;
            state.ic2 = SILENCE;
            state.line.fill(SILENCE);
            state.write = 0;
            state.playing = false;
            state.held = false;
            // From the level held, so the attack is heard without a click.
            state.stage = Stage::Idle;
        }
    }

    /// Whether no envelope is still sounding. With no envelope at all, a
    /// sample played once is left to reach its end.
    pub fn envelopes_idle(&self, program: &GridProgram) -> bool {
        let nodes = || program.nodes.iter().zip(&self.states);
        let enveloped = nodes().any(|(node, _)| node.kind.is_envelope());
        nodes().all(|(node, state)| match node.kind {
            kind if kind.is_envelope() => state.stage == Stage::Idle,
            // A modulated Mode may be looping: not waited for either.
            ModuleKind::Sampler if !enveloped => {
                !state.playing || node.params[0] as u8 == LOOP || node.mods[0].is_some()
            }
            _ => true,
        })
    }

    /// Computes one frame and returns what the Output module hears.
    pub fn tick(&mut self, program: &GridProgram, input: &GridInput) -> Signal {
        let rate = self.sample_rate;
        let mut heard = SILENCE;
        for (index, node) in program.nodes.iter().enumerate() {
            let port = |slot: usize| {
                node.inputs[slot]
                    .map(|(from, output)| self.outputs[usize::from(from)][usize::from(output)])
            };
            let ports: [Option<Signal>; MAX_INPUTS] = std::array::from_fn(port);
            let state = &mut self.states[index];
            let mut p = node.params;
            for (param, held) in node.mods.iter().enumerate() {
                if let Some((from, output, amount)) = *held {
                    let signal = self.outputs[usize::from(from)][usize::from(output)][0];
                    p[param] = node.kind.modulated(param, p[param], signal * amount);
                }
            }
            let mut out = [SILENCE; MAX_OUTPUTS];
            match node.kind {
                ModuleKind::NoteIn => {
                    out[0] = [input.pitch; 2];
                    out[1] = [f32::from(u8::from(input.gate)); 2];
                    out[2] = [input.velocity; 2];
                }
                ModuleKind::AudioIn => out[0] = input.audio,
                ModuleKind::Oscillator => {
                    let bend = ports[0].map_or(0.0, |signal| signal[0]);
                    let octaves = input.pitch + bend + p[1] / 12.0 + p[2] / 1_200.0;
                    let step =
                        (MIDDLE_C_HZ * octaves.clamp(-10.0, 10.0).exp2() / rate).clamp(0.0, 0.49);
                    let offset = ports[1].map_or(0.0, |signal| signal[0]);
                    let phase = (state.phase + offset).rem_euclid(1.0);
                    out[0] = [wave(p[0], phase, step) * p[3]; 2];
                    state.phase = (state.phase + step).fract();
                }
                ModuleKind::Noise => {
                    let mut noise = state.noise;
                    noise ^= noise << 13;
                    noise ^= noise >> 17;
                    noise ^= noise << 5;
                    state.noise = noise;
                    out[0] = [(noise as f32 / u32::MAX as f32 * 2.0 - 1.0) * p[0]; 2];
                }
                ModuleKind::Filter => {
                    let source = ports[0].unwrap_or(SILENCE);
                    let modulation = ports[1].map_or(0.0, |signal| signal[0]);
                    let octaves = (modulation * p[3]).clamp(-12.0, 12.0);
                    let cutoff = (p[1] * octaves.exp2()).clamp(20.0, rate * 0.45);
                    let g = (PI * cutoff / rate).tan();
                    let k = 2.0 - 1.96 * p[2];
                    let a1 = 1.0 / (1.0 + g * (g + k));
                    let a2 = g * a1;
                    let a3 = g * a2;
                    for (side, &sample) in source.iter().enumerate() {
                        let v3 = sample - state.ic2[side];
                        let v1 = a1 * state.ic1[side] + a2 * v3;
                        let v2 = state.ic2[side] + a2 * state.ic1[side] + a3 * v3;
                        state.ic1[side] = finite(2.0 * v1 - state.ic1[side]);
                        state.ic2[side] = finite(2.0 * v2 - state.ic2[side]);
                        out[0][side] = match p[0] as u8 {
                            1 => v1,
                            2 => sample - k * v1 - v2,
                            _ => v2,
                        };
                    }
                }
                ModuleKind::Amp => {
                    let source = ports[0].unwrap_or(SILENCE);
                    let modulation = ports[1].unwrap_or([1.0; 2]);
                    out[0] = std::array::from_fn(|side| source[side] * modulation[side] * p[0]);
                }
                ModuleKind::Mixer => {
                    for (signal, level) in ports.iter().zip(p) {
                        if let Some(signal) = signal {
                            out[0][0] += signal[0] * level;
                            out[0][1] += signal[1] * level;
                        }
                    }
                }
                ModuleKind::Shaper => {
                    let source = ports[0].unwrap_or(SILENCE);
                    let scale = p[1] / p[0].tanh();
                    out[0] = std::array::from_fn(|side| (source[side] * p[0]).tanh() * scale);
                }
                ModuleKind::Delay => {
                    let source = ports[0].unwrap_or(SILENCE);
                    let length = state.line.len();
                    if length > 1 {
                        let delay = ((p[0] * 0.001 * rate) as usize).clamp(1, length - 1);
                        let echo = state.line[(state.write + length - delay) % length];
                        state.line[state.write] =
                            std::array::from_fn(|side| finite(source[side] + echo[side] * p[1]));
                        state.write = (state.write + 1) % length;
                        out[0] = std::array::from_fn(|side| {
                            source[side] * (1.0 - p[2]) + echo[side] * p[2]
                        });
                    }
                }
                ModuleKind::Envelope | ModuleKind::Adsr => {
                    // As the Sampler's: a released key closes a cabled gate too, so
                    // the voice it holds can end.
                    let gate = input.gate && ports[0].is_none_or(|signal| signal[0] > 0.5);
                    out[0] = [envelope(state, gate, p, rate); 2];
                }
                ModuleKind::Lfo => {
                    let value = p[3] + p[2] * wave(p[1], state.phase, 0.0);
                    out[0] = [value; 2];
                    state.phase = (state.phase + (p[0] / rate).clamp(0.0, 0.49)).fract();
                }
                ModuleKind::Math => {
                    let a = ports[0].unwrap_or(SILENCE);
                    let b = ports[1].unwrap_or([p[1]; 2]);
                    out[0] = std::array::from_fn(|side| match p[0] as u8 {
                        0 => a[side] + b[side],
                        1 => a[side] - b[side],
                        2 => a[side] * b[side],
                        _ => a[side].max(b[side]),
                    });
                }
                ModuleKind::Steps => {
                    let clock = ports[0].map_or(0.0, |signal| signal[0]);
                    // A clock already high as the note starts is not a step.
                    if state.write == 0 {
                        state.write = 1;
                    } else if clock > 0.5 && state.level <= 0.5 {
                        state.phase = (state.phase + 1.0) % MODULE_PARAMS as f32;
                    }
                    state.level = clock;
                    let step = (state.phase as usize).min(MODULE_PARAMS - 1);
                    out[0] = [p[step] / 12.0; 2];
                }
                ModuleKind::Clock => {
                    out[0] = [f32::from(u8::from(state.phase < p[1])); 2];
                    state.phase = (state.phase + (p[0] / rate).clamp(0.0, 0.49)).fract();
                }
                ModuleKind::Random => {
                    let clock = ports[0].map_or(0.0, |signal| signal[0]);
                    if clock > 0.5 && state.level <= 0.5 {
                        let mut noise = state.noise;
                        noise ^= noise << 13;
                        noise ^= noise >> 17;
                        noise ^= noise << 5;
                        state.noise = noise;
                        // The target is kept in `phase`, the value heard in `ic1`.
                        state.phase = (noise as f32 / u32::MAX as f32 * 2.0 - 1.0) * p[0];
                    }
                    state.level = clock;
                    let follow = (1.0 - p[1]).powi(3).clamp(0.000_05, 1.0);
                    state.ic1[0] += (state.phase - state.ic1[0]) * follow;
                    out[0] = [state.ic1[0]; 2];
                }
                ModuleKind::Slew => {
                    let source = ports[0].unwrap_or(SILENCE);
                    // One pole per direction: the time to cover most of a step.
                    let coefficient = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * rate).max(1.0)).exp();
                    for side in 0..2 {
                        let gap = source[side] - state.ic1[side];
                        let c = coefficient(if gap >= 0.0 { p[0] } else { p[1] });
                        state.ic1[side] = finite(state.ic1[side] + gap * c);
                        out[0][side] = state.ic1[side];
                    }
                }
                ModuleKind::Folder => {
                    let source = ports[0].unwrap_or(SILENCE);
                    out[0] = std::array::from_fn(|side| {
                        ((source[side] * p[0] + p[1]) * FRAC_PI_2).sin() * p[2]
                    });
                }
                ModuleKind::Crusher => {
                    let source = ports[0].unwrap_or(SILENCE);
                    // `write` counts the frames the held sample has lasted.
                    if state.write == 0 {
                        let levels = (p[0] - 1.0).exp2();
                        state.ic1 =
                            std::array::from_fn(|side| (source[side] * levels).round() / levels);
                    }
                    state.write = (state.write + 1) % (p[1].round().max(1.0) as usize);
                    out[0] = std::array::from_fn(|side| {
                        source[side] * (1.0 - p[2]) + state.ic1[side] * p[2]
                    });
                }
                ModuleKind::Pan => {
                    let source = ports[0].unwrap_or(SILENCE);
                    let modulation = ports[1].map_or(0.0, |signal| signal[0]);
                    let place = (p[0] + modulation * p[1]).clamp(-1.0, 1.0);
                    // Equal power, unity in the middle.
                    let angle = (place + 1.0) * PI / 4.0;
                    out[0] = [
                        source[0] * angle.cos() * SQRT_2,
                        source[1] * angle.sin() * SQRT_2,
                    ];
                }
                ModuleKind::Wavetable => {
                    let bend = ports[0].map_or(0.0, |signal| signal[0]);
                    let octaves = input.pitch + bend + p[2] / 12.0;
                    let step =
                        (MIDDLE_C_HZ * octaves.clamp(-10.0, 10.0).exp2() / rate).clamp(0.0, 0.49);
                    let offset = ports[1].map_or(0.0, |signal| signal[0]);
                    let place = p[1] + ports[2].map_or(0.0, |signal| signal[0]);
                    if let Some(tables) = program.tables {
                        let shape = &tables[(p[0] as usize).min(table::COUNT - 1)];
                        let level = level_for(f64::from(step));
                        out[0] = [shape.read(place, state.phase + offset, level) * p[3]; 2];
                    }
                    state.phase = (state.phase + step).fract();
                }
                ModuleKind::Sampler => {
                    // A cabled gate only opens while the key is down, or a Clock
                    // would play on long after it.
                    let gate = input.gate && ports[1].is_none_or(|signal| signal[0] > 0.5);
                    let bend = ports[0].map_or(0.0, |signal| signal[0]);
                    let octaves = input.pitch + bend + p[2] / 12.0;
                    if let Some(audio) = &program.samples[index] {
                        out[0] = sample_tick(state, audio, p, gate, octaves, rate);
                    }
                    state.held = gate;
                }
                ModuleKind::Split => {
                    let source = ports[0].unwrap_or(SILENCE);
                    out[0] = [source[0]; 2];
                    out[1] = [source[1]; 2];
                    let middle = (source[0] + source[1]) * 0.5;
                    out[2] = [middle; 2];
                }
                ModuleKind::Width => {
                    let source = ports[0].unwrap_or(SILENCE);
                    // Middle and sides: 0 keeps the middle alone, 1 is as it came.
                    let middle = (source[0] + source[1]) * 0.5;
                    let side = (source[0] - source[1]) * 0.5 * p[0];
                    out[0] = [(middle + side) * p[1], (middle - side) * p[1]];
                }
                ModuleKind::Merge => {
                    // Each side takes the middle of the signal cabled to it.
                    let side = |slot: usize| ports[slot].map_or(0.0, |s| (s[0] + s[1]) * 0.5);
                    out[0] = [side(0), side(1)];
                }
                ModuleKind::Output => {
                    let source = ports[0].unwrap_or(SILENCE);
                    heard = [finite(source[0] * p[0]), finite(source[1] * p[0])];
                }
            }
            self.outputs[index] = out.map(|signal| signal.map(finite));
        }
        heard
    }
}

/// One frame of a Sampler; `p` holds mode, start, tune and level. A rise of
/// the gate plays the file again.
fn sample_tick(
    state: &mut NodeState,
    audio: &DecodedAudio,
    p: [f32; MODULE_PARAMS],
    gate: bool,
    octaves: f32,
    rate: f32,
) -> Signal {
    let frames = audio.num_frames();
    if frames < 2 {
        return SILENCE;
    }
    let mode = p[0] as u8;
    let end = frames as f64;
    let start = (f64::from(p[1]) * end).clamp(0.0, end - 1.0);
    if gate && !state.held {
        state.playing = true;
        state.position = if mode == REVERSE { end - 1.0 } else { start };
    }
    if !state.playing {
        return SILENCE;
    }
    let at = state.position.clamp(0.0, end - 1.0);
    // The ends of what is played come in and leave softly.
    let file_rate = f64::from(audio.sample_rate.max(1));
    let fade = (f64::from(SAMPLE_FADE_SECONDS) * file_rate).min((end - start) / 4.0);
    // A loop's end is blended into its start, so it is left only once and
    // never dips to silence on the way round.
    let cross = if mode == LOOP {
        (SAMPLE_LOOP_SECONDS * file_rate)
            .min((end - start) / 4.0)
            .floor()
    } else {
        0.0
    };
    let gain = if fade >= 1.0 {
        let edge = if mode == LOOP {
            at - start
        } else {
            (at - start).min(end - 1.0 - at)
        };
        (edge / fade).clamp(0.0, 1.0) as f32
    } else {
        1.0
    };
    let step = file_rate / f64::from(rate) * f64::from(octaves.clamp(-10.0, 10.0).exp2());
    // Read faster than it was recorded, a sample folds its highs back down:
    // the frames passed over are averaged.
    let readings = (step.ceil() as usize).clamp(1, SAMPLE_READINGS);
    let way = if mode == REVERSE { -1.0 } else { 1.0 };
    let out = std::array::from_fn(|side| {
        let Some(channel) = audio
            .channels
            .get(side.min(audio.channels.len().saturating_sub(1)))
        else {
            return 0.0;
        };
        let read = |at: f64| {
            let at = at.clamp(0.0, end - 1.0);
            let into = at - (end - 1.0 - cross);
            if cross >= 1.0 && into > 0.0 {
                let weight = (into / cross).min(1.0) as f32;
                hermite(channel, at) * (1.0 - weight) + hermite(channel, start + into) * weight
            } else {
                hermite(channel, at)
            }
        };
        let sum: f32 = (0..readings)
            .map(|k| read(at + way * step * k as f64 / readings as f64))
            .sum();
        sum / readings as f32 * gain * p[3]
    });
    if mode == REVERSE {
        state.position -= step;
        state.playing = state.position >= start;
    } else {
        state.position += step;
        if state.position >= end - 1.0 {
            if mode == LOOP {
                // What was blended in has been heard already.
                let again = start + cross;
                let length = (end - 1.0 - again).max(1.0);
                state.position = again + (state.position - again).rem_euclid(length);
            } else {
                state.playing = false;
            }
        }
    }
    out
}

/// `channel` between its frames, on a curve through the four around `at`.
fn hermite(channel: &[f32], at: f64) -> f32 {
    let index = at as usize;
    let t = (at - index as f64) as f32;
    let get = |i: usize| channel.get(i).copied().unwrap_or(0.0);
    let (a, b, c, d) = (
        get(index.saturating_sub(1)),
        get(index),
        get(index + 1),
        get(index + 2),
    );
    let slope = 0.5 * (c - a);
    let bend = a - 2.5 * b + 2.0 * c - 0.5 * d;
    let twist = 0.5 * (d - a) + 1.5 * (b - c);
    ((twist * t + bend) * t + slope) * t + b
}

/// A sample no filter or delay can be poisoned by.
fn finite(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-64.0, 64.0)
    } else {
        0.0
    }
}

/// Smooths the step of a saw or square so it does not alias as much.
fn blep(phase: f32, step: f32) -> f32 {
    if step <= 0.0 {
        0.0
    } else if phase < step {
        let t = phase / step;
        t + t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

fn wave(shape: f32, phase: f32, step: f32) -> f32 {
    match shape as u8 {
        1 => 2.0 * phase - 1.0 - blep(phase, step),
        2 => {
            let square = if phase < 0.5 { 1.0 } else { -1.0 };
            square + blep(phase, step) - blep((phase + 0.5).fract(), step)
        }
        3 => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
        _ => (phase * TAU).sin(),
    }
}

/// An LFO's value, -1 to 1, `phase` cycles in: the shapes of [`WAVE_NAMES`]
/// without the smoothing audio needs, for modulators and their plots.
///
/// [`WAVE_NAMES`]: crate::grid::WAVE_NAMES
pub fn lfo_value(shape: f32, phase: f32) -> f32 {
    wave(shape, phase.rem_euclid(1.0), 0.0)
}

/// One frame of a linear ADSR; `p` holds attack, decay, sustain, release.
fn envelope(state: &mut NodeState, gate: bool, p: [f32; MODULE_PARAMS], rate: f32) -> f32 {
    let frames = |ms: f32| (ms * 0.001 * rate).max(1.0);
    match (gate, state.stage) {
        (true, Stage::Idle | Stage::Release) => state.stage = Stage::Attack,
        (false, Stage::Attack | Stage::Decay) => {
            state.stage = Stage::Release;
            state.release_step = state.level / frames(p[3]);
        }
        _ => {}
    }
    match state.stage {
        // Only reached with the gate down.
        Stage::Idle => state.level = 0.0,
        Stage::Attack => {
            state.level += 1.0 / frames(p[0]);
            if state.level >= 1.0 {
                state.level = 1.0;
                state.stage = Stage::Decay;
            }
        }
        // Decays to the sustain level and holds there.
        Stage::Decay => {
            state.level = (state.level - (1.0 - p[2]) / frames(p[1])).max(p[2]);
        }
        Stage::Release => {
            state.level -= state.release_step;
            if state.level <= 0.0 || state.release_step <= 0.0 {
                state.level = 0.0;
                state.stage = Stage::Idle;
            }
        }
    }
    state.level
}
