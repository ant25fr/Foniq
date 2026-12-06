//! Running a stem separation model over a whole clip.
//!
//! A Demucs-style model takes a stereo waveform of a fixed number of
//! samples at 44.1 kHz and returns one waveform per stem. A clip is longer:
//! it is normalised as Demucs does (by the mean and spread of its mono
//! mix), cut into segments that overlap by a quarter, each run through the
//! model, and the results laid back with triangular weights so the joins do
//! not show. The stems then take FONIQ's order: drums, bass, vocals, other.

use std::path::Path;

use foniq_dsp::onnx_model::{OnnxModel, Separator};

/// The rate Demucs-style models are trained at.
pub const MODEL_RATE: u32 = 44_100;
/// The segment a model that leaves its length open is given: Demucs's.
pub const DEFAULT_SEGMENT: usize = 343_980;

/// One stem: its left and right.
pub type Stereo = [Vec<f32>; 2];

/// Something that separates one segment.
pub trait Model {
    /// `input` holds the left then the right of `frames` frames; the answer
    /// holds, stem by stem, a left then a right of as many frames.
    fn run(&mut self, input: &[f32], frames: usize) -> Result<Vec<f32>, String>;
}

/// Separates `left` and `right`, already at the model's rate, into `stems`
/// with a model that takes `segment` frames at a time; a model whose file
/// leaves the count open (`None`) gives it with its first answer.
/// `progress` hears the share done.
pub fn separate(
    model: &mut dyn Model,
    stems: Option<usize>,
    segment: usize,
    left: &[f32],
    right: &[f32],
    progress: &mut dyn FnMut(f32),
) -> Result<Vec<Stereo>, String> {
    let length = left.len().min(right.len());
    if stems == Some(0) || segment < 4 {
        return Err(format!("the model takes {segment} frames a run, too few"));
    }
    if length == 0 {
        return Ok(vec![[Vec::new(), Vec::new()]; stems.unwrap_or(0)]);
    }
    // Demucs normalises by the mono mix's mean and spread.
    let mono = |i: usize| 0.5 * (left[i] + right[i]);
    let mean = (0..length).map(|i| f64::from(mono(i))).sum::<f64>() / length as f64;
    let variance = (0..length)
        .map(|i| (f64::from(mono(i)) - mean).powi(2))
        .sum::<f64>()
        / length as f64;
    let spread = variance.sqrt().max(1e-8);
    let (mean, spread) = (mean as f32, spread as f32);

    let hop = (segment * 3 / 4).max(1);
    let starts: Vec<usize> = (0..).map(|k| k * hop).take_while(|&s| s < length).collect();
    // Triangular weights: a join is a crossfade.
    let weight: Vec<f32> = (0..segment)
        .map(|i| (i + 1).min(segment - i) as f32)
        .collect();
    let mut stems = stems;
    let mut sums: Vec<Stereo> = Vec::new();
    let mut weights = vec![0.0f32; length];
    let mut input = vec![0.0f32; 2 * segment];
    for (done, &start) in starts.iter().enumerate() {
        let frames = segment.min(length - start);
        input.fill(0.0);
        for i in 0..frames {
            input[i] = (left[start + i] - mean) / spread;
            input[segment + i] = (right[start + i] - mean) / spread;
        }
        let output = model.run(&input, segment)?;
        let count = *stems.get_or_insert(output.len() / (2 * segment));
        if !(2..=8).contains(&count) || output.len() != count * 2 * segment {
            return Err(format!(
                "the model answered {} values, not 2 to 8 stereo stems of {segment} frames",
                output.len()
            ));
        }
        if sums.is_empty() {
            sums = vec![[vec![0.0f32; length], vec![0.0f32; length]]; count];
        }
        for i in 0..frames {
            weights[start + i] += weight[i];
        }
        for (stem, sum) in sums.iter_mut().enumerate() {
            for (channel, sum) in sum.iter_mut().enumerate() {
                let at = (stem * 2 + channel) * segment;
                for i in 0..frames {
                    let value = output[at + i];
                    if !value.is_finite() {
                        return Err("the model answered a value that is not a number".into());
                    }
                    sum[start + i] += value * weight[i];
                }
            }
        }
        progress((done + 1) as f32 / starts.len() as f32);
    }
    let count = sums.len().max(1) as f32;
    for stem in &mut sums {
        for channel in stem.iter_mut() {
            for (value, weight) in channel.iter_mut().zip(&weights) {
                *value = *value / weight.max(1e-12) * spread + mean / count;
            }
        }
    }
    Ok(sums)
}

