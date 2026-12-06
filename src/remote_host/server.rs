//! TLS listener and request dispatcher for the phone -> PC server.

use std::net::Ipv4Addr;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_rustls::TlsAcceptor;

use super::{protocol, schema, service, state};
use crate::data::AppSettings;
use crate::logger;

struct Auth {
    device_id: String,
    name: String,
    scopes: Vec<String>,
    trusted: bool,
}

pub async fn run(
    port: u16,
    acceptor: TlsAcceptor,
    fingerprint: String,
    tx: broadcast::Sender<u64>,
) {
    let generation = state::generation();
    let mut shutdown = tx.subscribe();

    let listener = loop {
        if !state::is_enabled() || state::generation() != generation {
            return;
        }
        match TcpListener::bind(("0.0.0.0", port)).await {
            Ok(listener) => break listener,
            Err(error) => {
                state::set_error(Some(format!("bind 0.0.0.0:{port}: {error}")));
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                    _ = shutdown.recv() => {
                        if !state::is_enabled() || state::generation() != generation {
                            return;
                        }
                    }
                }
            }
        }
    };

    state::set_error(None);
    state::set_running(true);
    state::set_lan_addrs(collect_lan_addrs(port));
    if state::pair_code().is_none() {
        state::rotate_pair_code();
    }
    logger::log_info(&format!("PC remote server listening on 0.0.0.0:{port}"));

    let mut connections = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            _ = shutdown.recv() => break,
            _ = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, peer)) => {
                        let acceptor = acceptor.clone();
                        let fingerprint = fingerprint.clone();
                        let conn_shutdown = tx.subscribe();
                        let connection_generation = generation;
                        connections.spawn(async move {
                            if let Err(error) = handle_connection(
                                stream,
                                peer,
                                acceptor,
                                &fingerprint,
                                conn_shutdown,
                                connection_generation,
                            ).await {
                                log::debug!("remote connection closed: {error}");
                            }
                        });
                    }
                    Err(error) => {
                        state::set_error(Some(format!("accept: {error}")));
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                }
            }
        }
    }

    connections.abort_all();
    drop(listener);
    state::set_running(false);
    state::set_lan_addrs(Vec::new());
    logger::log_info("PC remote server stopped");
}

async fn handle_connection(
    stream: TcpStream,
    _peer: std::net::SocketAddr,
    acceptor: TlsAcceptor,
    fingerprint: &str,
    mut shutdown: broadcast::Receiver<u64>,
    generation: u64,
) -> Result<(), String> {
    let mut tls = tokio::select! {
        _ = shutdown.recv() => return Ok(()),
        result = tokio::time::timeout(Duration::from_secs(15), acceptor.accept(stream)) => {
            match result {
                Ok(Ok(stream)) => stream,
                Ok(Err(error)) => return Err(format!("TLS handshake: {error}")),
                Err(_) => return Err("TLS handshake timed out".to_string()),
            }
        }
    };

    let mut auth: Option<Auth> = None;

    loop {
        if state::generation() != generation {
            break;
        }
        let frame = tokio::select! {
            _ = shutdown.recv() => break,
            frame = protocol::read_frame(&mut tls) => frame,
        };
        let value = match frame {
            Ok(Some(value)) => value,
            Ok(None) => break,
            Err(error) => return Err(error),
        };

        let request: protocol::ClientFrame = match serde_json::from_value(value) {
            Ok(request) => request,
            Err(error) => {
                let response = protocol::ServerFrame::err(
                    Value::Null,
                    protocol::ErrorBody::new("invalid", error.to_string()),
                );
                write_response(&mut tls, &response).await?;
                continue;
            }
        };

        if request.kind.as_deref() == Some("event") {
            continue;
        }
        let id = request.id.clone();
        let response = if request.method == "hello" {
            match hello(&request.params, fingerprint) {
                Ok((result, new_auth)) => {
                    auth = Some(new_auth);
                    protocol::ServerFrame::ok(id, result)
                }
                Err(error) => protocol::ServerFrame::err(id, error),
            }
        } else if auth.is_none() {
            protocol::ServerFrame::err(
                id,
                protocol::ErrorBody::new("auth", "Send hello before any other request."),
            )
        } else {
            let auth = auth.as_ref().unwrap();
            match dispatch(&request.method, &request.params, auth) {
                Ok(result) => protocol::ServerFrame::ok(id, result),
                Err(error) => protocol::ServerFrame::err(id, error),
            }
        };

        write_response(&mut tls, &response).await?;
    }

    Ok(())
}

