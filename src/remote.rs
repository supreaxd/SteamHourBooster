//! SupBoost Remote Protocol v1 — PC side transport.
//!
//! The PC connects to the phone over TCP with TLS. The phone uses a self-signed
//! certificate, so the usual CA chain is replaced by certificate pinning: the
//! SHA-256 fingerprint of the leaf certificate is captured during the first
//! (pairing) connection, shown to the user and stored in `remote_devices.json`
//! together with the phone token. Every later connection installs a custom
//! [`rustls`] verifier that only accepts the exact pinned fingerprint.
//!
//! Framing is a 4-byte big-endian length prefix followed by UTF-8 JSON. All
//! network work runs on a dedicated thread with a current-thread Tokio runtime,
//! so the egui frame is never blocked. The UI pushes [`RemoteCommand`]s through
//! a crossbeam channel and drains [`RemoteEvent`]s once per frame.
//!
//! Credentials at rest (the per-phone token) are encrypted with the same DPAPI
//! helper used for Steam account credentials in `crypto.rs`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

pub const PROTO_VERSION: u64 = 1;
pub const DEFAULT_PORT: u16 = 8765;
pub const USB_HOST: &str = "192.168.42.129";
pub const ADB_HOST: &str = "127.0.0.1";
pub const DEFAULT_ADB_PATH: &str = r"C:\Android\Sdk\platform-tools\adb.exe";
const MAX_FRAME: usize = 8 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(25);

type TlsStream = tokio_rustls::client::TlsStream<TcpStream>;

// ─────────────────────────────────────────────────────────────────────────────
// Persistence
// ─────────────────────────────────────────────────────────────────────────────

/// A paired phone. `token` is held in plaintext in memory and DPAPI-encrypted
/// on disk by [`save_devices`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDevice {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    /// Lowercase SHA-256 hex of the phone's leaf certificate (DER).
    pub fingerprint: String,
    pub token: String,
    #[serde(default)]
    pub last_seen: Option<String>,
    #[serde(default)]
    pub auto_connect: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DeviceFile {
    #[serde(default)]
    devices: Vec<RemoteDevice>,
}

/// Stored next to `booster_config.json` in the app config directory.
pub fn devices_path() -> PathBuf {
    let config = crate::data::AppConfig::config_path();
    config
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("remote_devices.json")
}

pub fn load_devices() -> Vec<RemoteDevice> {
    let Ok(text) = std::fs::read_to_string(devices_path()) else {
        return Vec::new();
    };
    let Ok(mut file) = serde_json::from_str::<DeviceFile>(&text) else {
        return Vec::new();
    };
    for device in &mut file.devices {
        device.token = crate::crypto::decrypt_string(&device.token);
    }
    file.devices
}

pub fn save_devices(devices: &[RemoteDevice]) -> Result<(), String> {
    let file = DeviceFile {
        devices: devices
            .iter()
            .cloned()
            .map(|mut device| {
                device.token = crate::crypto::encrypt_string(&device.token);
                device
            })
            .collect(),
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(devices_path(), text).map_err(|e| e.to_string())
}

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Stable per-machine id sent in `hello`; tokens are scoped to it on the phone.
pub fn pc_device_id() -> String {
    let seed = format!(
        "{}|{}",
        std::env::var("COMPUTERNAME").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("pc-{hash:016x}")
}

pub fn default_client_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "SupBoost-PC".to_string())
}

pub fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}

/// Lowercase hex with separators removed, for tolerant comparisons.
pub fn normalize_fingerprint(fingerprint: &str) -> String {
    fingerprint
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Groups the hex into 4-character blocks for display.
pub fn format_fingerprint(fingerprint: &str) -> String {
    let normalized = normalize_fingerprint(fingerprint);
    normalized
        .as_bytes()
        .chunks(4)
        .map(|chunk| std::str::from_utf8(chunk).unwrap_or_default())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Resolves `adb` from PATH first, then the default Android SDK location.
pub fn run_adb_forward() -> Result<String, String> {
    let candidates = ["adb", DEFAULT_ADB_PATH];
    let mut last_error = String::new();
    for exe in candidates {
        let mut command = std::process::Command::new(exe);
        command.args(["forward", "tcp:8765", "tcp:8765"]);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        match command.output() {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if output.status.success() {
                    return Ok(if stdout.is_empty() {
                        "adb forward tcp:8765 tcp:8765".to_string()
                    } else {
                        stdout
                    });
                }
                last_error = if stderr.is_empty() {
                    format!("{exe}: exit {}", output.status)
                } else {
                    stderr
                };
            }
            Err(e) => last_error = format!("{exe}: {e}"),
        }
    }
    Err(format!("adb not found or failed: {last_error}"))
}

// ─────────────────────────────────────────────────────────────────────────────
// Wire types
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub device_id: String,
}

