# FONIQ

A free and open source DAW for electronic music, written in Rust.

[Download the latest release](https://github.com/ant25fr/Foniq/releases/latest) 

FONIQ is built around **Perform**, **Arrange** and **Mix**. Jam out a tune in
Perform, polish the arrangement in Arrange, then focus on the mix. Capture
records a live performance into the arrangement so you can edit it afterwards.

![Perform as a session view: a column of clips per track, scenes on the right, a mixer under each column and the selected clip in the piano roll](docs/perform-clips.png)

## Perform

Perform is a clip launcher: every track has its own column of clips, sharing
your project's tracks, instruments, effects and mixer. You edit a clip with the
same editor you use in Arrange.

- **Clips mode** launches, copies, pastes and drags clips, records a take into
  the selected cell with F4, and Play picks up whatever was playing when you
  stopped
- **Launch options** per track, which any clip can override: the boundary a
  launch waits for, and a mode. Play starts from the top, Legato picks up
  where the outgoing clip had reached, and At End waits for it to finish
- **Swing** modelled on the MPC2000XL, set per track and per clip

A project made with the former Sections opens as clips, one row per Section.

The pad grid works from the computer keyboard, so you do not need a MIDI
controller to start. A controller plays the selected instrument track, or the
armed one, through as many input ports as you enable.

## Arrange

Arrange is the linear timeline, and it is where a performance lands. **Capture**
records an entire performance, clip launches, live playing, mutes and
automation gestures, and writes it here as ordinary clips and automation lanes
you can edit afterwards. Captured material keeps no reference back to its
launcher clips, so editing one later never rewrites a take you already
recorded.

![Arrange: the second drop of the Northern Signal demo, with the lead's folded synth, its EQ and its Duck below](docs/arrange-capture.png)

Everything Capture writes is material you could have drawn by hand, so the rest
of Arrange applies to it unchanged:

- **Multi-track editing** for audio and MIDI, with clip
  drag/resize/split/join, left and right trims, duplicate, time selection, and
  an overview minimap. A dropped clip overwrites what it lands on, a plain
  click never nudges a clip, and undo keeps playback running
- **Snapping** to an adaptive grid that follows the zoom, measured from the
  edge you drag, with magnetic pull towards nearby clips and markers
- **Automation clips** that move, copy and repeat a stretch of a lane
- **Convert to MIDI**: the drum hits or the melody of an audio clip become notes
  on a new track
- **Clip loops** set apart from the clip's length, and a looped clip extends
  backwards as well as forwards
- A pinned ruler and minimap, zoom to selection, and resizable track heights
- **Audio recording** from a soundcard input or the output of an instrument
  track, with the waveform drawn while the take is recorded
- **Soundcard settings** for choosing the audio backend, input/output device,
  sample rate and buffer size. Windows builds support WASAPI and ASIO;
  macOS uses CoreAudio and Linux uses ALSA. Projects and audio files at
  another sample rate are converted on load, so clips stay on their bars and
  play at their pitch
- **Warping** with automatic BPM detection and high-quality time stretching
  through Signalsmith Stretch. Warped clips follow the project BPM
- **Audio clip editing** with fades and crossfades on curves, reverse,
  transient detection, and slicing at transients or Warp markers, including
  straight into a Drum Rack
- **Piano roll** with draw and select modes, multi-note editing, velocity,
  quantize, and adaptive snap grids
- **Automation** for track, device and plugin parameters, on tracks, buses,
  sends and master

## Mix

Mix is a real console rather than a row of faders. Every channel has its own
EQ, the master is an actual channel, and the device rack below follows the
selected one. Drag the divider between them to give the strips or the rack
more room.

![Mix: channel strips with EQ and sends above, and the Visual Mix placing every track by pan and level](docs/mix.png)

- **Channel strips** with a four-band EQ, named sends, pan, a fader with a dB
  scale, LED metering, mute and solo
- **Move channels together**: select a set with Ctrl-click, Shift-click or
  Ctrl+A, and their faders, pans, sends, mutes and solos move as one
- **Buses, returns and sends**, and a real master channel rather than a
  summing shortcut
- **Built-in instruments**: subtractive, wavetable, FM and hybrid synths, a
  plucked string, mallets, synthesised analog drums, a sampler, and a drum
  rack with four banks of 16 pads, a Sampler on every pad, and 808 and 909 kits
- **Built-in effects**: EQ, filter, delay, echo, reverb, drive, saturator,
  tape, vinyl, cabinet, exciter, bitcrush, compressor, multiband dynamics,
  true-peak limiter, maximizer, ducking, gate, auto-pan, phaser, chorus,
  flanger, microshift, stereo widener, pitch shifter, ring modulator,
  frequency shifter, vocoder, gain, the Spyglass analyser, and effect racks
  with macros and parallel chains
- **Plugin hosting**: VST3 and CLAP instruments and effects with native GUIs,
  sandboxed plugin scanning, and state persisted in your project

## Everything else

- **Themes**: 20 built in, dark and light, from Charcoal to Porcelain, and
  your own saved alongside them
- **Sample browser** with local library indexing, RAW and WARP
  audition, automatic tempo sync, looping and a waveform playhead
- **Project save/load and autosave**, with undo, redo and WAV, FLAC or MP3
  export from the master bus, whose loudness is metered in LUFS
- **MIDI**: several input ports or the computer keyboard, notes with the
  sustain pedal, recording with replace or overdub, step input, and MIDI learn
  to put controllers on mixer and device parameters. The pitch wheel, the
  modulation wheel and aftertouch play the built-in pitched instruments and
  reach VST3 and CLAP plugins too. Only notes are recorded, and program changes
  are ignored
- Real-time safe audio engine: lock-free and allocation-free in the audio
  callback

## Status

v1.1.0.
Linux is the primary development platform; macOS and
Windows build and pass CI on every change but get less hands-on testing.
Projects save to a self-contained versioned `.foniq` container (earlier `.fon`, `.vzp`
and JSON projects still open). The project format is frozen: a project saved by
one version opens in every later one, opening never rewrites the file, and a
project from a newer version is refused untouched instead of being read halfway.
Changes to the format go through a tested migration; see
[docs/PROJECT_FORMAT.md](docs/PROJECT_FORMAT.md). The application itself is still
early software.

## Building

You need a Rust toolchain (stable, 1.92 or newer) and, for the time-stretcher's C++ build,
a C++ compiler and libclang.

Linux additionally needs:

```sh
sudo apt install libasound2-dev libudev-dev libdbus-1-dev
```

Windows ASIO builds use a checksum-pinned copy of Steinberg's SDK. Set it up
in the same PowerShell session before running Cargo:

```powershell
./scripts/setup_asio_sdk.ps1
```

Then:

```sh
cargo run --release
```

Open `assets/demo.foniq` (File, then Open) to hear and see something immediately.
`assets/demo-dnb.foniq` is a longer dark Drum and Bass piece using only the
built-in instruments and effects. `assets/demo-liquid.foniq` is a second one,
bright and anthemic, and `assets/demo-jumpup.foniq` a dark, hard jump-up one.
`assets/demo-halcyon.foniq` is a long melodic one in F major at 175 BPM.
`assets/demo-perform.foniq` holds that last piece as Clips and scenes to play
in Perform. `assets/demo-anthem.foniq` is a melodic piece, a lead hook over
layered basses, and `assets/demo-meridian.foniq` another, a sung lead line in
C minor over rolling basses. Three more leave Drum and Bass:
`assets/demo-lofi.foniq` (a swung, worn Lofi beat under electric piano and
vibraphone, in the rain), `assets/demo-psytrance.foniq` (a rolling bass and an
acid line opening over 145 BPM) and `assets/demo-minimal.foniq` (a dry Minimal
groove, a dub chord thrown into its echo). Two Exotic Trap pieces follow:
`assets/demo-trap-bazaar.foniq` (140 BPM, a sliding 808 under an oud, a flute and a
choir cloud) and `assets/demo-trap-minaret.foniq` (132 BPM, triplet hats and bells).
`assets/demo-throne.foniq` is an Exotic Trap set to play in Perform: six scenes
at 140 BPM, short brass hits over a decaying 808 and a sung line made from the
vowel wavetable.

## Architecture

FONIQ is a Cargo workspace:

| Crate | Purpose |
|-------|---------|
| `foniq-core` | Shared types: tracks, clips, MIDI, IDs, Perform primitives |
| `foniq-engine` | Real-time audio engine (lock-free, allocation-free callback) |
| `foniq-audio-io` | Device I/O via cpal, realtime thread priority |
| `foniq-dsp` | Effects and time-stretching |
| `foniq-instruments` | Built-in synth, sampler, drum rack |
| `foniq-plugin-host` | VST3 and CLAP hosting, sandboxed scanning |
| `foniq-project` | Project file format: self-contained `.foniq`, legacy JSON |
| `foniq-ui` | The app: iced GUI, domain modules, message router |

The UI is organized into domain modules (transport, arrangement, perform, piano
roll, devices, browser, project, view), each owning its own state and messages
and unit-tested without the GUI. The UI thread and audio thread communicate
over lock-free ring buffers, and the engine owns two clock domains so a live
performance and the Arrangement cursor stay independent.

For the full tour, threading model, message flow, and how Perform, plugins,
projects, and warping work, see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Contributing

Issues and pull requests are welcome. CI must stay green on Linux, macOS, and
Windows: `cargo test --workspace`, and Clippy with `-D warnings` over
`--all-targets`, so lints apply to test code too. `foniq-plugin-host` is
deliberately excluded from `--all-targets`; its tests drive the VST3 vtable ABI
where a redundant-looking cast can be load-bearing on another target.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

FONIQ is derived from [vibez](https://github.com/alexanderwanyoike/vibez),
written by Alexander Wanyoike and released under GPL-3.0-or-later; its
copyright stays with its authors, and the commit history records who wrote
what.

Windows ASIO builds link Steinberg's ASIO SDK under its GPLv3 option, which is
compatible with FONIQ's GPL-3.0-or-later licence. The release build downloads
one checksum-pinned copy from Steinberg's official SDK endpoint. ASIO is a
trademark of Steinberg Media Technologies GmbH.

MP3 export builds in [LAME](https://lame.sourceforge.io/) under the LGPL,
through the `mp3lame-encoder` and `mp3lame-sys` crates; FLAC export uses
`flacenc` (Apache-2.0).

The packages ship Microsoft's [ONNX Runtime](https://github.com/microsoft/onnxruntime)
(MIT) beside the stem separation worker, fetched from Microsoft's own wheel
with a pinned checksum (`scripts/fetch_onnxruntime.py`); its licence and
notices come with it. Unlike the build `ort` downloads, it runs on processors
without AVX2.

<sub>This one's for you Mum 🥲 I miss you.</sub>