/// The model's stems in FONIQ's order: drums, bass, vocals, other. Demucs
/// gives drums, bass, other, vocals, and the six-stem model guitar and
/// piano after them, which join Other.
pub fn foniq_order(mut stems: Vec<Stereo>) -> Result<[Stereo; 4], String> {
    match stems.len() {
        4 | 6 => {
            let extras: Vec<Stereo> = stems.drain(4..).collect();
            let [drums, bass, mut other, vocals]: [Stereo; 4] =
                stems.try_into().map_err(|_| "four stems".to_string())?;
            for extra in extras {
                for (channel, add) in other.iter_mut().zip(extra) {
                    for (value, more) in channel.iter_mut().zip(add) {
                        *value += more;
                    }
                }
            }
            Ok([drums, bass, vocals, other])
        }
        count => Err(format!(
            "the model gives {count} stems; FONIQ knows Demucs's 4 and 6"
        )),
    }
}

/// What the worker needs of a model file: its stem count, when the file
/// fixes it, and its segment.
pub fn model_shape(path: &Path) -> Result<(Option<usize>, usize), String> {
    let model = OnnxModel::read(path)?;
    match model.separator() {
        Separator::Waveform { stems, segment, .. } => {
            Ok((stems, segment.unwrap_or(DEFAULT_SEGMENT)))
        }
        Separator::Unsupported(why) => Err(format!("FONIQ could not feed this model: {why}")),
    }
}

/// ONNX Runtime linked in: its prebuilt library uses AVX2 on x86-64 and
/// would stop the process on an older processor, so it is refused first.
#[cfg(not(feature = "system-ort"))]
fn runtime() -> Result<ort::environment::EnvironmentBuilder, String> {
    #[cfg(target_arch = "x86_64")]
    if !std::arch::is_x86_feature_detected!("avx2") {
        return Err(NO_AVX2.to_string());
    }
    Ok(ort::init())
}

/// What the worker says on a processor without AVX2.
pub const NO_AVX2: &str = "this processor lacks AVX2, which the ONNX Runtime built into \
     this foniq-stem-worker needs; use a worker built with the default `system-ort` feature, \
     with Microsoft's ONNX Runtime next to it";

/// ONNX Runtime loaded at run time from where `system_runtime` finds it.
#[cfg(feature = "system-ort")]
fn runtime() -> Result<ort::environment::EnvironmentBuilder, String> {
    let path = system_runtime().ok_or(
        "no ONNX Runtime found: put Microsoft's library next to foniq-stem-worker \
         (scripts/fetch_onnxruntime.py), install it (Debian: libonnxruntime1.21) \
         or give its path in ORT_DYLIB_PATH",
    )?;
    ort::init_from(&path).map_err(|error| format!("{}: {error}", path.display()))
}

