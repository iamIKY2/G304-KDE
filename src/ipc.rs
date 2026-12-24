use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::config::AppConfig;
use crate::daemon::LiveState;
use crate::hidpp::features::{LedMode, PollingRate};
use crate::kde::kwin::AccelProfile;

/// Requests sent by GUI or CLI to the shared background `g304-kde daemon` over Unix socket.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcRequest {
    GetState,
    UpdateConfig { config: AppConfig },
    ActivatePreset { index: usize },
    CycleNextPreset,
    SetPollingRate { rate: PollingRate },
    SetLed { color: [u8; 3], mode: LedMode },
    SetHardwareDpi { dpi: u16 },
    SetKwin { accel: f64, profile: AccelProfile },
    RefreshTelemetry,
    TestOsd,
    Shutdown,
}

/// Responses returned by the shared `g304-kde daemon`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcResponse {
    State { state: LiveState },
    Ok { message: String, state: LiveState },
    Error { message: String },
}

/// Path to the per-user Unix domain socket (`$XDG_RUNTIME_DIR/g304-kde.sock` or `/tmp/g304-kde-<uid>.sock`).
pub fn socket_path() -> PathBuf {
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        let p = PathBuf::from(runtime_dir);
        if p.is_dir() {
            return p.join("g304-kde.sock");
        }
    }
    // SAFETY: `getuid` is always safe to call.
    let uid = unsafe { libc::getuid() };
    PathBuf::from(format!("/tmp/g304-kde-{uid}.sock"))
}

/// Bind the daemon's Unix domain socket, cleaning up any stale socket file first.
pub fn bind_server() -> Result<UnixListener> {
    let path = socket_path();
    if path.exists() {
        // Check if another live daemon is already listening on this socket
        if UnixStream::connect(&path).is_ok() {
            bail!(
                "Một phiên bản daemon g304-kde khác đã đang chạy tại {}",
                path.display()
            );
        }
        let _ = std::fs::remove_file(&path);
    }
    let listener = UnixListener::bind(&path)
        .with_context(|| format!("Không thể tạo Unix socket {}", path.display()))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Remove the Unix socket file on clean daemon shutdown.
pub fn cleanup_socket() {
    let path = socket_path();
    let _ = std::fs::remove_file(path);
}

/// Send a single request to a running `g304-kde daemon` and wait for its reply.
pub fn send_request(req: &IpcRequest) -> Result<IpcResponse> {
    let path = socket_path();
    let mut stream = UnixStream::connect(&path)
        .with_context(|| format!("Daemon g304-kde chưa chạy tại {}", path.display()))?;
    stream.set_read_timeout(Some(Duration::from_millis(1500)))?;
    stream.set_write_timeout(Some(Duration::from_millis(1000)))?;
    write_frame(&mut stream, req)?;
    read_frame(&mut stream)
}

/// Check if the shared background `g304-kde daemon` is currently reachable.
pub fn is_daemon_running() -> bool {
    matches!(send_request(&IpcRequest::GetState), Ok(IpcResponse::State { .. }))
}

pub fn write_frame<T: Serialize>(stream: &mut UnixStream, value: &T) -> Result<()> {
    let payload = toml::to_string(value)?;
    let bytes = payload.as_bytes();
    let len = bytes.len() as u32;
    stream.write_all(&len.to_le_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()?;
    Ok(())
}

pub fn read_frame<T: for<'de> Deserialize<'de>>(stream: &mut UnixStream) -> Result<T> {
    let mut len_buf = [0u8; 4];
    stream.read_exact(&mut len_buf)?;
    let len = u32::from_le_bytes(len_buf) as usize;
    if len == 0 || len > 512 * 1024 {
        bail!("Kích thước gói IPC không hợp lệ: {len}");
    }
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf)?;
    let text = String::from_utf8(buf)?;
    let parsed: T = toml::from_str(&text)?;
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_request_roundtrip_toml() {
        let req = IpcRequest::SetLed {
            color: [61, 174, 233],
            mode: LedMode::Breathing,
        };
        let encoded = toml::to_string(&req).expect("serialize");
        let decoded: IpcRequest = toml::from_str(&encoded).expect("deserialize");
        match decoded {
            IpcRequest::SetLed { color, mode } => {
                assert_eq!(color, [61, 174, 233]);
                assert_eq!(mode, LedMode::Breathing);
            }
            _ => panic!("unexpected variant"),
        }
    }

    #[test]
    fn ipc_shutdown_roundtrip_toml() {
        let encoded = toml::to_string(&IpcRequest::Shutdown).expect("serialize");
        let decoded: IpcRequest = toml::from_str(&encoded).expect("deserialize");
        assert!(matches!(decoded, IpcRequest::Shutdown));
    }
}