#[derive(Debug, Clone)]
pub struct RemoteError {
    pub code: String,
    pub message: String,
}

impl RemoteError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn is(&self, code: &str) -> bool {
        self.code == code
    }

    /// Connection-level failures after which the session must be dropped.
    fn is_fatal(&self) -> bool {
        matches!(
            self.code.as_str(),
            "io" | "tls" | "fingerprint" | "timeout" | "closed" | "auth" | "pairing_required"
        )
    }
}

impl std::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

fn err(code: &str, message: impl Into<String>) -> RemoteError {
    RemoteError::new(code, message)
}

/// Commands are sent from the egui thread; [`RemoteClient::send`] never blocks.
#[derive(Debug)]
pub enum RemoteCommand {
    /// TLS handshake only, accept any certificate and report the fingerprint.
    Probe {
        host: String,
        port: u16,
    },
    Connect {
        tag: u64,
        host: String,
        port: u16,
        /// Pinned fingerprint. `None` disables pinning and must only be used
        /// for the throw-away pairing probe.
        fingerprint: Option<String>,
        token: Option<String>,
        pair_code: Option<String>,
        client_name: String,
    },
    Disconnect,
    /// Cancels an in-flight probe/connect/request by dropping the connection.
    Cancel,
    Request {
        method: String,
        params: Value,
    },
}

#[derive(Debug, Clone)]
pub enum RemoteEvent {
    ProbeOk {
        fingerprint: String,
    },
    ConnectStarted {
        tag: u64,
        address: String,
    },
    Connected {
        tag: u64,
        fingerprint: String,
        token: Option<String>,
        server: ServerInfo,
        scopes: Vec<String>,
        settings_rev: Option<u64>,
    },
    Disconnected {
        reason: String,
    },
    Response {
        method: String,
        result: Value,
    },
    Failed {
        method: String,
        error: RemoteError,
    },
    Info(String),
}

// ─────────────────────────────────────────────────────────────────────────────
// Client handle used by the UI
// ─────────────────────────────────────────────────────────────────────────────

pub struct RemoteClient {
    cmd_tx: Sender<RemoteCommand>,
    evt_rx: Receiver<RemoteEvent>,
}

impl RemoteClient {
    /// Spawns the background runtime. `ctx` is repainted whenever an event
    /// arrives so connection progress is visible without waiting for the UI's
    /// periodic repaint.
    pub fn spawn(ctx: egui::Context) -> Self {
        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let (evt_tx, evt_rx) = crossbeam_channel::unbounded();
        std::thread::Builder::new()
            .name("supboost-remote".to_string())
            .spawn(move || worker(cmd_rx, evt_tx, ctx))
            .ok();
        Self { cmd_tx, evt_rx }
    }

    pub fn send(&self, command: RemoteCommand) {
        let _ = self.cmd_tx.send(command);
    }

