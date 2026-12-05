//! What an ONNX model file declares, read without running it: its producer,
//! opset, inputs and outputs, and whether it has the shape of a stem
//! separator FONIQ could feed (a waveform in, one waveform per stem out).
//!
//! The file is protobuf. Only the few fields needed are decoded; everything
//! else, the weights included, is skipped by seeking, so a model of several
//! hundred megabytes is checked without being loaded.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// A tensor's dimension: a fixed size, or a name the model leaves open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dim {
    Fixed(i64),
    Named(String),
    Unknown,
}

impl std::fmt::Display for Dim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Dim::Fixed(size) => write!(f, "{size}"),
            Dim::Named(name) => write!(f, "{name}"),
            Dim::Unknown => write!(f, "?"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tensor {
    pub name: String,
    /// ONNX's element type: 1 is 32-bit float.
    pub element: i32,
    pub dims: Vec<Dim>,
}

impl Tensor {
    fn fixed(&self, index: usize) -> Option<i64> {
        match self.dims.get(index) {
            Some(Dim::Fixed(size)) => Some(*size),
            _ => None,
        }
    }
}

impl std::fmt::Display for Tensor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let dims: Vec<String> = self.dims.iter().map(Dim::to_string).collect();
        write!(f, "{} [{}]", self.name, dims.join(", "))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OnnxModel {
    pub ir_version: i64,
    pub producer: String,
    /// The default domain's operator set version.
    pub opset: Option<i64>,
    /// The graph's inputs that are not weights.
    pub inputs: Vec<Tensor>,
    pub outputs: Vec<Tensor>,
}

/// How a model would separate, if it can.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Separator {
    /// A waveform in, `[batch, channels, samples]`; one waveform per stem
    /// out, `[batch, stems, channels, samples]`, as Demucs-style exports do.
    Waveform {
        /// The stems out, when the file fixes their number; otherwise the
        /// first run tells (HT-Demucs exports leave every dimension named).
        stems: Option<usize>,
        channels: Option<usize>,
        /// The samples one run takes, when the model fixes it.
        segment: Option<usize>,
    },
    /// Not a shape FONIQ knows how to feed, and why.
    Unsupported(String),
}

const FLOAT: i32 = 1;

impl OnnxModel {
    pub fn read(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
        let length = file.metadata().map_err(|error| error.to_string())?.len();
        let mut reader = io::BufReader::new(file);
        parse_model(&mut reader, length).map_err(|error| format!("Not an ONNX model: {error}"))
    }

    /// Whether this model has the shape of a stem separator.
    pub fn separator(&self) -> Separator {
        if self.inputs.len() != 1 {
            return Separator::Unsupported(format!(
                "it takes {} inputs; FONIQ feeds one waveform (models that need a \
                 spectrogram computed outside them are not supported yet)",
                self.inputs.len()
            ));
        }
        let input = &self.inputs[0];
        if input.element != FLOAT || input.dims.len() != 3 {
            return Separator::Unsupported(format!(
                "its input {input} is not a float waveform [batch, channels, samples]"
            ));
        }
        let Some(output) = self
            .outputs
            .iter()
            .find(|output| output.element == FLOAT && output.dims.len() == 4)
        else {
            return Separator::Unsupported(
                "no output is a float [batch, stems, channels, samples]".into(),
            );
        };
        let stems = match output.dims.get(1) {
            Some(Dim::Fixed(stems)) if (2..=8).contains(stems) => Some(*stems as usize),
            Some(Dim::Fixed(_)) => {
                return Separator::Unsupported(format!(
                    "its output {output} does not hold between 2 and 8 stems"
                ))
            }
            _ => None,
        };
        let channels = input.fixed(1).map(|channels| channels as usize);
        if channels.is_some_and(|channels| channels > 2) {
            return Separator::Unsupported(format!("its input {input} has more than two channels"));
        }
        Separator::Waveform {
            stems,
            channels,
            segment: input
                .fixed(2)
                .filter(|size| *size > 0)
                .map(|size| size as usize),
        }
    }
}