/// The ONNX Runtime to load: `ORT_DYLIB_PATH`, else the first found next to
/// the worker, in `../lib/foniq` (the `.deb`), or in the system's folders.
#[cfg(feature = "system-ort")]
fn system_runtime() -> Option<std::path::PathBuf> {
    if let Some(path) = std::env::var_os("ORT_DYLIB_PATH").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let mut folders: Vec<std::path::PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
    {
        folders.push(dir.join("../lib/foniq"));
        folders.push(dir);
    }
    folders.extend(
        [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
            "/usr/lib64",
            "/usr/lib",
            "/usr/local/lib",
            "/opt/homebrew/lib",
        ]
        .map(std::path::PathBuf::from),
    );
    folders.iter().find_map(|folder| {
        let entries = std::fs::read_dir(folder).ok()?;
        let mut found: Vec<std::path::PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.file_name()
                    .and_then(|file| file.to_str())
                    .is_some_and(is_runtime_library)
            })
            .collect();
        // The plain name first, then versions in order.
        found.sort();
        found.into_iter().next()
    })
}

/// `libonnxruntime.so`, `libonnxruntime.so.1.21`, `libonnxruntime.1.21.dylib`,
/// but not `libonnxruntime_providers_shared.so`.
#[cfg_attr(not(feature = "system-ort"), allow(dead_code))]
fn is_runtime_library(file: &str) -> bool {
    let stem = format!("{}onnxruntime.", std::env::consts::DLL_PREFIX);
    let suffix = std::env::consts::DLL_SUFFIX;
    file.starts_with(&stem) && (file.ends_with(suffix) || file.contains(&format!("{suffix}.")))
}

/// A model run by ONNX Runtime.
pub struct OnnxRuntimeModel {
    session: ort::session::Session,
    input: String,
    /// The output holding the stems: the first of rank 4.
    output: usize,
}

impl OnnxRuntimeModel {
    pub fn load(path: &Path) -> Result<Self, String> {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let environment = runtime()?
            .with_name("foniq-stem-worker")
            .build()
            .map_err(|error| error.to_string())?;
        let builder =
            ort::session::Session::builder(&environment).map_err(|error| error.to_string())?;
        let mut builder = builder
            .with_intra_threads(threads)
            .map_err(|error| error.to_string())?;
        let session = builder
            .commit_from_file(path)
            .map_err(|error| error.to_string())?;
        let input = session
            .inputs()
            .first()
            .map(|outlet| outlet.name().to_string())
            .ok_or("the model has no input")?;
        let model = OnnxModel::read(path)?;
        let output = model
            .outputs
            .iter()
            .position(|output| output.dims.len() == 4)
            .ok_or("no output holds the stems")?;
        Ok(Self {
            session,
            input,
            output,
        })
    }
}

