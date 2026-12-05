//! "Mobile Connection" tab — remote control of the SupBoost Android app.
//!
//! Pairing happens in two steps: a TLS probe accepts any certificate and shows
//! its SHA-256 fingerprint, then the confirmed fingerprint is pinned for the
//! actual `hello` request. All I/O lives in `crate::remote`'s worker thread; this
//! view only sends commands and folds events into render state once per frame.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use eframe::egui::{self, Color32, FontId, RichText, ScrollArea, TextEdit, TextStyle, Ui};
use serde_json::{json, Map, Value};

use crate::data::{Account, CustomThemeColors, ThemeMode};
use crate::i18n::{Language, Strings};
use crate::remote::{self, RemoteClient, RemoteCommand, RemoteDevice, RemoteEvent, ServerInfo};
use crate::ui::theme::ThemeEngine;

const GREEN: Color32 = Color32::from_rgb(80, 225, 130);
const AMBER: Color32 = Color32::from_rgb(255, 200, 60);
const RED: Color32 = Color32::from_rgb(255, 100, 100);
const MUTED: Color32 = Color32::from_rgb(148, 158, 178);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnState {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

impl ConnState {
    fn label(self, strings: &Strings) -> &'static str {
        match self {
            ConnState::Disconnected => strings.pick("Disconnected", "Bağlı değil", "Не подключено"),
            ConnState::Connecting => {
                strings.pick("Connecting...", "Bağlanıyor...", "Подключение...")
            }
            ConnState::Connected => strings.pick("Connected", "Bağlı", "Подключено"),
            ConnState::Error => strings.pick("Error", "Hata", "Ошибка"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MergePolicy {
    Skip,
    Replace,
}

#[derive(Clone)]
struct ProbeInfo {
    fingerprint: String,
    host: String,
    port: u16,
    code: String,
}

struct LocalAccountRow {
    id: u64,
    username: String,
    steam_id: u64,
    games: usize,
}

#[derive(Debug, Clone)]
enum SettingsNotice {
    Saved,
    Error(String),
}

pub struct MobileView {
    client: RemoteClient,
    devices: Vec<RemoteDevice>,

    host: String,
    port: String,
    pair_code: String,
    client_name: String,

    conn: ConnState,
    conn_error: Option<String>,
    action_error: Option<String>,
    server: Option<ServerInfo>,
    fingerprint: Option<String>,
    scopes: Vec<String>,
    pending_connect: Option<(String, u16)>,

    probe_request: Option<(String, u16, String)>,
    probe: Option<ProbeInfo>,
    connect_tag: u64,
    next_tag: u64,
    auto_connect_attempted: bool,

    status: Option<Value>,
    accounts: Vec<Value>,
    logs: Vec<Value>,
    log_limit: usize,

    schema: Option<Value>,
    settings_rev: u64,
    settings_values: Map<String, Value>,
    settings_edit: Map<String, Value>,
    field_buffers: HashMap<String, String>,
    settings_conflict: bool,
    settings_notice: Option<SettingsNotice>,

    import_open: bool,
    import_selected: HashSet<u64>,
    import_merge: MergePolicy,
    import_result: Option<String>,

    adb_rx: Option<Receiver<Result<String, String>>>,
    adb_status: Option<String>,
    last_refresh: Instant,
}

impl MobileView {
    pub fn new(ctx: egui::Context) -> Self {
        let devices = remote::load_devices();
        let (host, port) = devices
            .first()
            .map(|device| (device.host.clone(), device.port.to_string()))
            .unwrap_or_else(|| (String::new(), remote::DEFAULT_PORT.to_string()));
        let mut view = Self {
            client: RemoteClient::spawn(ctx),
            devices,
            host,
            port,
            pair_code: String::new(),
            client_name: remote::default_client_name(),
            conn: ConnState::Disconnected,
            conn_error: None,
            action_error: None,
            server: None,
            fingerprint: None,
            scopes: Vec::new(),
            pending_connect: None,
            probe_request: None,
            probe: None,
            connect_tag: 0,
            next_tag: 1,
            auto_connect_attempted: false,
            status: None,
            accounts: Vec::new(),
            logs: Vec::new(),
            log_limit: 200,
            schema: None,
            settings_rev: 0,
            settings_values: Map::new(),
            settings_edit: Map::new(),
            field_buffers: HashMap::new(),
            settings_conflict: false,
            settings_notice: None,
            import_open: false,
            import_selected: HashSet::new(),
            import_merge: MergePolicy::Skip,
            import_result: None,
            adb_rx: None,
            adb_status: None,
            last_refresh: Instant::now(),
        };
        if let Some(device) = view
            .devices
            .iter()
            .find(|device| device.auto_connect && !device.token.is_empty())
            .cloned()
        {
            view.auto_connect_attempted = true;
            view.connect_to_device(&device);
        }
        view
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        local_accounts: &[Arc<Mutex<Account>>],
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
    ) {
        for event in self.client.poll() {
            self.handle_event(event);
        }
        self.poll_adb();
        self.maybe_auto_connect();

        if self.conn == ConnState::Connected
            && self.last_refresh.elapsed() >= Duration::from_secs(3)
        {
            self.last_refresh = Instant::now();
            self.send_request("status.get", json!({}));
            self.send_request("accounts.list", json!({}));
        }

        let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);
        let local_rows = collect_local_accounts(local_accounts);

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    self.draw_header(ui, strings, accent);
                });

                if let Some(error) = self.conn_error.clone() {
                    self.banner(ui, theme_mode, &error, RED);
                }
                if let Some(error) = self.action_error.clone() {
                    self.banner(ui, theme_mode, &error, AMBER);
                }

                ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    self.draw_connection(ui, strings, accent);
                });

                if self.conn == ConnState::Connected {
                    ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                        self.draw_status(ui, strings, accent);
                    });
                    ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                        self.draw_accounts(ui, strings, accent);
                    });
                    ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                        self.draw_logs(ui, strings);
                    });
                    ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                        self.draw_settings(ui, strings, accent, theme_mode);
                    });
                } else if let Some(probe) = self.probe.clone() {
                    ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                        self.draw_probe_confirm(ui, strings, accent, &probe);
                    });
                }
            });

        self.draw_import_dialog(ui, &local_rows, local_accounts, strings);
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Event plumbing
    // ─────────────────────────────────────────────────────────────────────────

    fn handle_event(&mut self, event: RemoteEvent) {
        match event {
            RemoteEvent::ProbeOk { fingerprint } => {
                if let Some((host, port, code)) = self.probe_request.take() {
                    self.probe = Some(ProbeInfo {
                        fingerprint,
                        host,
                        port,
                        code,
                    });
                    self.conn = ConnState::Disconnected;
                    self.conn_error = None;
                }
            }
            RemoteEvent::ConnectStarted { tag, address } => {
                self.connect_tag = tag;
                self.conn = ConnState::Connecting;
                self.conn_error = None;
                let _ = address;
            }
            RemoteEvent::Connected {
                tag,
                fingerprint,
                token,
                server,
                scopes,
                settings_rev,
            } => {
                if tag != self.connect_tag {
                    return;
                }
                self.conn = ConnState::Connected;
                self.conn_error = None;
                self.action_error = None;
                self.probe = None;
                self.pair_code.clear();
                self.fingerprint = Some(fingerprint.clone());
                self.scopes = scopes;
                self.server = Some(server.clone());
                if let Some(rev) = settings_rev {
                    self.settings_rev = rev;
                }
                if let Some(token) = token {
                    self.remember_device(&server, &fingerprint, token);
                } else {
                    self.touch_device(&server, &fingerprint);
                }
                self.last_refresh = Instant::now();
                self.refresh_all();
            }
            RemoteEvent::Disconnected { reason } => {
                self.conn = ConnState::Disconnected;
                self.server = None;
                self.status = None;
                self.accounts.clear();
                self.pending_connect = None;
                if reason != "disconnected" && reason != "cancelled" && self.conn_error.is_none() {
                    self.conn_error = Some(reason);
                }
            }
            RemoteEvent::Response { method, result } => self.handle_response(&method, result),
            RemoteEvent::Failed { method, error } => self.handle_failure(&method, error),
            RemoteEvent::Info(message) => {
                if !message.is_empty() {
                    self.adb_status = Some(message);
                }
            }
        }
    }

    fn handle_response(&mut self, method: &str, result: Value) {
        match method {
            "status.get" => self.status = Some(result),
            "accounts.list" => {
                self.accounts = result
                    .get("accounts")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
            }
            "settings.schema" => self.schema = Some(result),
            "settings.get" => self.adopt_settings(&result),
            "settings.put" => {
                self.settings_rev = result
                    .get("rev")
                    .and_then(Value::as_u64)
                    .unwrap_or(self.settings_rev);
                self.settings_conflict = false;
                self.settings_notice = Some(SettingsNotice::Saved);
                self.send_request("settings.get", json!({}));
            }
            "logs.tail" => {
                self.logs = result
                    .get("lines")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
            }
            "accounts.action" => {
                self.action_error = None;
                self.send_request("status.get", json!({}));
                self.send_request("accounts.list", json!({}));
            }
            "accounts.add" => {
                self.import_result = Some(format_import_result(&result));
                self.send_request("accounts.list", json!({}));
            }
            _ => {}
        }
    }

    fn handle_failure(&mut self, method: &str, error: remote::RemoteError) {
        if error.is("not_connected") {
            return;
        }
        match method {
            "connect" => {
                self.conn = ConnState::Error;
                self.pending_connect = None;
                self.probe = None;
                self.conn_error = Some(if error.is("fingerprint") {
                    format!(
                        "Certificate fingerprint mismatch. The phone may have regenerated its certificate: {}",
                        error.message
                    )
                } else {
                    error.message
                });
            }
            "probe" => {
                self.conn = ConnState::Disconnected;
                self.probe_request = None;
                self.conn_error = Some(error.message);
            }
            "settings.put" if error.is("conflict") => {
                self.settings_conflict = true;
                self.settings_notice = None;
                self.send_request("settings.get", json!({}));
            }
            "settings.get" | "settings.schema" | "settings.put" => {
                self.settings_notice = Some(SettingsNotice::Error(error.message));
            }
            "accounts.add" => {
                self.import_result = Some(format!("✗ {}", error.message));
            }
            _ => {
                self.action_error = Some(format!("{}: {}", method, error.message));
            }
        }
    }

    fn remember_device(&mut self, server: &ServerInfo, fingerprint: &str, token: String) {
        let (host, port) = self
            .pending_connect
            .clone()
            .unwrap_or_else(|| (self.host.clone(), self.port_value()));
        let id = if server.device_id.trim().is_empty() {
            remote::normalize_fingerprint(fingerprint)
        } else {
            server.device_id.clone()
        };
        let now = remote::now_rfc3339();
        if let Some(existing) = self.devices.iter_mut().find(|device| {
            device.id == id
                || remote::normalize_fingerprint(&device.fingerprint)
                    == remote::normalize_fingerprint(fingerprint)
        }) {
            existing.id = id;
            existing.name = server.name.clone();
            existing.host = host;
            existing.port = port;
            existing.fingerprint = fingerprint.to_string();
            existing.token = token;
            existing.last_seen = Some(now);
        } else {
            self.devices.push(RemoteDevice {
                id,
                name: server.name.clone(),
                host,
                port,
                fingerprint: fingerprint.to_string(),
                token,
                last_seen: Some(now),
                auto_connect: false,
            });
        }
        self.persist_devices();
    }

    fn touch_device(&mut self, server: &ServerInfo, fingerprint: &str) {
        let now = remote::now_rfc3339();
        let mut changed = false;
        for device in &mut self.devices {
            if device.id == server.device_id
                || remote::normalize_fingerprint(&device.fingerprint)
                    == remote::normalize_fingerprint(fingerprint)
            {
                device.last_seen = Some(now.clone());
                if let Some((host, port)) = &self.pending_connect {
                    device.host = host.clone();
                    device.port = *port;
                }
                changed = true;
                break;
            }
        }
        if changed {
            self.persist_devices();
        }
    }

    fn persist_devices(&mut self) {
        if let Err(error) = remote::save_devices(&self.devices) {
            self.action_error = Some(format!("Could not save paired devices: {error}"));
        }
    }

    fn adopt_settings(&mut self, result: &Value) {
        self.settings_rev = result
            .get("rev")
            .and_then(Value::as_u64)
            .unwrap_or(self.settings_rev);
        let values = result
            .get("values")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        self.settings_values = values.clone();
        self.settings_edit = values;
        self.field_buffers.clear();
    }

    fn maybe_auto_connect(&mut self) {
        if self.auto_connect_attempted || self.conn != ConnState::Disconnected {
            return;
        }
        self.auto_connect_attempted = true;
        if let Some(device) = self
            .devices
            .iter()
            .find(|device| device.auto_connect && !device.token.is_empty())
            .cloned()
        {
            self.connect_to_device(&device);
        }
    }

    fn connect_to_device(&mut self, device: &RemoteDevice) {
        self.probe = None;
        self.probe_request = None;
        self.pending_connect = Some((device.host.clone(), device.port));
        self.host = device.host.clone();
        self.port = device.port.to_string();
        self.conn = ConnState::Connecting;
        self.conn_error = None;
        self.action_error = None;
        self.connect_tag = self.next_tag();
        self.client.send(RemoteCommand::Connect {
            tag: self.connect_tag,
            host: device.host.clone(),
            port: device.port,
            fingerprint: Some(device.fingerprint.clone()),
            token: Some(device.token.clone()),
            pair_code: None,
            client_name: self.client_name.clone(),
        });
    }

    fn connect_current_target(&mut self) {
        let host = self.host.trim().to_string();
        let port = self.port_value();
        if let Some(device) = self
            .devices
            .iter()
            .find(|device| device.host == host && device.port == port)
            .cloned()
        {
            self.connect_to_device(&device);
        } else {
            self.conn_error = Some(
                "No paired device for this address. Enter the phone's 6-digit pairing code."
                    .to_string(),
            );
        }
    }

    fn start_pairing(&mut self) {
        let host = self.host.trim().to_string();
        let port = self.port_value();
        let code = self.pair_code.trim().to_string();
        if host.is_empty() {
            self.conn_error = Some("Enter the phone address (host:port).".to_string());
            return;
        }
        if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
            self.conn_error = Some("The pairing code must be exactly 6 digits.".to_string());
            return;
        }
        self.probe = None;
        self.probe_request = Some((host.clone(), port, code));
        self.conn = ConnState::Connecting;
        self.conn_error = None;
        self.action_error = None;
        self.client.send(RemoteCommand::Probe { host, port });
    }

    fn confirm_pairing(&mut self) {
        let Some(probe) = self.probe.take() else {
            return;
        };
        self.pending_connect = Some((probe.host.clone(), probe.port));
        self.host = probe.host.clone();
        self.port = probe.port.to_string();
        self.conn = ConnState::Connecting;
        self.conn_error = None;
        self.connect_tag = self.next_tag();
        self.client.send(RemoteCommand::Connect {
            tag: self.connect_tag,
            host: probe.host,
            port: probe.port,
            fingerprint: Some(probe.fingerprint),
            token: None,
            pair_code: Some(probe.code),
            client_name: self.client_name.clone(),
        });
    }

    fn refresh_all(&mut self) {
        self.last_refresh = Instant::now();
        self.send_request("status.get", json!({}));
        self.send_request("accounts.list", json!({}));
        self.send_request("settings.schema", json!({}));
        self.send_request("settings.get", json!({}));
        self.send_request("logs.tail", json!({ "limit": self.log_limit }));
    }

    fn send_request(&mut self, method: &str, params: Value) {
        if self.conn != ConnState::Connected {
            return;
        }
        self.client.send(RemoteCommand::Request {
            method: method.to_string(),
            params,
        });
    }

    fn send_account_action(&mut self, id: u64, action: &str) {
        self.action_error = None;
        self.send_request("accounts.action", json!({ "id": id, "action": action }));
    }

    fn next_tag(&mut self) -> u64 {
        let tag = self.next_tag;
        self.next_tag = self.next_tag.wrapping_add(1);
        tag
    }

    fn port_value(&self) -> u16 {
        self.port
            .trim()
            .parse::<u16>()
            .unwrap_or(remote::DEFAULT_PORT)
    }

    fn poll_adb(&mut self) {
        let Some(receiver) = &self.adb_rx else {
            return;
        };
        match receiver.try_recv() {
            Ok(Ok(output)) => {
                self.adb_rx = None;
                self.host = remote::ADB_HOST.to_string();
                self.port = remote::DEFAULT_PORT.to_string();
                let paired = self
                    .devices
                    .iter()
                    .any(|device| device.host == remote::ADB_HOST && !device.token.is_empty());
                if paired {
                    self.adb_status = Some(format!("✓ {output} — using 127.0.0.1:8765"));
                    self.connect_current_target();
                } else {
                    self.adb_status = Some(format!(
                        "✓ {output} — enter the phone's 6-digit pairing code"
                    ));
                }
            }
            Ok(Err(error)) => {
                self.adb_rx = None;
                self.adb_status = None;
                self.conn_error = Some(error);
            }
            Err(crossbeam_channel::TryRecvError::Empty) => {}
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                self.adb_rx = None;
                self.conn_error = Some("adb forward worker stopped".to_string());
            }
        }
    }

    fn start_adb(&mut self) {
        let (tx, rx) = crossbeam_channel::bounded(1);
        self.adb_rx = Some(rx);
        self.adb_status = Some("Running adb forward...".to_string());
        std::thread::spawn(move || {
            let _ = tx.send(remote::run_adb_forward());
        });
    }

    fn apply_transport(&mut self, host: &str) {
        self.host = host.to_string();
        self.port = remote::DEFAULT_PORT.to_string();
        if self
            .devices
            .iter()
            .any(|device| device.host == host && !device.token.is_empty())
        {
            self.connect_current_target();
        } else {
            self.adb_status = Some(format!(
                "{host}:{} selected — enter the phone's 6-digit pairing code",
                remote::DEFAULT_PORT
            ));
        }
    }

    // ─────────────────────────────────────────────────────────────────────────
    // Rendering
    // ─────────────────────────────────────────────────────────────────────────

    fn draw_header(&mut self, ui: &mut Ui, strings: &Strings, accent: Color32) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick(
                    "📱 Mobile Connection",
                    "📱 Mobil Bağlantı",
                    "📱 Мобильное подключение",
                ))
                .font(FontId::proportional(16.0))
                .strong(),
            );

            let (color, text) = match self.conn {
                ConnState::Connected => (GREEN, self.conn.label(strings)),
                ConnState::Connecting => (AMBER, self.conn.label(strings)),
                ConnState::Error => (RED, self.conn.label(strings)),
                ConnState::Disconnected => (MUTED, self.conn.label(strings)),
            };
            ui.label(
                RichText::new("●")
                    .font(FontId::proportional(12.0))
                    .color(color),
            );
            ui.label(
                RichText::new(text)
                    .font(FontId::proportional(11.5))
                    .color(color),
            );

            if let Some(server) = &self.server {
                let label = if server.version.is_empty() {
                    server.name.clone()
                } else {
                    format!("{} · v{}", server.name, server.version)
                };
                ui.label(
                    RichText::new(label)
                        .font(FontId::proportional(11.5))
                        .color(MUTED),
                );
            }
            if !self.scopes.is_empty() {
                ui.label(
                    RichText::new(self.scopes.join(" · "))
                        .font(FontId::proportional(10.0))
                        .color(MUTED),
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.conn == ConnState::Connected {
                    if ui
                        .button(
                            RichText::new(strings.pick(
                                "Disconnect",
                                "Bağlantıyı Kes",
                                "Отключить",
                            ))
                            .font(FontId::proportional(12.0))
                            .color(RED),
                        )
                        .clicked()
                    {
                        self.client.send(RemoteCommand::Disconnect);
                    }
                    if ui
                        .button(
                            RichText::new(strings.pick("↺ Refresh", "↺ Yenile", "↺ Обновить"))
                                .font(FontId::proportional(12.0))
                                .color(accent),
                        )
                        .clicked()
                    {
                        self.refresh_all();
                    }
                }
            });
        });

        ui.add_space(2.0);
        ui.label(
            RichText::new(strings.pick(
                "Control the SupBoost Android app over Wi-Fi, USB tethering, ADB forward or Tailscale. Traffic is TLS-encrypted and the phone certificate is pinned.",
                "SupBoost Android uygulamasını Wi-Fi, USB tethering, ADB forward veya Tailscale üzerinden yönetin. Trafik TLS ile şifrelenir ve telefon sertifikası sabitlenir.",
                "Управляйте приложением SupBoost Android через Wi-Fi, USB-модем, ADB forward или Tailscale. Трафик защищён TLS, сертификат телефона закреплён.",
            ))
            .font(FontId::proportional(11.5))
            .color(MUTED),
        );
    }

    fn banner(&self, ui: &mut Ui, theme_mode: ThemeMode, text: &str, color: Color32) {
        let fill = if theme_mode == ThemeMode::Light {
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 26)
        } else {
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 34)
        };
        egui::Frame::none()
            .fill(fill)
            .rounding(egui::Rounding::same(9.0))
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(text)
                        .font(FontId::proportional(11.5))
                        .color(color),
                );
            });
        ui.add_space(4.0);
    }

    fn draw_connection(&mut self, ui: &mut Ui, strings: &Strings, accent: Color32) {
        ui.label(
            RichText::new(strings.pick("Connection", "Bağlantı", "Подключение"))
                .font(FontId::proportional(13.5))
                .strong(),
        );
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick("Address", "Adres", "Адрес"))
                    .font(FontId::proportional(11.5)),
            );
            ui.add(
                TextEdit::singleline(&mut self.host)
                    .hint_text("192.168.1.50 / 100.x.y.z")
                    .desired_width(190.0),
            );
            ui.label(":");
            ui.add(TextEdit::singleline(&mut self.port).desired_width(58.0));

            if ui
                .button(RichText::new("USB").font(FontId::proportional(12.0)))
                .clicked()
            {
                self.apply_transport(remote::USB_HOST);
            }
            if ui
                .button(RichText::new("ADB").font(FontId::proportional(12.0)))
                .clicked()
            {
                self.start_adb();
            }
            let connect_label = strings.pick("Connect", "Bağlan", "Подключить");
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(connect_label)
                            .font(FontId::proportional(12.0))
                            .color(Color32::WHITE),
                    )
                    .fill(accent)
                    .rounding(egui::Rounding::same(8.0)),
                )
                .clicked()
            {
                self.connect_current_target();
            }
        });

        ui.add_space(3.0);
        ui.label(
            RichText::new(strings.pick(
                "USB = 192.168.42.129:8765 · ADB = adb forward tcp:8765 · WAN/Tailscale uses the manual address",
                "USB = 192.168.42.129:8765 · ADB = adb forward tcp:8765 · WAN/Tailscale için manuel adres",
                "USB = 192.168.42.129:8765 · ADB = adb forward tcp:8765 · WAN/Tailscale — вручную",
            ))
            .font(FontId::proportional(10.5))
            .color(MUTED),
        );
        if let Some(status) = &self.adb_status {
            ui.label(
                RichText::new(status)
                    .font(FontId::proportional(10.5))
                    .color(AMBER),
            );
        }

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick("Pairing code", "Eşleşme kodu", "Код сопряжения"))
                    .font(FontId::proportional(11.5)),
            );
            ui.add(
                TextEdit::singleline(&mut self.pair_code)
                    .hint_text("123456")
                    .desired_width(92.0)
                    .char_limit(6),
            );
            if ui
                .button(
                    RichText::new(strings.pick("Pair with phone", "Telefonla eşleş", "Сопрязить"))
                        .font(FontId::proportional(12.0))
                        .color(accent),
                )
                .clicked()
            {
                self.start_pairing();
            }
            ui.label(
                RichText::new(strings.pick(
                    "Shown in the phone app; valid for 10 minutes.",
                    "Telefon uygulamasında görünür; 10 dakika geçerlidir.",
                    "Показан в приложении телефона; действует 10 минут.",
                ))
                .font(FontId::proportional(10.5))
                .color(MUTED),
            );
        });

        ui.add_space(8.0);
        ui.label(
            RichText::new(strings.pick(
                "Paired devices",
                "Eşleşmiş cihazlar",
                "Сопряжённые устройства",
            ))
            .font(FontId::proportional(12.0))
            .strong(),
        );
        if self.devices.is_empty() {
            ui.label(
                RichText::new(strings.pick(
                    "No paired phones yet. Enter the address and pairing code above.",
                    "Henüz eşleşmiş telefon yok. Yukarıdan adres ve eşleşme kodunu girin.",
                    "Сопряжённых телефонов нет. Введите адрес и код выше.",
                ))
                .font(FontId::proportional(11.0))
                .color(MUTED),
            );
        }

        let devices = self.devices.clone();
        for (index, device) in devices.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&device.name)
                        .font(FontId::proportional(12.0))
                        .strong(),
                );
                ui.label(
                    RichText::new(format!("{}:{}", device.host, device.port))
                        .font(FontId::proportional(11.0))
                        .color(MUTED),
                );
                if let Some(last_seen) = &device.last_seen {
                    ui.label(
                        RichText::new(format!("· {}", short_time(last_seen)))
                            .font(FontId::proportional(10.0))
                            .color(MUTED),
                    );
                }

                let mut auto_connect = device.auto_connect;
                if ui
                    .checkbox(&mut auto_connect, strings.pick("auto", "otomatik", "авто"))
                    .changed()
                {
                    if let Some(stored) = self.devices.get_mut(index) {
                        stored.auto_connect = auto_connect;
                    }
                    self.persist_devices();
                }

                if ui
                    .button(
                        RichText::new(strings.pick("Connect", "Bağlan", "Подключить"))
                            .font(FontId::proportional(11.0)),
                    )
                    .clicked()
                {
                    self.connect_to_device(device);
                }
                if ui
                    .button(
                        RichText::new(strings.pick("Forget", "Unut", "Забыть"))
                            .font(FontId::proportional(11.0))
                            .color(RED),
                    )
                    .clicked()
                {
                    self.devices.retain(|stored| stored.id != device.id);
                    self.persist_devices();
                }
            });

            let fingerprint = remote::format_fingerprint(&device.fingerprint);
            let is_active = self
                .fingerprint
                .as_deref()
                .map(remote::normalize_fingerprint)
                .is_some_and(|active| active == remote::normalize_fingerprint(&device.fingerprint));
            let detail = match (&self.server, is_active) {
                (Some(server), true) => {
                    format!("✓ active · SHA-256 {fingerprint} · {}", server.platform)
                }
                _ => format!("SHA-256 {fingerprint}"),
            };
            ui.label(
                RichText::new(detail)
                    .font(FontId::monospace(9.5))
                    .color(MUTED),
            );
            ui.add_space(3.0);
        }

        if self.conn == ConnState::Connecting {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new(strings.pick("Working...", "İşleniyor...", "Выполняется..."))
                        .font(FontId::proportional(11.0))
                        .color(AMBER),
                );
                if ui
                    .small_button(strings.pick("Cancel", "İptal", "Отмена"))
                    .clicked()
                {
                    self.client.send(RemoteCommand::Cancel);
                    self.probe_request = None;
                    self.probe = None;
                    self.conn = ConnState::Disconnected;
                }
            });
        }
    }

    fn draw_probe_confirm(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        accent: Color32,
        probe: &ProbeInfo,
    ) {
        ui.label(
            RichText::new(strings.pick(
                "🔐 Verify the phone certificate",
                "🔐 Telefon sertifikasını doğrulayın",
                "🔐 Проверьте сертификат телефона",
            ))
            .font(FontId::proportional(13.5))
            .strong(),
        );
        ui.add_space(3.0);
        ui.label(
            RichText::new(strings.pick(
                "Compare this SHA-256 fingerprint with the one shown in the phone app before trusting it.",
                "Güvenmeden önce bu SHA-256 parmak izini telefon uygulamasında gösterilenle karşılaştırın.",
                "Сравните этот отпечаток SHA-256 с показанным в приложении телефона.",
            ))
            .font(FontId::proportional(11.0))
            .color(MUTED),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(remote::format_fingerprint(&probe.fingerprint))
                .font(FontId::monospace(11.0))
                .color(accent),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let label = if probe.code.is_empty() {
                strings.pick(
                    "Trust & connect",
                    "Güven ve bağlan",
                    "Доверять и подключить",
                )
            } else {
                strings.pick(
                    "Fingerprint matches — pair",
                    "Parmak izi eşleşiyor — eşleştir",
                    "Отпечаток совпадает — сопрязить",
                )
            };
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(label)
                            .font(FontId::proportional(12.0))
                            .color(Color32::WHITE),
                    )
                    .fill(accent)
                    .rounding(egui::Rounding::same(8.0)),
                )
                .clicked()
            {
                self.confirm_pairing();
            }
            if ui
                .button(strings.pick("Cancel", "İptal", "Отмена"))
                .clicked()
            {
                self.probe = None;
                self.conn = ConnState::Disconnected;
            }
        });
    }

    fn draw_status(&mut self, ui: &mut Ui, strings: &Strings, accent: Color32) {
        let status = self.status.clone().unwrap_or(Value::Null);
        let running = status
            .get("running")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let text = status
            .get("status_text")
            .and_then(Value::as_str)
            .unwrap_or(if running { "boosting" } else { "stopped" });
        let color = if running { GREEN } else { MUTED };

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick("Phone status", "Telefon durumu", "Статус телефона"))
                    .font(FontId::proportional(13.5))
                    .strong(),
            );
            ui.label(
                RichText::new("●")
                    .font(FontId::proportional(13.0))
                    .color(color),
            );
            ui.label(
                RichText::new(text)
                    .font(FontId::proportional(13.0))
                    .color(color)
                    .strong(),
            );
            if let Some(uptime) = status.get("uptime_secs").and_then(Value::as_u64) {
                ui.label(
                    RichText::new(format_uptime(uptime))
                        .font(FontId::proportional(10.5))
                        .color(MUTED),
                );
            }
        });
        ui.add_space(4.0);

        let chips = [
            (
                "boosting",
                strings.pick("boosting", "kasıyor", "в бусте"),
                GREEN,
            ),
            (
                "connecting",
                strings.pick("connecting", "bağlanıyor", "подключение"),
                AMBER,
            ),
            (
                "paused",
                strings.pick("paused", "duraklatıldı", "пауза"),
                AMBER,
            ),
            (
                "reconnecting",
                strings.pick("reconnecting", "yeniden bağlanıyor", "переподключение"),
                AMBER,
            ),
            ("errors", strings.pick("errors", "hata", "ошибки"), RED),
        ];
        ui.horizontal_wrapped(|ui| {
            for (key, label, chip_color) in chips {
                if let Some(value) = status.get(key).and_then(Value::as_u64) {
                    ui.label(
                        RichText::new(format!("{label}: {value}"))
                            .font(FontId::proportional(11.0))
                            .color(if value > 0 { chip_color } else { MUTED }),
                    );
                }
            }
            if let Some(rev) = status.get("settings_rev").and_then(Value::as_u64) {
                ui.label(
                    RichText::new(format!("rev {rev}"))
                        .font(FontId::proportional(10.5))
                        .color(accent),
                );
            }
        });
    }

    fn draw_accounts(&mut self, ui: &mut Ui, strings: &Strings, accent: Color32) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick(
                    "Phone accounts",
                    "Telefon hesapları",
                    "Аккаунты телефона",
                ))
                .font(FontId::proportional(13.5))
                .strong(),
            );
            if ui
                .button(
                    RichText::new(strings.pick(
                        "⬆ Import PC accounts",
                        "⬆ PC hesaplarını aktar",
                        "⬆ Импорт аккаунтов ПК",
                    ))
                    .font(FontId::proportional(11.5))
                    .color(accent),
                )
                .clicked()
            {
                self.import_open = true;
                self.import_result = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button(strings.pick("Scan drops", "Drop tara", "Сканировать дропы"))
                .clicked()
            {
                self.send_request("drops.scan", json!({}));
            }
            if ui
                .small_button(strings.pick(
                    "Refresh inventories",
                    "Envanterleri yenile",
                    "Обновить инвентари",
                ))
                .clicked()
            {
                self.send_request("inventory.refresh", json!({}));
            }
            if ui
                .small_button(strings.pick(
                    "Claim free games",
                    "Ücretsiz oyunları al",
                    "Получить бесплатные игры",
                ))
                .clicked()
            {
                self.send_request("free_games.claim", json!({}));
            }
        });
        ui.add_space(3.0);

        if self.accounts.is_empty() {
            ui.label(
                RichText::new(strings.pick(
                    "No accounts on the phone.",
                    "Telefonda hesap yok.",
                    "На телефоне нет аккаунтов.",
                ))
                .font(FontId::proportional(11.0))
                .color(MUTED),
            );
        }

        let accounts = self.accounts.clone();
        let mut pending_action: Option<(u64, &'static str)> = None;
        for account in &accounts {
            let id = account.get("id").and_then(Value::as_u64).unwrap_or(0);
            let username = account
                .get("username")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let status = account
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("idle");
            let hours = account
                .get("hours_boosted")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let color = status_color(status);

            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("●")
                        .font(FontId::proportional(11.0))
                        .color(color),
                );
                ui.label(
                    RichText::new(username)
                        .font(FontId::proportional(11.5))
                        .strong(),
                );
                ui.label(
                    RichText::new(status)
                        .font(FontId::proportional(10.5))
                        .color(color),
                );
                ui.label(
                    RichText::new(format!("{hours:.1}h"))
                        .font(FontId::proportional(10.0))
                        .color(MUTED),
                );

                if ui
                    .small_button("▶")
                    .on_hover_text(strings.btn_start)
                    .clicked()
                {
                    pending_action = Some((id, "start"));
                }
                if ui
                    .small_button("⏹")
                    .on_hover_text(strings.btn_stop)
                    .clicked()
                {
                    pending_action = Some((id, "stop"));
                }
                if ui
                    .small_button("↻")
                    .on_hover_text(strings.btn_restart)
                    .clicked()
                {
                    pending_action = Some((id, "restart"));
                }
                if ui
                    .small_button("♥")
                    .on_hover_text(strings.pick(
                        "Check VAC / trade ban",
                        "VAC / takas banı kontrol et",
                        "Проверить VAC / торговый бан",
                    ))
                    .clicked()
                {
                    self.send_request("accounts.health", json!({ "id": id }));
                }
                if ui
                    .small_button("▤")
                    .on_hover_text(strings.pick(
                        "Refresh Steam library",
                        "Steam kütüphanesini yenile",
                        "Обновить библиотеку Steam",
                    ))
                    .clicked()
                {
                    self.send_request("accounts.refresh_games", json!({ "id": id }));
                }
                if ui
                    .small_button("▦")
                    .on_hover_text(strings.pick(
                        "Refresh inventory",
                        "Envanteri yenile",
                        "Обновить инвентарь",
                    ))
                    .clicked()
                {
                    self.send_request("accounts.refresh_inventory", json!({ "id": id }));
                }
                if ui
                    .small_button("T")
                    .on_hover_text(strings.pick(
                        "Get trade URL",
                        "Takas URL'sini al",
                        "Получить ссылку обмена",
                    ))
                    .clicked()
                {
                    self.send_request("trade.request_url", json!({ "id": id }));
                }
            });
        }
        if let Some((id, action)) = pending_action {
            self.send_account_action(id, action);
        }
    }

    fn draw_logs(&mut self, ui: &mut Ui, strings: &Strings) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick("Phone logs", "Telefon logları", "Логи телефона"))
                    .font(FontId::proportional(13.5))
                    .strong(),
            );
            if ui
                .small_button(strings.pick("↺ Refresh", "↺ Yenile", "↺ Обновить"))
                .clicked()
            {
                let limit = self.log_limit;
                self.send_request("logs.tail", json!({ "limit": limit }));
            }
            egui::ComboBox::from_id_salt("mobile_log_limit")
                .selected_text(self.log_limit.to_string())
                .show_ui(ui, |ui| {
                    for limit in [50usize, 100, 200, 500, 1000] {
                        if ui
                            .selectable_label(self.log_limit == limit, limit.to_string())
                            .clicked()
                        {
                            self.log_limit = limit;
                            let selected = limit;
                            self.send_request("logs.tail", json!({ "limit": selected }));
                        }
                    }
                });
        });
        ui.add_space(3.0);

        let mut text = self
            .logs
            .iter()
            .map(|line| {
                let level = line.get("level").and_then(Value::as_str).unwrap_or("INFO");
                let message = line.get("message").and_then(Value::as_str).unwrap_or("");
                format!("[{level}] {message}")
            })
            .collect::<Vec<_>>()
            .join("\n");
        if text.is_empty() {
            text = strings
                .pick("(no log lines yet)", "(henüz log yok)", "(логов пока нет)")
                .to_string();
        }
        ui.add(
            TextEdit::multiline(&mut text)
                .font(TextStyle::Monospace)
                .desired_rows(9)
                .desired_width(f32::INFINITY)
                .interactive(false),
        );
    }

    fn draw_settings(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        accent: Color32,
        theme_mode: ThemeMode,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(strings.pick(
                    "Phone settings",
                    "Telefon ayarları",
                    "Настройки телефона",
                ))
                .font(FontId::proportional(13.5))
                .strong(),
            );
            ui.label(
                RichText::new(format!("rev {}", self.settings_rev))
                    .font(FontId::proportional(10.5))
                    .color(MUTED),
            );
            if ui
                .small_button(strings.pick("↺ Reload", "↺ Yeniden Yükle", "↺ Перезагрузить"))
                .clicked()
            {
                self.send_request("settings.schema", json!({}));
                self.send_request("settings.get", json!({}));
            }
        });

        if self.settings_conflict {
            self.banner(
                ui,
                theme_mode,
                strings.pick(
                    "Settings changed on the phone (revision conflict). The latest values were reloaded — review and save again.",
                    "Ayarlar telefonda değişti (revizyon çakışması). En güncel değerler yeniden yüklendi — kontrol edip tekrar kaydedin.",
                    "Настройки изменились на телефоне (конфликт ревизий). Загружены свежие значения — проверьте и сохраните снова.",
                ),
                AMBER,
            );
        }
        if let Some(notice) = &self.settings_notice {
            match notice {
                SettingsNotice::Saved => self.banner(
                    ui,
                    theme_mode,
                    strings.pick(
                        "✓ Saved to phone",
                        "✓ Telefona kaydedildi",
                        "✓ Сохранено на телефон",
                    ),
                    GREEN,
                ),
                SettingsNotice::Error(message) => {
                    self.banner(ui, theme_mode, &format!("✗ {message}"), RED);
                }
            }
        }

        let groups = self
            .schema
            .as_ref()
            .and_then(|schema| schema.get("groups"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        if groups.is_empty() {
            ui.label(
                RichText::new(strings.pick(
                    "Waiting for the phone's settings schema...",
                    "Telefonun ayar şeması bekleniyor...",
                    "Ожидание схемы настроек телефона...",
                ))
                .font(FontId::proportional(11.0))
                .color(MUTED),
            );
            return;
        }

        for group in &groups {
            let group_id = group.get("id").and_then(Value::as_str).unwrap_or("group");
            let title = localized(group.get("title"), strings, group_id);
            egui::CollapsingHeader::new(
                RichText::new(title)
                    .font(FontId::proportional(12.0))
                    .strong(),
            )
            .id_salt(("mobile_settings_group", group_id))
            .default_open(true)
            .show(ui, |ui| {
                if let Some(fields) = group.get("fields").and_then(Value::as_array) {
                    for field in fields {
                        self.draw_field(ui, field, strings);
                    }
                }
            });
        }

        ui.add_space(6.0);
        let changed = self.changed_settings();
        ui.horizontal_wrapped(|ui| {
            let save = ui.add_enabled(
                !changed.is_empty(),
                egui::Button::new(
                    RichText::new(strings.pick(
                        "💾 Save to phone",
                        "💾 Telefona kaydet",
                        "💾 Сохранить на телефон",
                    ))
                    .font(FontId::proportional(12.0))
                    .color(Color32::WHITE),
                )
                .fill(accent)
                .rounding(egui::Rounding::same(8.0)),
            );
            if save.clicked() {
                let rev = self.settings_rev;
                self.send_request("settings.put", json!({ "rev": rev, "values": changed }));
            }
            if ui
                .button(strings.pick(
                    "Revert changes",
                    "Değişiklikleri geri al",
                    "Отменить изменения",
                ))
                .clicked()
            {
                self.settings_edit = self.settings_values.clone();
                self.field_buffers.clear();
                self.settings_notice = None;
                self.settings_conflict = false;
            }
            if !changed.is_empty() {
                ui.label(
                    RichText::new(format!("{} field(s) changed", changed.len()))
                        .font(FontId::proportional(10.5))
                        .color(AMBER),
                );
            }
        });
    }

    fn draw_field(&mut self, ui: &mut Ui, field: &Value, strings: &Strings) {
        let Some(key) = field.get("key").and_then(Value::as_str) else {
            return;
        };
        let key = key.to_string();
        let kind = field.get("kind").and_then(Value::as_str).unwrap_or("text");
        let label = localized(field.get("label"), strings, &key);
        let secret = field
            .get("secret")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let multiline = field
            .get("multiline")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let help = field
            .get("help")
            .filter(|help| !help.is_null())
            .map(|help| localized(Some(help), strings, ""));
        let current = self.settings_edit.get(&key).cloned().unwrap_or(Value::Null);

        let mut update: Option<Value> = None;
        match kind {
            "bool" => {
                let mut value = current.as_bool().unwrap_or(false);
                if ui
                    .checkbox(
                        &mut value,
                        RichText::new(&label).font(FontId::proportional(11.5)),
                    )
                    .changed()
                {
                    update = Some(Value::Bool(value));
                }
            }
            "int" => {
                let min = field
                    .get("min")
                    .and_then(Value::as_i64)
                    .unwrap_or(i64::MIN / 2);
                let max = field
                    .get("max")
                    .and_then(Value::as_i64)
                    .unwrap_or(i64::MAX / 2);
                let mut value = current.as_i64().unwrap_or(0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                    if ui
                        .add(egui::DragValue::new(&mut value).range(min..=max))
                        .changed()
                    {
                        update = Some(json!(value));
                    }
                });
            }
            "float" => {
                let min = field
                    .get("min")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::MIN / 4.0);
                let max = field
                    .get("max")
                    .and_then(Value::as_f64)
                    .unwrap_or(f64::MAX / 4.0);
                let mut value = current.as_f64().unwrap_or(0.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                    if ui
                        .add(egui::DragValue::new(&mut value).speed(0.1).range(min..=max))
                        .changed()
                    {
                        update = Some(json!(value));
                    }
                });
            }
            "enum" => {
                let options = field
                    .get("options")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let selected_label = options
                    .iter()
                    .find(|option| option.get("value") == Some(&current))
                    .map(|option| localized(option.get("label"), strings, ""))
                    .filter(|text| !text.is_empty())
                    .unwrap_or_else(|| value_display(&current));
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                    egui::ComboBox::from_id_salt(("mobile_enum", &key))
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for option in &options {
                                let value = option.get("value").cloned().unwrap_or(Value::Null);
                                let text =
                                    localized(option.get("label"), strings, &value_display(&value));
                                if ui.selectable_label(current == value, text).clicked() {
                                    update = Some(value.clone());
                                }
                            }
                        });
                });
            }
            "color" => {
                let as_array = current.is_array();
                let mut rgb = parse_color_value(&current).unwrap_or([0x3b, 0x82, 0xf6]);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        update = Some(if as_array {
                            json!([rgb[0], rgb[1], rgb[2]])
                        } else {
                            Value::String(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
                        });
                    }
                    ui.label(
                        RichText::new(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
                            .font(FontId::monospace(10.0))
                            .color(MUTED),
                    );
                });
            }
            "string_list" => {
                let buffer = self.field_buffers.entry(key.clone()).or_insert_with(|| {
                    current
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .map(value_display)
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                        .unwrap_or_default()
                });
                ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                let response = ui.add(
                    TextEdit::multiline(buffer)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text(strings.pick(
                            "one item per line",
                            "her satıra bir öğe",
                            "по одному на строку",
                        )),
                );
                if response.changed() {
                    update = Some(Value::Array(
                        buffer
                            .lines()
                            .map(|line| Value::String(line.trim().to_string()))
                            .filter(|line| !line.as_str().unwrap_or("").is_empty())
                            .collect(),
                    ));
                }
            }
            "object" => {
                let buffer = self
                    .field_buffers
                    .entry(key.clone())
                    .or_insert_with(|| serde_json::to_string_pretty(&current).unwrap_or_default());
                ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                let response = ui.add(
                    TextEdit::multiline(buffer)
                        .font(TextStyle::Monospace)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                if response.changed() {
                    match serde_json::from_str::<Value>(buffer) {
                        Ok(value) => update = Some(value),
                        Err(error) => {
                            ui.label(
                                RichText::new(format!("✗ {error}"))
                                    .font(FontId::proportional(10.0))
                                    .color(RED),
                            );
                        }
                    }
                }
            }
            _ => {
                let buffer = self
                    .field_buffers
                    .entry(key.clone())
                    .or_insert_with(|| current.as_str().unwrap_or("").to_string());
                ui.label(RichText::new(&label).font(FontId::proportional(11.5)));
                let response = if multiline {
                    ui.add(
                        TextEdit::multiline(buffer)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    )
                } else {
                    ui.add(
                        TextEdit::singleline(buffer)
                            .password(secret)
                            .desired_width(f32::INFINITY),
                    )
                };
                if response.changed() {
                    update = Some(Value::String(buffer.clone()));
                }
                if response.hovered() {
                    if let Some(help) = &help {
                        response.clone().on_hover_text(help);
                    }
                }
            }
        }

        if let Some(value) = update {
            self.settings_edit.insert(key, value);
        }
        if let Some(help) = &help {
            ui.label(
                RichText::new(help)
                    .font(FontId::proportional(9.5))
                    .color(MUTED),
            );
        }
        ui.add_space(2.0);
    }

    fn changed_settings(&self) -> Map<String, Value> {
        let mut changed = Map::new();
        for (key, value) in &self.settings_edit {
            if self.settings_values.get(key) != Some(value) {
                changed.insert(key.clone(), value.clone());
            }
        }
        changed
    }

    fn draw_import_dialog(
        &mut self,
        ui: &mut Ui,
        local_rows: &[LocalAccountRow],
        local_accounts: &[Arc<Mutex<Account>>],
        strings: &Strings,
    ) {
        if !self.import_open {
            return;
        }

        let mut open = self.import_open;
        egui::Window::new(strings.pick("Import PC accounts to phone", "PC hesaplarını telefona aktar", "Импорт аккаунтов ПК на телефон"))
            .open(&mut open)
            .resizable(true)
            .default_width(520.0)
            .show(ui.ctx(), |ui| {
                ui.label(
                    RichText::new(strings.pick(
                        "Passwords are sent once over the pinned TLS connection and are never returned by the phone.",
                        "Şifreler sabitlenmiş TLS bağlantısı üzerinden bir kez gönderilir; telefon bunları asla geri döndürmez.",
                        "Пароли передаются один раз по закреплённому TLS и никогда не возвращаются телефоном.",
                    ))
                    .font(FontId::proportional(10.5))
                    .color(MUTED),
                );
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(strings.pick("Merge policy:", "Birleştirme:", "Слияние:"));
                    let skip_label = strings.pick("Skip existing", "Mevcutları atla", "Пропускать");
                    let replace_label = strings.pick("Replace existing", "Mevcutları değiştir", "Заменять");
                    for (policy, label) in [(MergePolicy::Skip, skip_label), (MergePolicy::Replace, replace_label)] {
                        if ui.selectable_label(self.import_merge == policy, label).clicked() {
                            self.import_merge = policy;
                        }
                    }
                    if ui.small_button(strings.pick("Select all", "Tümünü seç", "Выбрать все")).clicked() {
                        self.import_selected = local_rows.iter().map(|row| row.id).collect();
                    }
                    if ui.small_button(strings.pick("Clear", "Temizle", "Очистить")).clicked() {
                        self.import_selected.clear();
                    }
                });

                ui.separator();
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    if local_rows.is_empty() {
                        ui.label(strings.pick("No local accounts.", "Yerel hesap yok.", "Нет локальных аккаунтов."));
                    }
                    for row in local_rows {
                        ui.horizontal_wrapped(|ui| {
                            let mut selected = self.import_selected.contains(&row.id);
                            if ui.checkbox(&mut selected, "").changed() {
                                if selected {
                                    self.import_selected.insert(row.id);
                                } else {
                                    self.import_selected.remove(&row.id);
                                }
                            }
                            ui.label(RichText::new(&row.username).font(FontId::proportional(11.5)).strong());
                            let details = if row.steam_id == 0 {
                                format!("{} games", row.games)
                            } else {
                                format!("SteamID {} · {} games", row.steam_id, row.games)
                            };
                            ui.label(RichText::new(details).font(FontId::proportional(10.5)).color(MUTED));
                        });
                    }
                });

                if let Some(result) = &self.import_result {
                    ui.add_space(4.0);
                    let color = if result.starts_with('✓') && !result.contains('✗') {
                        GREEN
                    } else {
                        AMBER
                    };
                    ui.label(RichText::new(result).font(FontId::proportional(10.5)).color(color));
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let send = ui.add_enabled(
                        !self.import_selected.is_empty(),
                        egui::Button::new(
                            RichText::new(strings.pick("⬆ Send to phone", "⬆ Telefona gönder", "⬆ Отправить"))
                                .font(FontId::proportional(12.0)),
                        ),
                    );
                    if send.clicked() {
                        self.send_import(local_accounts);
                    }
                    if ui.button(strings.btn_cancel).clicked() {
                        self.import_open = false;
                    }
                });
            });
        self.import_open = open;
    }

    fn send_import(&mut self, local_accounts: &[Arc<Mutex<Account>>]) {
        let merge = match self.import_merge {
            MergePolicy::Skip => "skip",
            MergePolicy::Replace => "replace",
        };
        let mut entries = Vec::new();
        for account in local_accounts {
            let Ok(account) = account.lock() else {
                continue;
            };
            if !self.import_selected.contains(&account.id) {
                continue;
            }
            entries.push(json!({
                "username": account.username,
                "password": account.password,
                "shared_secret": account.shared_secret.clone(),
                "custom_title": if account.custom_title.trim().is_empty() {
                    Value::Null
                } else {
                    Value::String(account.custom_title.clone())
                },
                "proxy": account.proxy.clone(),
                "backup_proxy": account.backup_proxy.clone(),
                "preset_enabled": account.game_preset_enabled,
                "preset_games": account
                    .preset_games
                    .iter()
                    .map(|game| json!({ "app_id": game.app_id, "name": game.name }))
                    .collect::<Vec<_>>(),
                "preset_start_hour": account.preset_start_hour,
                "preset_end_hour": account.preset_end_hour,
                "games": account
                    .games
                    .iter()
                    .map(|game| json!({ "app_id": game.app_id, "name": game.name }))
                    .collect::<Vec<_>>(),
            }));
        }

        if entries.is_empty() {
            self.import_result = Some("No accounts selected".to_string());
            return;
        }
        self.import_result = Some("Sending...".to_string());
        self.send_request(
            "accounts.add",
            json!({ "merge": merge, "accounts": entries }),
        );
    }
}

