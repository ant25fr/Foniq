//! `foniq-cli`: a project, a list of commands, a saved project.
//!
//! ```text
//! foniq-cli song.als --command '{"command":"set_bpm","bpm":128}' --save song.foniq
//! echo '{"command":"add_track","name":"Bass"}' | foniq-cli song.foniq --stdin --save song.foniq
//! foniq-cli song.mid --info
//! foniq-cli song.foniq --play 30 --from 16 --loop 16,32
//! tail -f edits.jsonl | foniq-cli song.foniq --play 600 --live
//! foniq-cli song.foniq -c '{"command":"render","path":"song.wav"}'
//! ```
//!
//! Each command prints one line of JSON: the reply, or `{"error": "..."}`.
//! The exit code is 0 when every command worked, 1 when one was refused, 2 for
//! a bad command line or a file that does not open. A project that fails to
//! save is a refused command (exit 1). `--save` writes nothing when a command
//! was refused. A file saved over is first copied to its `Backup` folder.
//! `render` writes the Arrange to a `.wav`, `.flac` or `.mp3` through the
//! engine's own mixer, with no sound device.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;

use foniq_session::{LiveReply, LiveSession, ProjectSession, Transport, TransportCommand};

const USAGE: &str = "usage: foniq-cli <project> [--rate HZ] [--info] [--command JSON]... [--stdin] [--save PATH]\n\
    [--play SECONDS [--from BEATS] [--loop START,END] [--metronome] [--live] [--dry]]\n\
    commands (JSON, \"command\" names them): undo, redo, set_name, set_bpm, add_track,\n\
    add_midi_track, remove_track, rename_track, move_track, set_track_gain/pan/mute/solo,\n\
    set_track_instrument, set_instrument_param, set_sampler_source, set_drum_pad, add_master_effect,\n    set_master_effect_param, add_effect, remove_effect, set_effect_param/bypass,\n\
    add_note_clip, remove_note_clip, add_note, remove_note, clear_notes, generate_notes,\n\
    save, save_as, render";

struct Arguments {
    project: PathBuf,
    rate: u32,
    info: bool,
    commands: Vec<String>,
    stdin: bool,
    save: Option<PathBuf>,
    play: Option<f64>,
    live: bool,
    dry: bool,
    from: f64,
    looped: Option<(f64, f64)>,
    metronome: bool,
}

fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Arguments, String> {
    let mut arguments = arguments.into_iter();
    let mut parsed = Arguments {
        project: PathBuf::new(),
        rate: 48_000,
        info: false,
        commands: Vec::new(),
        stdin: false,
        save: None,
        play: None,
        live: false,
        dry: false,
        from: 0.0,
        looped: None,
        metronome: false,
    };
    let mut project = None;
    while let Some(argument) = arguments.next() {
        let mut value = |flag: &str| {
            arguments
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        match argument.as_str() {
            "--info" => parsed.info = true,
            "--stdin" => parsed.stdin = true,
            "--command" | "-c" => parsed.commands.push(value("--command")?),
            "--save" => parsed.save = Some(PathBuf::from(value("--save")?)),
            "--rate" => {
                parsed.rate = value("--rate")?
                    .parse()
                    .ok()
                    .filter(|rate| (8_000..=384_000).contains(rate))
                    .ok_or("--rate wants a sample rate between 8000 and 384000")?;
            }
            "--dry" => parsed.dry = true,
            "--live" => parsed.live = true,
            "--metronome" => parsed.metronome = true,
            "--play" => {
                parsed.play = Some(
                    value("--play")?
                        .parse()
                        .ok()
                        .filter(|seconds: &f64| {
                            seconds.is_finite() && (0.0..=3600.0).contains(seconds)
                        })
                        .ok_or("--play wants a number of seconds, 0 to 3600")?,
                );
            }
            "--from" => {
                parsed.from = value("--from")?
                    .parse()
                    .ok()
                    .filter(|beats: &f64| beats.is_finite() && *beats >= 0.0)
                    .ok_or("--from wants a position in beats")?;
            }
            "--loop" => {
                let text = value("--loop")?;
                parsed.looped = Some(
                    text.split_once(',')
                        .and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))
                        .ok_or("--loop wants START,END in beats")?,
                );
            }
            "--help" | "-h" => return Err(String::new()),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            path if project.is_none() => project = Some(PathBuf::from(path)),
            _ => return Err("only one project can be opened".into()),
        }
    }
    parsed.project = project.ok_or("no project given")?;
    Ok(parsed)
}

