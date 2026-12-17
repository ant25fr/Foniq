//! Control protocol between the DAW and a `foniq-plugin-bridge` subprocess.
//! Audio, notes and parameter changes cross shared memory instead.
//!
//! One framed stream in each direction over the child's stdin/stdout:
//!
//! ```text
//! [u32 LE len][u8 kind][3 pad][u64 seq][payload]   len = 12 + payload.len()
//! ```
//!
//! `KIND_CONTROL` (1): payload is a JSON [`ControlFrame`]. Requests and
//! responses are matched by `seq`; the child may also emit unsolicited
//! [`BridgeEvent`]s.

use std::io::{self, Read};

use serde::{Deserialize, Serialize};

pub const KIND_CONTROL: u8 = 1;

const MAX_FRAME: u32 = 64 * 1024 * 1024;
/// Bytes after the 4-byte length field: kind + 3 pad + seq.
const HEADER_REST: usize = 12;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ControlFrame {
    Request {
        seq: u64,
        req: BridgeRequest,
    },
    Response {
        seq: u64,
        result: Result<BridgeResponse, String>,
    },
    Event(BridgeEvent),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BridgeRequest {
    /// Load + initialize one plugin. Runs entirely inside the bridge
    /// process, so a crashing factory kills only the bridge.
    Load {
        format: String,
        path: String,
        uid: String,
        is_instrument_hint: bool,
        sample_rate: f64,
        max_buffer_size: u32,
        state: Option<Vec<u8>>,
    },
    Prepare {
        sample_rate: f64,
        max_buffer_size: u32,
    },
    /// Map the shared audio memory at `path`.
    AttachAudio {
        path: String,
    },
    Activate,
    Deactivate,
    /// Restart a plugin that asked for it, as after a change of latency.
    Reconfigure,
    /// Every parameter's current value.
    GetParams,
    SaveState,
    LoadState {
        data: Vec<u8>,
    },
    OpenGui {
        width: u32,
        height: u32,
    },
    Quit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BridgeResponse {
    Loaded {
        name: String,
        is_instrument: bool,
        has_gui: bool,
        latency: u32,
        descriptors: Vec<ParamDescriptorWire>,
        values: Vec<f32>,
        external_inputs: Vec<foniq_core::routing::ExternalInputDescriptor>,
    },
    Unit,
    Reconfigured {
        latency: u32,
        external_inputs: Vec<foniq_core::routing::ExternalInputDescriptor>,
    },
    Params(Vec<f32>),
    Bool(bool),
    State(Option<Vec<u8>>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BridgeEvent {
    /// The user closed the bridge's plugin window.
    GuiClosed,
}

/// Serializable copy of `foniq_core::effect::ParamDescriptor` (which borrows
/// `&'static str`, so it is not serde-able directly).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParamDescriptorWire {
    pub name: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: String,
}

impl From<&foniq_core::effect::ParamDescriptor> for ParamDescriptorWire {
    fn from(d: &foniq_core::effect::ParamDescriptor) -> Self {
        Self {
            name: d.name.to_string(),
            min: wire_f32(d.min),
            max: wire_f32(d.max),
            default: wire_f32(d.default),
            unit: d.unit.to_string(),
        }
    }
}

/// The wire speaks JSON, which cannot spell a non-finite number: `serde_json`
/// would write `null` and the receiving end would fail to decode the whole
/// frame, declaring the plugin crashed. One bad value crosses as zero.
pub fn wire_f32(value: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

// ── Frames ──

/// A received frame. The valid bytes are `len` of the backing buffer.
pub struct Frame {
    buf: Vec<u64>,
    len: usize,
}

impl Frame {
    fn bytes(&self) -> &[u8] {
        // SAFETY: `buf` is a live `Vec<u64>`, so its bytes are initialised and `buf.len() * 8`
        // stays inside the allocation; `u8` has no alignment need.
        unsafe { std::slice::from_raw_parts(self.buf.as_ptr().cast::<u8>(), self.buf.len() * 8) }
    }
    pub fn kind(&self) -> u8 {
        self.bytes()[0]
    }
    pub fn seq(&self) -> u64 {
        let mut seq = [0u8; 8];
        seq.copy_from_slice(&self.bytes()[4..12]);
        u64::from_le_bytes(seq)
    }
    /// Payload bytes (after the 16-byte frame header).
    pub fn payload(&self) -> &[u8] {
        &self.bytes()[HEADER_REST..self.len]
    }
}

pub fn encode_frame(kind: u8, seq: u64, payload: &[u8]) -> Vec<u8> {
    let len = (HEADER_REST + payload.len()) as u32;
    let mut out = Vec::with_capacity(4 + len as usize);
    out.extend_from_slice(&len.to_le_bytes());
    out.push(kind);
    out.extend_from_slice(&[0u8; 3]);
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn encode_control(frame: &ControlFrame) -> Vec<u8> {
    let seq = match frame {
        ControlFrame::Request { seq, .. } | ControlFrame::Response { seq, .. } => *seq,
        ControlFrame::Event(_) => 0,
    };
    // The frames are plain data; were one ever refused, the peer reads an
    // empty payload and drops it, as it does any frame it cannot parse.
    let payload = serde_json::to_vec(frame).unwrap_or_default();
    encode_frame(KIND_CONTROL, seq, &payload)
}

/// Read one frame. Returns `Ok(None)` on clean EOF before any byte.
pub fn read_frame(r: &mut impl Read) -> io::Result<Option<Frame>> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len < HEADER_REST || len as u64 > MAX_FRAME as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("bad frame len {len}"),
        ));
    }
    let words = len.div_ceil(8);
    let mut buf = vec![0u64; words];
    // SAFETY: `buf` is a freshly allocated `Vec<u64>` of `words` elements, so `words * 8` bytes
    // are in bounds and initialised (zeroed); `u8` has no alignment need.
    let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), words * 8) };
    r.read_exact(&mut bytes[..len])?;
    Ok(Some(Frame { buf, len }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trip() {
        let frame = encode_frame(KIND_CONTROL, 42, b"hello");
        let mut slice = &frame[..];
        let f = read_frame(&mut slice).unwrap().unwrap();
        assert_eq!(f.kind(), KIND_CONTROL);
        assert_eq!(f.seq(), 42);
        assert_eq!(f.payload(), b"hello");
    }

    #[test]
    fn clean_eof_is_none() {
        let mut empty: &[u8] = &[];
        assert!(read_frame(&mut empty).unwrap().is_none());
    }

    #[test]
    fn control_round_trip() {
        let frame = ControlFrame::Request {
            seq: 7,
            req: BridgeRequest::Prepare {
                sample_rate: 48_000.0,
                max_buffer_size: 512,
            },
        };
        let bytes = encode_control(&frame);
        let mut slice = &bytes[..];
        let f = read_frame(&mut slice).unwrap().unwrap();
        assert_eq!(f.kind(), KIND_CONTROL);
        assert_eq!(f.seq(), 7);
        let decoded: ControlFrame = serde_json::from_slice(f.payload()).unwrap();
        match decoded {
            ControlFrame::Request { seq, req } => {
                assert_eq!(seq, 7);
                assert!(matches!(
                    req,
                    BridgeRequest::Prepare {
                        max_buffer_size: 512,
                        ..
                    }
                ));
            }
            _ => panic!("expected request"),
        }
    }

    #[test]
    fn a_non_finite_param_value_crosses_the_wire_without_killing_the_decode() {
        // A plugin reporting NaN or an infinity must not take the bridge
        // down: the raw response would serialise to `null` and fail to
        // decode. Sanitised, the whole frame round-trips.
        let raw = BridgeResponse::Params(vec![1.0, f32::NAN, f32::INFINITY, -0.5]);
        let sanitised = match raw {
            BridgeResponse::Params(values) => {
                BridgeResponse::Params(values.iter().copied().map(wire_f32).collect())
            }
            _ => panic!("expected params"),
        };
        let bytes = serde_json::to_vec(&sanitised).expect("sanitised frame serialises");
        let decoded: BridgeResponse =
            serde_json::from_slice(&bytes).expect("sanitised frame decodes");
        match decoded {
            BridgeResponse::Params(values) => {
                assert_eq!(
                    values,
                    vec![1.0, 0.0, 0.0, -0.5],
                    "non-finite cross as zero"
                )
            }
            _ => panic!("expected params"),
        }

        let descriptor = ParamDescriptorWire::from(&foniq_core::effect::ParamDescriptor {
            name: "Bad",
            min: f32::NAN,
            max: f32::INFINITY,
            default: f32::NAN,
            unit: "",
        });
        assert_eq!(
            (descriptor.min, descriptor.max, descriptor.default),
            (0.0, 0.0, 0.0)
        );
    }
}