    pub fn poll(&self) -> Vec<RemoteEvent> {
        self.evt_rx.try_iter().collect()
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// TLS pinning
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug)]
struct PinnedVerifier {
    expected: Option<String>,
    captured: Arc<Mutex<Option<String>>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fingerprint = sha256_hex(end_entity.as_ref());
        if let Ok(mut slot) = self.captured.lock() {
            *slot = Some(fingerprint.clone());
        }
        match &self.expected {
            // Pairing probe: any certificate is accepted so the user can
            // inspect the fingerprint before it is stored.
            None => Ok(ServerCertVerified::assertion()),
            Some(expected) if normalize_fingerprint(expected) == fingerprint => {
                Ok(ServerCertVerified::assertion())
            }
            Some(_) => Err(rustls::Error::General(
                "SupBoost: certificate fingerprint mismatch (possible MITM)".to_string(),
            )),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

async fn tls_connect(
    host: &str,
    port: u16,
    expected: Option<String>,
) -> Result<(TlsStream, String), RemoteError> {
    let address = format!("{host}:{port}");
    let tcp = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&address))
        .await
        .map_err(|_| err("timeout", format!("Connecting to {address} timed out")))?
        .map_err(|e| err("io", format!("Cannot connect to {address}: {e}")))?;
    let _ = tcp.set_nodelay(true);

    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let captured = Arc::new(Mutex::new(None::<String>));
    let verifier = Arc::new(PinnedVerifier {
        expected,
        captured: captured.clone(),
        provider: provider.clone(),
    });

    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| err("tls", format!("TLS configuration failed: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let server_name = ServerName::try_from(host.to_string())
        .map_err(|e| err("tls", format!("Invalid host name {host}: {e}")))?;

    let stream = tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(server_name, tcp))
        .await
        .map_err(|_| err("timeout", "TLS handshake timed out"))?
        .map_err(|e| {
            let text = format!("TLS handshake failed: {e}");
            if text.contains("fingerprint mismatch") {
                err("fingerprint", text)
            } else {
                err("tls", text)
            }
        })?;

    let fingerprint = captured
        .lock()
        .ok()
        .and_then(|slot| slot.clone())
        .unwrap_or_default();
    if fingerprint.is_empty() {
        return Err(err("tls", "The server did not present a certificate"));
    }
    Ok((stream, fingerprint))
}

// ─────────────────────────────────────────────────────────────────────────────
// Protocol session
// ─────────────────────────────────────────────────────────────────────────────

struct Session {
    reader: tokio::io::ReadHalf<TlsStream>,
    writer: tokio::io::WriteHalf<TlsStream>,
    next_id: u64,
}

impl Session {
    async fn request(&mut self, method: &str, params: &Value) -> Result<Value, RemoteError> {
        let id = if method == "hello" { 0 } else { self.next_id };
        if method != "hello" {
            self.next_id = self.next_id.wrapping_add(1);
        }
        self.request_with_id(id, method, params).await
    }

    async fn request_with_id(
        &mut self,
        id: u64,
        method: &str,
        params: &Value,
    ) -> Result<Value, RemoteError> {
        let message = json!({
            "id": id,
            "type": "request",
            "method": method,
            "params": params,
        });
        let body = serde_json::to_vec(&message)
            .map_err(|e| err("protocol", format!("Encoding {method} failed: {e}")))?;
        if body.len() > MAX_FRAME {
            return Err(err("protocol", "Request exceeds the 8 MiB frame limit"));
        }

        let mut frame = Vec::with_capacity(4 + body.len());
        frame.extend_from_slice(&(body.len() as u32).to_be_bytes());
        frame.extend_from_slice(&body);

        tokio::time::timeout(REQUEST_TIMEOUT, async {
            self.writer.write_all(&frame).await?;
            self.writer.flush().await
        })
        .await
        .map_err(|_| err("timeout", format!("Sending {method} timed out")))?
        .map_err(|e| err("io", format!("Sending {method} failed: {e}")))?;

        loop {
            let body = tokio::time::timeout(REQUEST_TIMEOUT, read_frame(&mut self.reader))
                .await
                .map_err(|_| err("timeout", format!("Waiting for {method} timed out")))?
                .map_err(|e| err("closed", format!("Connection closed: {e}")))?;
            let value: Value = serde_json::from_slice(&body)
                .map_err(|e| err("protocol", format!("Invalid response JSON: {e}")))?;

            // Ignore events and unrelated responses; v1 servers may also push
            // `status.changed` while a request is in flight.
            if value.get("type").and_then(Value::as_str) != Some("response") {
                continue;
            }
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if value.get("ok").and_then(Value::as_bool).unwrap_or(false) {
                return Ok(value.get("result").cloned().unwrap_or(Value::Null));
            }

            let error = value.get("error").cloned().unwrap_or(Value::Null);
            let code = error
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("internal");
            let message = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Request failed");
            return Err(err(code, message));
        }
    }
}

async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> std::io::Result<Vec<u8>> {
    let mut length = [0u8; 4];
    reader.read_exact(&mut length).await?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MAX_FRAME {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "frame exceeds 8 MiB",
        ));
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).await?;
    Ok(body)
}