async fn write_response<W>(writer: &mut W, response: &protocol::ServerFrame) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    let value =
        serde_json::to_value(response).map_err(|error| format!("encode response: {error}"))?;
    protocol::write_frame(writer, &value).await
}

fn hello(params: &Value, fingerprint: &str) -> Result<(Value, Auth), protocol::ErrorBody> {
    let proto = params.get("proto").and_then(Value::as_u64).unwrap_or(1);
    if proto != 1 {
        return Err(protocol::ErrorBody::new(
            "proto",
            format!("Unsupported protocol version {proto}; this server speaks v1."),
        ));
    }

    let token = params.get("token").and_then(Value::as_str).unwrap_or("");
    if !token.is_empty() {
        let device = state::find_by_token(token).ok_or_else(|| {
            protocol::ErrorBody::new("auth", "Unknown device token. Pair this phone again.")
        })?;
        state::touch_device(&device.id);
        let auth = Auth {
            device_id: device.id,
            name: device.name,
            scopes: device.scopes,
            trusted: device.trusted,
        };
        let result = hello_result(&auth, fingerprint, None);
        return Ok((result, auth));
    }

    let code = params
        .get("pair_code")
        .and_then(Value::as_str)
        .unwrap_or("");
    if code.is_empty() {
        return Err(protocol::ErrorBody::new(
            "pairing_required",
            "Open the PC Connection server on the PC and enter the pairing code.",
        ));
    }
    state::verify_pair_code(code)
        .map_err(|(code, message)| protocol::ErrorBody::new(code, message))?;

    let device_id = params
        .get("device_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("phone-{}", state::random_hex(8)));
    let name = params
        .get("client_name")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .or_else(|| params.get("client").and_then(Value::as_str))
        .unwrap_or("Phone")
        .to_string();

    let token = state::random_hex(32);
    let scopes = vec![
        "read".to_string(),
        "settings".to_string(),
        "accounts".to_string(),
        "full".to_string(),
    ];
    let device = state::upsert_device(&device_id, &name, &token, scopes.clone());
    state::rotate_pair_code();

    let auth = Auth {
        device_id: device.id,
        name,
        scopes,
        trusted: device.trusted,
    };
    let result = hello_result(&auth, fingerprint, Some(token));
    logger::log_info(&format!("Remote device paired: {}", auth.name));
    Ok((result, auth))
}

fn hello_result(auth: &Auth, fingerprint: &str, token: Option<String>) -> Value {
    let mut result = json!({
        "server": {
            "name": "SupBoost Desktop",
            "version": env!("CARGO_PKG_VERSION"),
            "platform": "windows",
            "device_id": state::server_id(),
        },
        "client": {
            "device_id": auth.device_id,
            "name": auth.name,
            "trusted": auth.trusted,
        },
        "scopes": auth.scopes,
        "settings_rev": crate::remote_host::settings_rev(),
        "cert_fingerprint": fingerprint,
    });
    if let Some(token) = token {
        result["token"] = Value::String(token);
    }
    result
}

fn require(auth: &Auth, scope: &str) -> Result<(), protocol::ErrorBody> {
    if auth
        .scopes
        .iter()
        .any(|value| value == "full" || value == scope)
    {
        Ok(())
    } else {
        Err(protocol::ErrorBody::new(
            "denied",
            format!("This device does not have the '{scope}' scope."),
        ))
    }
}

fn dispatch(method: &str, params: &Value, auth: &Auth) -> Result<Value, protocol::ErrorBody> {
    match method {
        "ping" => Ok(json!({"pong": true, "time": service::now_unix()})),

        "status.get" => {
            require(auth, "read")?;
            Ok(service::status())
        }
        "accounts.list" => {
            require(auth, "read")?;
            Ok(json!({ "accounts": service::accounts_brief() }))
        }
        "accounts.detail" => {
            require(auth, "read")?;
            let id = id_param(params)?;
            service::account_detail(id)
                .ok_or_else(|| protocol::ErrorBody::new("not_found", "Account not found"))
        }
        "accounts.drops" => {
            require(auth, "read")?;
            let steam_id = params.get("steam_id").and_then(Value::as_u64).unwrap_or(0);
            Ok(service::drops(steam_id))
        }
        "accounts.inventory" => {
            require(auth, "read")?;
            let steam_id = params.get("steam_id").and_then(Value::as_u64).unwrap_or(0);
            Ok(service::inventory(steam_id))
        }
        "accounts.action" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            let action = params
                .get("action")
                .and_then(Value::as_str)
                .ok_or_else(|| protocol::ErrorBody::new("invalid", "action is required"))?;
            match action {
                "start" => service::start_account(id),
                "stop" => service::stop_account(id),
                "restart" => service::restart_account(id),
                other => {
                    return Err(protocol::ErrorBody::new(
                        "invalid",
                        format!("Unknown action '{other}'"),
                    ))
                }
            }
            .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "accounts.guard" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            let code = params.get("code").and_then(Value::as_str).unwrap_or("");
            service::submit_guard(id, code)
                .map_err(|error| protocol::ErrorBody::new("invalid", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "accounts.add" => {
            require(auth, "accounts")?;
            let result = accounts_add(params)?;
            audit(auth, method, params);
            Ok(result)
        }
        "accounts.transfer" => {
            // Exports Steam session tokens (never passwords) so the paired
            // phone can import the accounts. Restricted to full-scope devices.
            require(auth, "full")?;
            let id = params.get("id").and_then(Value::as_u64);
            let result = service::accounts_transfer(id);
            audit(auth, method, params);
            Ok(result)
        }
        "accounts.import" => {
            // Reverse transfer: a paired phone sends its Steam session tokens
            // so the PC can adopt the same accounts without passwords.
            require(auth, "full")?;
            let entries = params
                .get("accounts")
                .and_then(Value::as_array)
                .ok_or_else(|| protocol::ErrorBody::new("invalid", "accounts[] is required"))?;
            let result = accounts_import(entries)?;
            audit(auth, method, params);
            Ok(result)
        }
        "accounts.update" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            if service::account_detail(id).is_none() {
                return Err(protocol::ErrorBody::new("not_found", "Account not found"));
            }
            service::update_account(id, params)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "accounts.delete" => {
            require(auth, "full")?;
            let id = id_param(params)?;
            require_confirm(params, "Deleting an account")?;
            service::delete_account(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "accounts.health" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::refresh_health(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            Ok(json!({"ok": true}))
        }
        "accounts.refresh_games" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::refresh_games(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            Ok(json!({"ok": true}))
        }
        "accounts.refresh_inventory" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::refresh_inventory(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            Ok(json!({"ok": true}))
        }

        "inventory.sell_duplicates" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            require_confirm(params, "Selling duplicate cards")?;
            service::sell_duplicates(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "inventory.smart_auto_sell" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::smart_auto_sell(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "market.load" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::load_market(id);
            Ok(json!({"ok": true}))
        }
        "market.listings" => {
            require(auth, "read")?;
            Ok(service::market_listings())
        }
        "market.cancel" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            let listing_id = params
                .get("listing_id")
                .and_then(Value::as_str)
                .ok_or_else(|| protocol::ErrorBody::new("invalid", "listing_id is required"))?
                .to_string();
            require_confirm(params, "Cancelling a market listing")?;
            service::cancel_listing(id, listing_id);
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }

        "trade.request_url" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::request_trade_url(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            Ok(json!({"ok": true}))
        }
        "trade.url_result" => {
            require(auth, "read")?;
            Ok(match service::take_trade_url_result() {
                Some((ok, message)) => json!({"ready": true, "ok": ok, "message": message}),
                None => json!({"ready": false, "busy": service::trade_busy()}),
            })
        }
        "trade.accept_gifts" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::accept_gifts(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "free_games.claim" => {
            require(auth, "accounts")?;
            service::claim_free_games();
            Ok(json!({"ok": true}))
        }
        "discovery.complete" => {
            require(auth, "accounts")?;
            let id = id_param(params)?;
            service::complete_discovery(id)
                .map_err(|error| protocol::ErrorBody::new("internal", error))?;
            Ok(json!({"ok": true}))
        }

        "settings.schema" => {
            require(auth, "settings")?;
            Ok(schema::build(&service::settings()))
        }
        "settings.get" => {
            require(auth, "settings")?;
            let settings = service::settings();
            let mut values = serde_json::to_value(&settings)
                .map_err(|error| protocol::ErrorBody::new("internal", error.to_string()))?;
            schema::mask_secrets(&mut values);
            Ok(json!({"rev": crate::remote_host::settings_rev(), "values": values}))
        }
        "settings.put" => {
            require(auth, "settings")?;
            let result = settings_put(params)?;
            audit(auth, method, params);
            Ok(result)
        }

        "logs.tail" => {
            require(auth, "read")?;
            let limit = params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(200)
                .clamp(1, 1000) as usize;
            let lines = service::log_lines(limit)
                .into_iter()
                .map(|(level, message)| json!({"level": level, "message": message}))
                .collect::<Vec<_>>();
            Ok(json!({ "lines": lines }))
        }

        "drops.scan" => {
            require(auth, "accounts")?;
            service::scan_active_drops();
            Ok(json!({"ok": true}))
        }
        "inventory.refresh" => {
            require(auth, "accounts")?;
            service::refresh_inventories();
            Ok(json!({"ok": true}))
        }

        "system.info" => {
            require(auth, "read")?;
            Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "remote_version": 1,
                "platform": "windows",
                "server_id": state::server_id(),
                "port": state::port(),
                "uptime_secs": state::uptime_secs(),
                "running": state::RUNNING.load(std::sync::atomic::Ordering::SeqCst),
                "cert_fingerprint": state::fingerprint(),
            }))
        }
        "system.restart" => {
            require(auth, "full")?;
            logger::log_info("Remote requested a restart. Restart the desktop app to apply.");
            audit(auth, method, params);
            Ok(json!({"ok": true, "note": "Restart the desktop app manually."}))
        }
        "system.pair_code" => {
            require(auth, "settings")?;
            Ok(json!({"pair_code": state::rotate_pair_code()}))
        }
        "system.revoke" => {
            require(auth, "full")?;
            let id = params.get("id").and_then(Value::as_str).unwrap_or("");
            state::remove_device(id);
            audit(auth, method, params);
            Ok(json!({"ok": true}))
        }
        "system.trust" => {
            require(auth, "full")?;
            let id = params.get("id").and_then(Value::as_str).unwrap_or("");
            let trusted = params
                .get("trusted")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            state::set_trusted(id, trusted);
            Ok(json!({"ok": true}))
        }

        other => Err(protocol::ErrorBody::new(
            "not_found",
            format!("Unknown method '{other}'"),
        )),
    }
}

fn accounts_add(params: &Value) -> Result<Value, protocol::ErrorBody> {
    let merge = params
        .get("merge")
        .and_then(Value::as_str)
        .unwrap_or("skip");
    let entries = params
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or_else(|| protocol::ErrorBody::new("invalid", "accounts[] is required"))?;

    let mut added = 0_u64;
    let mut skipped = 0_u64;
    let mut errors: Vec<Value> = Vec::new();

    for entry in entries {
        let username = entry
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if username.is_empty() {
            errors.push(json!({"username": "", "error": "missing username"}));
            continue;
        }

        let existing = service::accounts_brief().into_iter().find(|view| {
            view.get("username")
                .and_then(Value::as_str)
                .map(|name| name.eq_ignore_ascii_case(&username))
                .unwrap_or(false)
        });
        if let Some(existing) = existing {
            if merge != "replace" {
                skipped += 1;
                continue;
            }
            if let Some(id) = existing.get("id").and_then(Value::as_u64) {
                if let Err(error) = service::delete_account(id) {
                    errors.push(json!({"username": username, "error": error}));
                    continue;
                }
            }
        }

        match service::add_account(entry) {
            Ok(_) => added += 1,
            Err(error) => errors.push(json!({"username": username, "error": error})),
        }
    }

    Ok(json!({"added": added, "skipped": skipped, "errors": errors}))
}

/// Adopts accounts exported by a paired phone. Entries contain a Steam session
/// token instead of a password, so `update_account` learns the token fields and
/// the worker can sign in without the password being known.
fn accounts_import(entries: &[Value]) -> Result<Value, protocol::ErrorBody> {
    let mut imported = 0_u64;
    let mut updated = 0_u64;
    let mut skipped = 0_u64;
    let mut errors: Vec<Value> = Vec::new();

    for entry in entries {
        let username = entry
            .get("username")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if username.is_empty() {
            skipped += 1;
            errors.push(json!({"username": "", "error": "missing username"}));
            continue;
        }

        let existing = service::accounts_brief().into_iter().find(|view| {
            view.get("username")
                .and_then(Value::as_str)
                .map(|name| name.eq_ignore_ascii_case(&username))
                .unwrap_or(false)
        });

        let id = if let Some(existing) = existing {
            let Some(id) = existing.get("id").and_then(Value::as_u64) else {
                skipped += 1;
                continue;
            };
            if let Err(error) = service::update_account(id, entry) {
                errors.push(json!({"username": username, "error": error}));
                continue;
            }
            updated += 1;
            id
        } else {
            match service::add_account(entry) {
                Ok(id) => {
                    imported += 1;
                    id
                }
                Err(error) => {
                    errors.push(json!({"username": username, "error": error}));
                    continue;
                }
            }
        };

        let has_token = entry
            .get("refresh_token")
            .and_then(Value::as_str)
            .map(|token| !token.trim().is_empty())
            .unwrap_or(false);
        if has_token {
            if let Err(error) = service::start_account(id) {
                errors.push(json!({"username": username, "error": error}));
            }
        }
    }

    Ok(json!({
        "ok": true,
        "imported": imported,
        "updated": updated,
        "skipped": skipped,
        "errors": errors,
    }))
}

fn settings_put(params: &Value) -> Result<Value, protocol::ErrorBody> {
    let values = params
        .get("values")
        .and_then(Value::as_object)
        .ok_or_else(|| protocol::ErrorBody::new("invalid", "values{} is required"))?;
    let requested_rev = params.get("rev").and_then(Value::as_u64).unwrap_or(0);
    let current_rev = crate::remote_host::settings_rev();
    if requested_rev != 0 && requested_rev != current_rev {
        return Err(protocol::ErrorBody::new(
            "conflict",
            format!("Settings changed on the PC (rev {current_rev}, phone sent {requested_rev}). Reload and retry."),
        ));
    }

    let current: AppSettings = service::settings();
    let mut snapshot = serde_json::to_value(&current)
        .map_err(|error| protocol::ErrorBody::new("internal", error.to_string()))?;
    let object = snapshot.as_object_mut().ok_or_else(|| {
        protocol::ErrorBody::new("internal", "settings did not serialise to an object")
    })?;

    for (key, value) in values {
        if !object.contains_key(key) {
            continue;
        }
        if schema::is_secret(key) && value.as_str() == Some("********") {
            continue;
        }
        object.insert(key.clone(), value.clone());
    }

    let updated: AppSettings = serde_json::from_value(snapshot).map_err(|error| {
        protocol::ErrorBody::new("invalid", format!("This value is not valid: {error}"))
    })?;
    service::save_settings(&updated)
        .map_err(|error| protocol::ErrorBody::new("internal", error))?;
    Ok(json!({"rev": crate::remote_host::settings_rev()}))
}

fn id_param(params: &Value) -> Result<u64, protocol::ErrorBody> {
    params
        .get("id")
        .and_then(Value::as_u64)
        .ok_or_else(|| protocol::ErrorBody::new("invalid", "numeric id is required"))
}

fn require_confirm(params: &Value, action: &str) -> Result<(), protocol::ErrorBody> {
    if params
        .get("confirm")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        Ok(())
    } else {
        Err(protocol::ErrorBody::new(
            "denied",
            format!("{action} requires confirm=true."),
        ))
    }
}

fn audit(auth: &Auth, method: &str, params: &Value) {
    let summary = params
        .get("action")
        .and_then(Value::as_str)
        .or_else(|| params.get("id").and_then(Value::as_str))
        .map(|value| format!(" ({value})"))
        .unwrap_or_default();
    logger::log_info(&format!(
        "Remote action: {} ({}) -> {method}{summary}",
        auth.name, auth.device_id
    ));
}

fn collect_lan_addrs(port: u16) -> Vec<String> {
    let mut addresses = Vec::new();
    if let Ok(interfaces) = if_addrs::get_if_addrs() {
        for interface in interfaces {
            if interface.addr.is_loopback() {
                continue;
            }
            if let if_addrs::IfAddr::V4(v4) = interface.addr {
                let ip: Ipv4Addr = v4.ip;
                if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
                    continue;
                }
                let octets = ip.octets();
                let tailscale = octets[0] == 100 && (64..=127).contains(&octets[1]);
                let entry = if tailscale {
                    format!("{ip}:{port} (Tailscale)")
                } else {
                    format!("{ip}:{port}")
                };
                if !addresses.contains(&entry) {
                    addresses.push(entry);
                }
            }
        }
    }
    addresses
}