// --- Protobuf, just enough of it -------------------------------------------

fn varint(reader: &mut impl Read) -> io::Result<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let mut byte = [0u8];
        reader.read_exact(&mut byte)?;
        value |= u64::from(byte[0] & 0x7f) << shift;
        if byte[0] & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "varint too long",
    ))
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

/// Reads fields until `end`, handing each to `field` with its number, wire
/// type, and the end of its payload for a length-delimited one.
fn fields<R: Read + Seek>(
    reader: &mut R,
    end: u64,
    mut field: impl FnMut(&mut R, u64, u8, u64) -> io::Result<bool>,
) -> io::Result<()> {
    while reader.stream_position()? < end {
        let key = varint(reader)?;
        let (number, wire) = (key >> 3, (key & 7) as u8);
        let payload_end = if wire == 2 {
            let length = varint(reader)?;
            let at = reader.stream_position()?;
            let payload_end = at.checked_add(length).ok_or_else(|| invalid("length"))?;
            if payload_end > end {
                return Err(invalid("a field runs past its message"));
            }
            payload_end
        } else {
            0
        };
        let used = field(reader, number, wire, payload_end)?;
        if !used {
            match wire {
                0 => {
                    varint(reader)?;
                }
                1 => {
                    reader.seek(SeekFrom::Current(8))?;
                }
                2 => {
                    reader.seek(SeekFrom::Start(payload_end))?;
                }
                5 => {
                    reader.seek(SeekFrom::Current(4))?;
                }
                _ => return Err(invalid("unsupported wire type")),
            }
        }
    }
    if reader.stream_position()? != end {
        return Err(invalid("a message overruns its length"));
    }
    Ok(())
}