async fn probe(host: &str, port: u16) -> Result<String, RemoteError> {
    let (stream, fingerprint) = tls_connect(host, port, None).await?;
    // Closing immediately is intentional: the probe exists only to learn the
    // certificate fingerprint before the user confirms pairing.
    drop(stream);
    Ok(fingerprint)
}

struct ConnectedInfo {
    fingerprint: String,
    token: Option<String>,
    server: ServerInfo,
    scopes: Vec<String>,
    settings_rev: Option<u64>,
}

async fn establish(
    host: &str,
    port: u16,
    fingerprint: Option<String>,
    token: Option<String>,
    pair_code: Option<String>,
    client_name: &str,
) -> Result<(Session, ConnectedInfo), RemoteError> {
    let (stream, fingerprint) = tls_connect(host, port, fingerprint).await?;
    let (reader, writer) = tokio::io::split(stream);
    let mut session = Session {
        reader,
        writer,
        next_id: 1,
    };

    let mut params = json!({
        "proto": PROTO_VERSION,
        "client": "SupBoost PC",
        "client_version": env!("CARGO_PKG_VERSION"),
        "device_id": pc_device_id(),
    });
    if let Some(token) = token.as_deref().filter(|token| !token.is_empty()) {
        params["token"] = json!(token);
    } else {
        params["client_name"] = json!(client_name);
        if let Some(code) = pair_code.as_deref().filter(|code| !code.is_empty()) {
            params["pair_code"] = json!(code);
        }
    }

    let result = session.request_with_id(0, "hello", &params).await?;
    let server_json = result.get("server").cloned().unwrap_or(Value::Null);
    let server = ServerInfo {
        name: field_str(&server_json, "name").unwrap_or_else(|| "SupBoost Phone".to_string()),
        version: field_str(&server_json, "version").unwrap_or_default(),
        platform: field_str(&server_json, "platform").unwrap_or_default(),
        device_id: field_str(&server_json, "device_id").unwrap_or_default(),
    };
    let token = result
        .get("token")
        .and_then(Value::as_str)
        .map(str::to_string);
    let scopes = result
        .get("scopes")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let settings_rev = result.get("settings_rev").and_then(Value::as_u64);

    Ok((
        session,
        ConnectedInfo {
            fingerprint,
            token,
            server,
            scopes,
            settings_rev,
        },
    ))
}