impl Model for OnnxRuntimeModel {
    fn run(&mut self, input: &[f32], frames: usize) -> Result<Vec<f32>, String> {
        let tensor = ort::value::Tensor::from_array(([1usize, 2, frames], input.to_vec()))
            .map_err(|error| error.to_string())?;
        let outputs = self
            .session
            .run(ort::inputs![self.input.as_str() => tensor])
            .map_err(|error| error.to_string())?;
        let (_, values) = outputs[self.output]
            .try_extract_tensor::<f32>()
            .map_err(|error| error.to_string())?;
        Ok(values.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model that gives every stem a share of the mix.
    struct Shares(Vec<f32>);

    impl Model for Shares {
        fn run(&mut self, input: &[f32], frames: usize) -> Result<Vec<f32>, String> {
            assert_eq!(input.len(), 2 * frames);
            Ok(self
                .0
                .iter()
                .flat_map(|share| input.iter().map(move |x| x * share))
                .collect())
        }
    }

    #[test]
    fn only_the_runtime_library_itself_is_taken() {
        let (pre, suf) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        assert!(is_runtime_library(&format!("{pre}onnxruntime{suf}")));
        assert!(is_runtime_library(&format!("{pre}onnxruntime{suf}.1.21")));
        assert!(is_runtime_library(&format!("{pre}onnxruntime.1.21{suf}")));
        assert!(!is_runtime_library(&format!(
            "{pre}onnxruntime_providers_shared{suf}"
        )));
        assert!(!is_runtime_library(&format!("{pre}onnxruntime.1.21.txt")));
    }

    #[test]
    fn segments_join_without_a_seam_and_the_normalisation_is_undone() {
        let length = 10_007;
        let left: Vec<f32> = (0..length)
            .map(|i| (i as f32 * 0.013).sin() * 0.4 + 0.05)
            .collect();
        let right: Vec<f32> = (0..length)
            .map(|i| (i as f32 * 0.021).cos() * 0.3)
            .collect();
        let mut model = Shares(vec![0.1, 0.2, 0.3, 0.4]);
        let mut seen = Vec::new();
        let stems = separate(&mut model, Some(4), 1_000, &left, &right, &mut |done| {
            seen.push(done)
        })
        .unwrap();
        assert_eq!(seen.last(), Some(&1.0));
        assert_eq!(seen.len(), 14, "{seen:?}");
        // The stems add up to the mix, everywhere, joins included.
        for i in 0..length {
            let left_sum: f32 = stems.iter().map(|stem| stem[0][i]).sum();
            let right_sum: f32 = stems.iter().map(|stem| stem[1][i]).sum();
            assert!(
                (left_sum - left[i]).abs() < 1e-4,
                "{i}: {left_sum} {}",
                left[i]
            );
            assert!((right_sum - right[i]).abs() < 1e-4, "{i}");
        }
    }

    #[test]
    fn a_model_that_leaves_its_stems_open_gives_them_with_its_first_answer() {
        let signal: Vec<f32> = (0..2_500).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        let mut model = Shares(vec![0.25; 4]);
        let stems = separate(&mut model, None, 1_000, &signal, &signal, &mut |_| {}).unwrap();
        assert_eq!(stems.len(), 4);
        for i in 0..signal.len() {
            let sum: f32 = stems.iter().map(|stem| stem[0][i]).sum();
            assert!((sum - signal[i]).abs() < 1e-4, "{i}");
        }
        // An answer that is no whole number of stereo stems is refused.
        struct Odd;
        impl Model for Odd {
            fn run(&mut self, _: &[f32], frames: usize) -> Result<Vec<f32>, String> {
                Ok(vec![0.0; 3 * frames])
            }
        }
        assert!(separate(&mut Odd, None, 100, &signal, &signal, &mut |_| {}).is_err());
    }

    #[test]
    fn an_empty_clip_gives_no_stems_rather_than_a_crash() {
        let mut model = Shares(vec![0.5; 4]);
        let stems = separate(&mut model, None, 100, &[], &[], &mut |_| {}).unwrap();
        assert!(stems.is_empty());
    }

    #[test]
    fn demucs_order_becomes_foniqs_and_six_stems_fold_into_other() {
        let stem = |value: f32| [vec![value], vec![value]];
        let four = foniq_order((0..4).map(|n| stem(n as f32)).collect()).unwrap();
        assert_eq!(four.map(|s| s[0][0]), [0.0, 1.0, 3.0, 2.0]);
        let six = foniq_order((0..6).map(|n| stem(n as f32)).collect()).unwrap();
        assert_eq!(six.map(|s| s[1][0]), [0.0, 1.0, 3.0, 2.0 + 4.0 + 5.0]);
        assert!(foniq_order(vec![stem(0.0); 5]).is_err());
    }

    #[test]
    fn a_model_answering_the_wrong_size_or_garbage_is_reported() {
        struct Short;
        impl Model for Short {
            fn run(&mut self, _: &[f32], _: usize) -> Result<Vec<f32>, String> {
                Ok(vec![0.0; 3])
            }
        }
        let signal = vec![0.1f32; 500];
        assert!(separate(&mut Short, Some(4), 100, &signal, &signal, &mut |_| {}).is_err());
        struct NotANumber;
        impl Model for NotANumber {
            fn run(&mut self, _: &[f32], frames: usize) -> Result<Vec<f32>, String> {
                Ok(vec![f32::NAN; 8 * frames])
            }
        }
        assert!(separate(&mut NotANumber, Some(4), 100, &signal, &signal, &mut |_| {}).is_err());
    }
}