fn string(reader: &mut impl Read, end_from: u64, end: u64) -> io::Result<String> {
    let length = end.saturating_sub(end_from);
    if length > 64 * 1024 {
        return Err(invalid("a name is too long"));
    }
    let mut bytes = vec![0u8; length as usize];
    reader.read_exact(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn parse_model<R: Read + Seek>(reader: &mut R, length: u64) -> io::Result<OnnxModel> {
    let mut model = OnnxModel::default();
    let mut saw_graph = false;
    fields(reader, length, |reader, number, wire, end| {
        match (number, wire) {
            (1, 0) => model.ir_version = varint(reader)? as i64,
            (2, 2) => {
                let at = reader.stream_position()?;
                model.producer = string(reader, at, end)?;
            }
            (7, 2) => {
                saw_graph = true;
                let (inputs, outputs, weights) = parse_graph(reader, end)?;
                model.inputs = inputs
                    .into_iter()
                    .filter(|input| !weights.contains(&input.name))
                    .collect();
                model.outputs = outputs;
            }
            (8, 2) => {
                let (domain, version) = parse_opset(reader, end)?;
                if domain.is_empty() || domain == "ai.onnx" {
                    model.opset = Some(version);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    if !saw_graph || model.ir_version <= 0 {
        return Err(invalid("no graph"));
    }
    Ok(model)
}

type Graph = (Vec<Tensor>, Vec<Tensor>, Vec<String>);

fn parse_graph<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<Graph> {
    let (mut inputs, mut outputs, mut weights) = (Vec::new(), Vec::new(), Vec::new());
    fields(reader, end, |reader, number, wire, end| {
        match (number, wire) {
            (5, 2) => weights.push(parse_weight_name(reader, end)?),
            (11, 2) => inputs.push(parse_value(reader, end)?),
            (12, 2) => outputs.push(parse_value(reader, end)?),
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok((inputs, outputs, weights))
}

/// A weight's name only (field 8 of TensorProto); its data is skipped.
fn parse_weight_name<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<String> {
    let mut name = String::new();
    fields(reader, end, |reader, number, wire, end| {
        if (number, wire) == (8, 2) {
            let at = reader.stream_position()?;
            name = string(reader, at, end)?;
            return Ok(true);
        }
        Ok(false)
    })?;
    Ok(name)
}

fn parse_value<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<Tensor> {
    let mut tensor = Tensor {
        name: String::new(),
        element: 0,
        dims: Vec::new(),
    };
    fields(reader, end, |reader, number, wire, end| {
        match (number, wire) {
            (1, 2) => {
                let at = reader.stream_position()?;
                tensor.name = string(reader, at, end)?;
            }
            // TypeProto, then its tensor_type.
            (2, 2) => fields(reader, end, |reader, number, wire, end| {
                if (number, wire) != (1, 2) {
                    return Ok(false);
                }
                fields(reader, end, |reader, number, wire, end| {
                    match (number, wire) {
                        (1, 0) => tensor.element = varint(reader)? as i32,
                        (2, 2) => tensor.dims = parse_shape(reader, end)?,
                        _ => return Ok(false),
                    }
                    Ok(true)
                })?;
                Ok(true)
            })?,
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok(tensor)
}

fn parse_shape<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<Vec<Dim>> {
    let mut dims = Vec::new();
    fields(reader, end, |reader, number, wire, end| {
        if (number, wire) != (1, 2) {
            return Ok(false);
        }
        let mut dim = Dim::Unknown;
        fields(reader, end, |reader, number, wire, end| {
            match (number, wire) {
                (1, 0) => dim = Dim::Fixed(varint(reader)? as i64),
                (2, 2) => {
                    let at = reader.stream_position()?;
                    dim = Dim::Named(string(reader, at, end)?);
                }
                _ => return Ok(false),
            }
            Ok(true)
        })?;
        dims.push(dim);
        Ok(true)
    })?;
    Ok(dims)
}

fn parse_opset<R: Read + Seek>(reader: &mut R, end: u64) -> io::Result<(String, i64)> {
    let (mut domain, mut version) = (String::new(), 0);
    fields(reader, end, |reader, number, wire, end| {
        match (number, wire) {
            (1, 2) => {
                let at = reader.stream_position()?;
                domain = string(reader, at, end)?;
            }
            (2, 0) => version = varint(reader)? as i64,
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    Ok((domain, version))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Protobuf written by hand, the way an exporter would.
    fn key(number: u64, wire: u8) -> Vec<u8> {
        encode(number << 3 | u64::from(wire))
    }

    fn encode(mut value: u64) -> Vec<u8> {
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

    fn bytes(number: u64, payload: &[u8]) -> Vec<u8> {
        let mut out = key(number, 2);
        out.extend(encode(payload.len() as u64));
        out.extend_from_slice(payload);
        out
    }

    fn number(field: u64, value: u64) -> Vec<u8> {
        let mut out = key(field, 0);
        out.extend(encode(value));
        out
    }

    fn value(name: &str, dims: &[Result<u64, &str>]) -> Vec<u8> {
        let mut shape = Vec::new();
        for dim in dims {
            let dimension = match dim {
                Ok(size) => number(1, *size),
                Err(name) => bytes(2, name.as_bytes()),
            };
            shape.extend(bytes(1, &dimension));
        }
        let mut tensor = number(1, 1);
        tensor.extend(bytes(2, &shape));
        let mut out = bytes(1, name.as_bytes());
        out.extend(bytes(2, &bytes(1, &tensor)));
        out
    }

    fn model(inputs: &[Vec<u8>], outputs: &[Vec<u8>], weights: &[(&str, usize)]) -> Vec<u8> {
        let mut graph = bytes(2, b"separator");
        // A node and weights to skip, one of them big.
        graph.extend(bytes(1, &bytes(4, b"Conv")));
        for (name, size) in weights {
            let mut weight = bytes(9, &vec![7u8; *size]);
            weight.extend(bytes(8, name.as_bytes()));
            graph.extend(bytes(5, &weight));
        }
        for input in inputs {
            graph.extend(bytes(11, input));
        }
        for output in outputs {
            graph.extend(bytes(12, output));
        }
        let mut out = number(1, 8);
        out.extend(bytes(2, b"pytorch"));
        out.extend(bytes(7, &graph));
        let mut opset = bytes(1, b"");
        opset.extend(number(2, 17));
        out.extend(bytes(8, &opset));
        out
    }

    fn read(file: &[u8]) -> Result<OnnxModel, String> {
        let mut cursor = io::Cursor::new(file);
        parse_model(&mut cursor, file.len() as u64).map_err(|e| e.to_string())
    }

    #[test]
    fn a_waveform_separator_is_read_and_recognised() {
        let file = model(
            &[
                value("mix", &[Ok(1), Ok(2), Err("samples")]),
                // An old exporter lists the weights as inputs too.
                value("conv.weight", &[Ok(48), Ok(2), Ok(8)]),
            ],
            &[value("stems", &[Ok(1), Ok(4), Ok(2), Err("samples")])],
            &[("conv.weight", 100_000)],
        );
        let model = read(&file).unwrap();
        assert_eq!(model.ir_version, 8);
        assert_eq!(model.producer, "pytorch");
        assert_eq!(model.opset, Some(17));
        assert_eq!(model.inputs.len(), 1, "{:?}", model.inputs);
        assert_eq!(model.inputs[0].to_string(), "mix [1, 2, samples]");
        assert_eq!(
            model.separator(),
            Separator::Waveform {
                stems: Some(4),
                channels: Some(2),
                segment: None
            }
        );
    }

    #[test]
    fn a_model_that_names_every_output_dimension_is_taken() {
        // As the HT-Demucs export does: `stems [Addstems_dim_0, ..._3]`.
        let file = model(
            &[value("mix", &[Ok(1), Ok(2), Ok(343_980)])],
            &[value(
                "stems",
                &[Err("d0"), Err("d1"), Err("d2"), Err("d3")],
            )],
            &[],
        );
        assert_eq!(
            read(&file).unwrap().separator(),
            Separator::Waveform {
                stems: None,
                channels: Some(2),
                segment: Some(343_980)
            }
        );
        let too_many = model(
            &[value("mix", &[Ok(1), Ok(2), Err("n")])],
            &[value("stems", &[Ok(1), Ok(40), Ok(2), Err("n")])],
            &[],
        );
        assert!(matches!(
            read(&too_many).unwrap().separator(),
            Separator::Unsupported(_)
        ));
    }

    #[test]
    fn other_models_are_told_apart_with_a_reason() {
        let spectrogram = model(
            &[
                value("mix", &[Ok(1), Ok(2), Ok(343_980)]),
                value("spec", &[Ok(1), Ok(4), Ok(2048), Ok(336)]),
            ],
            &[value("out", &[Ok(1), Ok(4), Ok(2), Ok(343_980)])],
            &[],
        );
        assert!(matches!(
            read(&spectrogram).unwrap().separator(),
            Separator::Unsupported(why) if why.contains("2 inputs")
        ));
        let classifier = model(
            &[value("image", &[Ok(1), Ok(3), Ok(224)])],
            &[value("labels", &[Ok(1), Ok(1000)])],
            &[],
        );
        assert!(matches!(
            read(&classifier).unwrap().separator(),
            Separator::Unsupported(_)
        ));
    }

    #[test]
    fn a_file_that_is_not_onnx_is_refused() {
        assert!(read(b"RIFF\x24\x00\x00\x00WAVEfmt ").is_err());
        assert!(read(b"").is_err());
        // A length that runs past the end.
        let mut broken = bytes(7, &[1, 2, 3]);
        broken.truncate(3);
        assert!(read(&broken).is_err());
    }
}