fn collect_local_accounts(accounts: &[Arc<Mutex<Account>>]) -> Vec<LocalAccountRow> {
    let mut rows = Vec::new();
    for account in accounts {
        if let Ok(account) = account.lock() {
            rows.push(LocalAccountRow {
                id: account.id,
                username: account.username.clone(),
                steam_id: account.steam_id,
                games: account.games.len(),
            });
        }
    }
    rows
}

fn localized(value: Option<&Value>, strings: &Strings, fallback: &str) -> String {
    let Some(Value::Object(map)) = value else {
        return fallback.to_string();
    };
    let key = match strings.lang {
        Language::English => "en",
        Language::Turkish => "tr",
        Language::Russian => "ru",
    };
    map.get(key)
        .and_then(Value::as_str)
        .or_else(|| map.get("en").and_then(Value::as_str))
        .unwrap_or(fallback)
        .to_string()
}

fn value_display(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn status_color(status: &str) -> Color32 {
    let status = status.to_ascii_lowercase();
    if status.contains("boost") || status == "online" {
        GREEN
    } else if status.contains("error") || status.contains("ban") || status.contains("fail") {
        RED
    } else if status.contains("connect")
        || status.contains("paus")
        || status.contains("guard")
        || status.contains("reconnect")
    {
        AMBER
    } else {
        MUTED
    }
}

fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

/// Colors may arrive as `"#rrggbb"` or as an `[r, g, b]` array.
fn parse_color_value(value: &Value) -> Option<[u8; 3]> {
    if let Some(text) = value.as_str() {
        return parse_hex_color(text);
    }
    let items = value.as_array()?;
    if items.len() < 3 {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (index, slot) in rgb.iter_mut().enumerate() {
        *slot = items[index].as_u64()?.min(255) as u8;
    }
    Some(rgb)
}

fn short_time(timestamp: &str) -> String {
    timestamp.replace('T', " ").chars().take(19).collect()
}

fn format_uptime(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    if hours > 0 {
        format!("up {hours}h {minutes}m")
    } else {
        format!("up {minutes}m")
    }
}

fn format_import_result(result: &Value) -> String {
    let added = result.get("added").and_then(Value::as_u64).unwrap_or(0);
    let skipped = result.get("skipped").and_then(Value::as_u64).unwrap_or(0);
    let errors = result
        .get("errors")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut text = format!("✓ Added {added}, skipped {skipped}");
    for error in errors {
        let username = error.get("username").and_then(Value::as_str).unwrap_or("?");
        let message = error
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("error");
        text.push_str(&format!("\n✗ {username}: {message}"));
    }
    text
}
