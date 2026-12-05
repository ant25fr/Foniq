//! `foniq-stem-worker --model M.onnx --input mix.wav --output DIR`
//!
//! Separates `mix.wav` with the model into `drums.wav`, `bass.wav`,
//! `vocals.wav` and `other.wav` in `DIR`, at the input's rate, in 32-bit
//! float. Prints `progress 0.42` lines as it goes and `done` at the end; an
//! error goes to the standard error, with a non-zero exit.

use std::io::Write;
use std::path::PathBuf;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::wav_depth::WavBitDepth;
use foniq_stem_worker::{foniq_order, model_shape, separate, OnnxRuntimeModel, MODEL_RATE};

/// FONIQ's stems, in its order, by file name.
const NAMES: [&str; 4] = ["drums", "bass", "vocals", "other"];

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn argument(name: &str) -> Result<PathBuf, String> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == name {
            return args
                .next()
                .map(PathBuf::from)
                .ok_or(format!("{name} needs a path"));
        }
    }
    Err(format!(
        "usage: foniq-stem-worker --model M.onnx --input mix.wav --output DIR (missing {name})"
    ))
}

fn run() -> Result<(), String> {
    let (model_path, input, output) = (
        argument("--model")?,
        argument("--input")?,
        argument("--output")?,
    );
    let (stems, segment) = model_shape(&model_path)?;
    let audio = foniq_audio_io::file_io::decode_audio_file(&input).map_err(|e| e.to_string())?;
    let rate = audio.sample_rate;
    let at_model = if rate == MODEL_RATE {
        audio
    } else {
        foniq_audio_io::file_io::resample_audio(&audio, MODEL_RATE).map_err(|e| e.to_string())?
    };
    // Stereo: a mono clip on both sides, the first two of more.
    let left = at_model
        .channels
        .first()
        .cloned()
        .ok_or("the clip has no audio")?;
    let right = at_model
        .channels
        .get(1)
        .cloned()
        .unwrap_or_else(|| left.clone());

    let mut model = OnnxRuntimeModel::load(&model_path)?;
    let mut stdout = std::io::stdout();
    let separated = separate(&mut model, stems, segment, &left, &right, &mut |done| {
        let _ = writeln!(stdout, "progress {done:.3}");
        let _ = stdout.flush();
    })?;
    let ordered = foniq_order(separated)?;

    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    for (name, [left, right]) in NAMES.into_iter().zip(ordered) {
        let stem = DecodedAudio {
            channels: vec![left, right],
            sample_rate: MODEL_RATE,
        };
        // Back at the clip's own rate.
        let stem = if rate == MODEL_RATE {
            stem
        } else {
            foniq_audio_io::file_io::resample_audio(&stem, rate).map_err(|e| e.to_string())?
        };
        let path = output.join(format!("{name}.wav"));
        foniq_audio_io::wav_encode::write_wav_file_as(&path, &stem, WavBitDepth::Float32)
            .map_err(|e| e.to_string())?;
    }
    println!("done");
    Ok(())
}
