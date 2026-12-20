//! The worker end to end with a real ONNX model run by ONNX Runtime: a tiny
//! one, written here, that gives each of four stems a copy of the mix.
#![allow(clippy::unwrap_used)] // integration test: a failed unwrap is the test failing


use std::path::Path;
use std::process::Command;

use foniq_core::audio_buffer::DecodedAudio;
use foniq_core::wav_depth::WavBitDepth;

fn varint(mut value: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            bytes.push(byte);
            return bytes;
        }
        bytes.push(byte | 0x80);
    }
}

fn field(number: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = varint(number << 3 | 2);
    out.extend(varint(payload.len() as u64));
    out.extend_from_slice(payload);
    out
}

fn number(field: u64, value: u64) -> Vec<u8> {
    let mut out = varint(field << 3);
    out.extend(varint(value));
    out
}

/// A float tensor value with these dimensions.
fn value(name: &str, dims: &[u64]) -> Vec<u8> {
    let shape: Vec<u8> = dims.iter().flat_map(|d| field(1, &number(1, *d))).collect();
    let mut tensor = number(1, 1);
    tensor.extend(field(2, &shape));
    let mut out = field(1, name.as_bytes());
    out.extend(field(2, &field(1, &tensor)));
    out
}

fn node(op: &str, inputs: &[&str], output: &str, attribute: Option<Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    for input in inputs {
        out.extend(field(1, input.as_bytes()));
    }
    out.extend(field(2, output.as_bytes()));
    out.extend(field(4, op.as_bytes()));
    if let Some(attribute) = attribute {
        out.extend(field(5, &attribute));
    }
    out
}

/// `mix [1, 2, n]` → Unsqueeze at 1 → Concat four times on axis 1 →
/// `stems [1, 4, 2, n]`.
fn copying_model(frames: u64) -> Vec<u8> {
    // The axes of Unsqueeze, an int64 tensor [1] holding 1.
    let mut axes = number(1, 1);
    axes.extend(number(2, 7));
    axes.extend(field(8, b"axes"));
    axes.extend(field(9, &1i64.to_le_bytes()));
    // Concat's axis attribute: an INT (type 2) named axis, value 1.
    let mut axis = field(1, b"axis");
    axis.extend(number(3, 1));
    axis.extend(number(20, 2));
    let mut graph = Vec::new();
    graph.extend(field(1, &node("Unsqueeze", &["mix", "axes"], "one", None)));
    graph.extend(field(
        1,
        &node("Concat", &["one", "one", "one", "one"], "stems", Some(axis)),
    ));
    graph.extend(field(2, b"copy"));
    graph.extend(field(5, &axes));
    graph.extend(field(11, &value("mix", &[1, 2, frames])));
    graph.extend(field(12, &value("stems", &[1, 4, 2, frames])));
    let mut model = number(1, 8);
    model.extend(field(2, b"foniq-test"));
    model.extend(field(7, &graph));
    let mut opset = field(1, b"");
    opset.extend(number(2, 13));
    model.extend(field(8, &opset));
    model
}

fn write_model(folder: &Path, frames: u64) -> std::path::PathBuf {
    let path = folder.join("copy.onnx");
    std::fs::write(&path, copying_model(frames)).unwrap();
    path
}

#[test]
fn onnx_runtime_runs_the_model_segment_by_segment() {
    let folder = tempfile::tempdir().unwrap();
    let path = write_model(folder.path(), 1_000);
    assert_eq!(foniq_stem_worker::model_shape(&path), Ok((Some(4), 1_000)));
    let mut model = foniq_stem_worker::OnnxRuntimeModel::load(&path).unwrap();
    let left: Vec<f32> = (0..4_321).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
    let right: Vec<f32> = (0..4_321).map(|i| (i as f32 * 0.02).sin() * 0.5).collect();
    let stems =
        foniq_stem_worker::separate(&mut model, None, 1_000, &left, &right, &mut |_| {}).unwrap();
    // Every stem is a copy of the mix: the model's share, less three
    // quarters of the mix's mean (each stem keeps a quarter of it, so the
    // four add up to the mix).
    let mean = left
        .iter()
        .zip(&right)
        .map(|(l, r)| f64::from(0.5 * (l + r)))
        .sum::<f64>() as f32
        / left.len() as f32;
    for stem in &stems {
        for i in 0..left.len() {
            assert!((stem[0][i] - (left[i] - 0.75 * mean)).abs() < 1e-4, "{i}");
            assert!((stem[1][i] - (right[i] - 0.75 * mean)).abs() < 1e-4, "{i}");
        }
    }
}

#[test]
fn the_worker_writes_four_stems_at_the_clips_rate() {
    let folder = tempfile::tempdir().unwrap();
    let model = write_model(folder.path(), 2_048);
    // Mono at 48 kHz: put on both sides, taken to 44.1 kHz and back.
    let input = folder.path().join("mix.wav");
    let mix = DecodedAudio {
        channels: vec![(0..24_000)
            .map(|i| (i as f32 * std::f32::consts::TAU * 440.0 / 48_000.0).sin() * 0.3)
            .collect()],
        sample_rate: 48_000,
    };
    foniq_audio_io::wav_encode::write_wav_file_as(&input, &mix, WavBitDepth::Float32).unwrap();
    let output = folder.path().join("stems");
    let run = Command::new(env!("CARGO_BIN_EXE_foniq-stem-worker"))
        .args(["--model".as_ref(), model.as_os_str()])
        .args(["--input".as_ref(), input.as_os_str()])
        .args(["--output".as_ref(), output.as_os_str()])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(
        run.status.success(),
        "{said} {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(
        said.contains("progress 1.000") && said.trim_end().ends_with("done"),
        "{said}"
    );
    for name in ["drums", "bass", "vocals", "other"] {
        let stem = foniq_audio_io::file_io::decode_audio_file(&output.join(format!("{name}.wav")))
            .unwrap();
        assert_eq!(stem.sample_rate, 48_000);
        assert_eq!(stem.channels.len(), 2);
        let length = stem.channels[0].len();
        assert!(length.abs_diff(24_000) < 64, "{name}: {length}");
        // A copy of the mix, the resampling aside.
        let middle = 12_000;
        assert!(
            (stem.channels[1][middle] - mix.channels[0][middle]).abs() < 0.02,
            "{name}"
        );
    }
    // A model that is not one is refused with a reason.
    let refused = Command::new(env!("CARGO_BIN_EXE_foniq-stem-worker"))
        .args(["--model".as_ref(), input.as_os_str()])
        .args(["--input".as_ref(), input.as_os_str()])
        .args(["--output".as_ref(), output.as_os_str()])
        .output()
        .unwrap();
    assert!(!refused.status.success());
    assert!(!refused.stderr.is_empty());
}