fn field_str(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

// ─────────────────────────────────────────────────────────────────────────────
// Background worker
// ─────────────────────────────────────────────────────────────────────────────

fn worker(cmd_rx: Receiver<RemoteCommand>, evt_tx: Sender<RemoteEvent>, ctx: egui::Context) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            let _ = evt_tx.send(RemoteEvent::Info(format!("Remote runtime failed: {e}")));
            return;
        }
    };

    // Bridge the sync crossbeam command channel into async land without making
    // the UI thread block on `recv`.
    let (async_tx, mut async_rx) = tokio::sync::mpsc::unbounded_channel::<RemoteCommand>();
    let bridge_rx = cmd_rx.clone();
    std::thread::Builder::new()
        .name("supboost-remote-cmd".to_string())
        .spawn(move || {
            while let Ok(command) = bridge_rx.recv() {
                if async_tx.send(command).is_err() {
                    break;
                }
            }
        })
        .ok();

    runtime.block_on(async move {
        let mut session: Option<Session> = None;
        let mut queued: VecDeque<RemoteCommand> = VecDeque::new();

        loop {
            let command = match queued.pop_front() {
                Some(command) => command,
                None => match async_rx.recv().await {
                    Some(command) => command,
                    None => break,
                },
            };

            match command {
                RemoteCommand::Probe { host, port } => {
                    let future = probe(&host, port);
                    tokio::pin!(future);
                    loop {
                        tokio::select! {
                            result = &mut future => {
                                match result {
                                    Ok(fingerprint) => {
                                        let _ = evt_tx.send(RemoteEvent::ProbeOk { fingerprint });
                                    }
                                    Err(error) => {
                                        let _ = evt_tx.send(RemoteEvent::Failed {
                                            method: "probe".to_string(),
                                            error,
                                        });
                                    }
                                }
                                break;
                            }
                            next = async_rx.recv() => {
                                match next {
                                    Some(RemoteCommand::Cancel) | Some(RemoteCommand::Disconnect) => {
                                        break;
                                    }
                                    Some(other) => queued.push_back(other),
                                    None => return,
                                }
                            }
                        }
                    }
                }

                RemoteCommand::Connect {
                    tag,
                    host,
                    port,
                    fingerprint,
                    token,
                    pair_code,
                    client_name,
                } => {
                    session = None;
                    let address = format!("{host}:{port}");
                    let _ = evt_tx.send(RemoteEvent::ConnectStarted { tag, address });

                    let future = establish(&host, port, fingerprint, token, pair_code, &client_name);
                    tokio::pin!(future);
                    loop {
                        tokio::select! {
                            result = &mut future => {
                                match result {
                                    Ok((new_session, info)) => {
                                        session = Some(new_session);
                                        let _ = evt_tx.send(RemoteEvent::Connected {
                                            tag,
                                            fingerprint: info.fingerprint,
                                            token: info.token,
                                            server: info.server,
                                            scopes: info.scopes,
                                            settings_rev: info.settings_rev,
                                        });
                                    }
                                    Err(error) => {
                                        let _ = evt_tx.send(RemoteEvent::Failed {
                                            method: "connect".to_string(),
                                            error,
                                        });
                                    }
                                }
                                break;
                            }
                            next = async_rx.recv() => {
                                match next {
                                    Some(RemoteCommand::Cancel) | Some(RemoteCommand::Disconnect) => {
                                        let _ = evt_tx.send(RemoteEvent::Disconnected {
                                            reason: "cancelled".to_string(),
                                        });
                                        break;
                                    }
                                    Some(other) => queued.push_back(other),
                                    None => return,
                                }
                            }
                        }
                    }
                }

                RemoteCommand::Disconnect => {
                    if session.take().is_some() {
                        let _ = evt_tx.send(RemoteEvent::Disconnected {
                            reason: "disconnected".to_string(),
                        });
                    }
                }

                RemoteCommand::Cancel => {
                    if session.take().is_some() {
                        let _ = evt_tx.send(RemoteEvent::Disconnected {
                            reason: "cancelled".to_string(),
                        });
                    }
                }

                RemoteCommand::Request { method, params } => {
                    let Some(mut active) = session.take() else {
                        let _ = evt_tx.send(RemoteEvent::Failed {
                            method,
                            error: err("not_connected", "Not connected to a phone"),
                        });
                        continue;
                    };

                    let outcome = {
                        let future = active.request(&method, &params);
                        tokio::pin!(future);
                        loop {
                            tokio::select! {
                                result = &mut future => break Some(result),
                                next = async_rx.recv() => {
                                    match next {
                                        Some(RemoteCommand::Cancel) | Some(RemoteCommand::Disconnect) => break None,
                                        Some(other) => queued.push_back(other),
                                        None => return,
                                    }
                                }
                            }
                        }
                    };

                    match outcome {
                        Some(Ok(result)) => {
                            session = Some(active);
                            let _ = evt_tx.send(RemoteEvent::Response { method, result });
                        }
                        Some(Err(error)) => {
                            let fatal = error.is_fatal();
                            if !fatal {
                                session = Some(active);
                            }
                            let _ = evt_tx.send(RemoteEvent::Failed {
                                method: method.clone(),
                                error: error.clone(),
                            });
                            if fatal {
                                let _ = evt_tx.send(RemoteEvent::Disconnected {
                                    reason: error.to_string(),
                                });
                            }
                        }
                        None => {
                            let _ = evt_tx.send(RemoteEvent::Disconnected {
                                reason: "cancelled".to_string(),
                            });
                        }
                    }
                }
            }

            ctx.request_repaint();
        }

        drop(session);
    });
}