fn run(arguments: Arguments) -> Result<ExitCode, String> {
    let opened = ProjectSession::open(&arguments.project, arguments.rate)
        .map_err(|error| format!("cannot open {}: {error}", arguments.project.display()))?;
    for note in opened.notes() {
        eprintln!("note: {note}");
    }
    let mut live = LiveSession::new(opened);

    if arguments.info {
        let session = live.session();
        let project = &session.project;
        let info = serde_json::json!({
            "name": project.name,
            "bpm": project.bpm,
            "format": session.format().map(|format| format!("{format:?}")),
            "tracks": project.tracks.iter().map(|track| serde_json::json!({
                "name": track.name,
                "gain": track.gain,
                "pan": track.pan,
                "mute": track.mute,
                "solo": track.solo,
                "instrument": track.instrument.map(|kind| format!("{kind:?}")),
                "effects": track.effects.iter().map(|e| format!("{:?}", e.effect_type)).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "note_clips": project.arrange.note_clips.iter().map(|clip| serde_json::json!({
                "name": clip.name,
                "track": project.tracks.iter().position(|t| t.id == clip.track_id),
                "position_beats": clip.position_beats,
                "duration_beats": clip.duration_beats,
                "notes": clip.notes.len(),
            })).collect::<Vec<_>>(),
            "audio_clips": project.arrange.clips.len(),
        });
        println!("{info}");
    }

    let mut commands = arguments.commands;
    // Commands come in while it plays; with nothing to play they are read
    // as `--stdin` reads them, not left unread.
    let while_playing = arguments.live && arguments.play.is_some();
    let live_input = while_playing.then(spawn_stdin_reader);
    if (arguments.stdin || arguments.live) && !while_playing {
        for line in std::io::stdin().lock().lines() {
            let line = line.map_err(|error| format!("cannot read the commands: {error}"))?;
            if !line.trim().is_empty() {
                commands.push(line);
            }
        }
    }
    let mut refused = false;
    for command in &commands {
        refused |= !answer(live.apply_json(command));
    }
    if let (Some(seconds), false) = (arguments.play, refused) {
        let options = PlayOptions {
            seconds,
            dry: arguments.dry,
            from: arguments.from,
            looped: arguments.looped,
            metronome: arguments.metronome,
        };
        if let Err(message) = play(&mut live, &options, live_input.as_ref()) {
            println!("{}", serde_json::json!({ "error": message }));
            refused = true;
        }
    }
    // A list of commands that did not all run is not what was asked for: the
    // file is left as it was.
    if let Some(destination) = arguments.save.filter(|_| !refused) {
        let saved = live.apply(foniq_session::ProjectCommand::SaveAs { path: destination });
        refused |= !answer(saved.map(LiveReply::Project).map_err(|e| e.to_string()));
    }
    if live.session().is_dirty() && !refused {
        eprintln!("note: the project changed and was not saved (no --save)");
    }
    Ok(if refused {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

/// Prints a reply or an error as one line of JSON; whether it was a reply.
fn answer(result: Result<LiveReply, String>) -> bool {
    match result {
        Ok(reply) => {
            println!("{}", serde_json::to_string(&reply).unwrap_or_default());
            true
        }
        Err(error) => {
            println!("{}", serde_json::json!({ "error": error }));
            false
        }
    }
}

/// Lines of the standard input, read on a thread of their own so that playing
/// never waits for them.
fn spawn_stdin_reader() -> std::sync::mpsc::Receiver<String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if !line.trim().is_empty() && sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

struct PlayOptions {
    seconds: f64,
    dry: bool,
    from: f64,
    looped: Option<(f64, f64)>,
    metronome: bool,
}

/// Plays the project for `seconds`, printing where the playhead is every half
/// second. With `input` (`--live`), commands arriving on it are applied as
/// they come and heard at once. With `dry` there is no sound device: the
/// engine is run by hand, at the pace of the loop.
fn play(
    live: &mut LiveSession,
    options: &PlayOptions,
    input: Option<&std::sync::mpsc::Receiver<String>>,
) -> Result<(), String> {
    const STEP_FRAMES: usize = 2_400; // 50 ms at 48 kHz
    let rate = if options.dry {
        48_000
    } else {
        Transport::default_device_rate().map_err(|error| error.to_string())?
    };
    let transport = live.start_transport(rate).map_err(|e| e.to_string())?;
    for warning in transport.warnings() {
        eprintln!("note: {warning}");
    }
    if !options.dry {
        transport.open_device(None).map_err(|e| e.to_string())?;
    }
    let mut send = |command: TransportCommand| {
        live.apply_transport(command)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    send(TransportCommand::Seek {
        beats: options.from,
    })?;
    if let Some((start, end)) = options.looped {
        send(TransportCommand::SetLoop { start, end })?;
    }
    if options.metronome {
        send(TransportCommand::Metronome { on: true })?;
    }
    send(TransportCommand::Play)?;

    let started = std::time::Instant::now();
    let (mut frames, total) = (0usize, (options.seconds * f64::from(rate)) as usize);
    let mut next_print = 0.0;
    let elapsed = |frames: usize| {
        if options.dry {
            frames as f64 / f64::from(rate)
        } else {
            started.elapsed().as_secs_f64()
        }
    };
    while elapsed(frames) < options.seconds {
        while let Some(line) = input.and_then(|input| input.try_recv().ok()) {
            answer(live.apply_json(&line));
        }
        if options.dry {
            let step = STEP_FRAMES.min(total - frames);
            if let Some(transport) = live.transport() {
                transport.pump(step).map_err(|e| e.to_string())?;
            }
            frames += step;
            if step == 0 {
                break;
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let now = elapsed(frames);
        if now >= next_print && !options.dry {
            next_print = now + 0.5;
            if let Some(transport) = live.transport() {
                println!(
                    "{}",
                    serde_json::to_string(&transport.state()).unwrap_or_default()
                );
            }
        }
    }
    let Some(transport) = live.transport() else {
        return Ok(());
    };
    if options.dry {
        println!(
            "{}",
            serde_json::to_string(&transport.state()).unwrap_or_default()
        );
    }
    let _ = transport.apply(TransportCommand::Stop);
    if transport.dropouts() > 0 {
        eprintln!("note: {} dropout(s)", transport.dropouts());
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments = match parse(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(message) => {
            if !message.is_empty() {
                eprintln!("{message}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    run(arguments).unwrap_or_else(|message| {
        eprintln!("{message}");
        ExitCode::from(2)
    })
}
