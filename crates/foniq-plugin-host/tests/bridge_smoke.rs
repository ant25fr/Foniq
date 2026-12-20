#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
//! Smoke test for the `foniq-plugin-bridge` subprocess: it must answer
//! control requests, refuse to load a nonexistent plugin WITHOUT dying,
//! refuse shared audio memory it cannot map, and exit cleanly on Quit. A real crashing plugin would kill the bridge process;
//! the parent side treats that as "device bypassed" (see bridge/child.rs).

use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use foniq_plugin_host::bridge::protocol::*;

/// A frame the bridge sent: its kind, sequence number and payload.
type Frame = (u8, u64, Vec<u8>);

fn spawn_bridge() -> (
    std::process::Child,
    std::process::ChildStdin,
    mpsc::Receiver<Frame>,
) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_foniq-host-bridge"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn foniq-plugin-bridge");
    let stdin = child.stdin.take().unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(Some(f)) = read_frame(&mut stdout) {
            if tx.send((f.kind(), f.seq(), f.payload().to_vec())).is_err() {
                break;
            }
        }
    });
    (child, stdin, rx)
}

fn recv_control(rx: &mpsc::Receiver<Frame>) -> ControlFrame {
    let (kind, _seq, payload) = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("bridge answers in time");
    assert_eq!(kind, KIND_CONTROL, "expected a control frame");
    serde_json::from_slice(&payload).expect("valid control frame")
}

#[test]
fn bridge_load_failure_stays_alive_and_quits_cleanly() {
    let (mut child, mut stdin, rx) = spawn_bridge();

    let load = ControlFrame::Request {
        seq: 1,
        req: BridgeRequest::Load {
            format: "clap".to_string(),
            path: if cfg!(windows) {
                "C:\\definitely\\missing\\nope.clap".to_string()
            } else {
                "/definitely/missing/nope.clap".to_string()
            },
            uid: "00000000000000000000000000000000".to_string(),
            is_instrument_hint: false,
            sample_rate: 44_100.0,
            max_buffer_size: 512,
            state: None,
        },
    };
    stdin
        .write_all(&encode_control(&load))
        .expect("write load frame");
    stdin.flush().unwrap();
    match recv_control(&rx) {
        ControlFrame::Response { seq, result } => {
            assert_eq!(seq, 1);
            assert!(result.is_err(), "loading a missing plugin must fail");
        }
        other => panic!("expected response, got {other:?}"),
    }

    // Shared memory that is not there is refused, not fatal.
    let attach = ControlFrame::Request {
        seq: 4,
        req: BridgeRequest::AttachAudio {
            path: "/definitely/missing/audio".to_string(),
        },
    };
    stdin.write_all(&encode_control(&attach)).unwrap();
    stdin.flush().unwrap();
    match recv_control(&rx) {
        ControlFrame::Response { seq, result } => {
            assert_eq!(seq, 4);
            assert!(result.is_err(), "missing memory must be refused");
        }
        other => panic!("expected response, got {other:?}"),
    }

    // Control still works after all that.
    let get = ControlFrame::Request {
        seq: 2,
        req: BridgeRequest::GetParams,
    };
    stdin.write_all(&encode_control(&get)).unwrap();
    stdin.flush().unwrap();
    match recv_control(&rx) {
        ControlFrame::Response { seq, result } => {
            assert_eq!(seq, 2);
            assert!(result.is_err(), "no plugin loaded -> param request fails");
        }
        other => panic!("expected response, got {other:?}"),
    }

    // Quit: bridge answers and exits with code 0.
    let quit = ControlFrame::Request {
        seq: 3,
        req: BridgeRequest::Quit,
    };
    stdin.write_all(&encode_control(&quit)).unwrap();
    stdin.flush().unwrap();
    match recv_control(&rx) {
        ControlFrame::Response { seq, result } => {
            assert_eq!(seq, 3);
            assert!(result.is_ok());
        }
        other => panic!("expected response, got {other:?}"),
    }
    let status = child.wait().expect("bridge exits");
    assert!(status.success(), "bridge exits cleanly on Quit: {status}");
}
