//! Self-signed TLS identity for the phone -> PC server.
//!
//! The PC generates one key pair on first start and persists it in the app
//! config directory. Every install therefore has a stable SHA-256 fingerprint
//! that the phone stores while pairing and pins on later connections.

use std::sync::Arc;

use rcgen::generate_simple_self_signed;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::ServerConfig;
use sha2::{Digest, Sha256};

pub struct ServerIdentity {
    pub config: Arc<ServerConfig>,
    /// Lowercase hex SHA-256 of the DER certificate.
    pub fingerprint: String,
}

pub fn config_dir() -> std::path::PathBuf {
    let config = crate::data::AppConfig::config_path();
    config
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("remote_host")
}

pub fn load_or_create() -> Result<ServerIdentity, String> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir).map_err(|error| format!("remote dir: {error}"))?;
    let cert_path = dir.join("server_cert.der");
    let key_path = dir.join("server_key.der");

    let existing = match (std::fs::read(&cert_path), std::fs::read(&key_path)) {
        (Ok(cert), Ok(key)) if !cert.is_empty() && !key.is_empty() => Some((cert, key)),
        _ => None,
    };

    let (cert_der, key_der) = match existing {
        Some(pair) => pair,
        None => {
            let generated = generate_simple_self_signed(vec![
                "supboost.local".to_string(),
                "localhost".to_string(),
            ])
            .map_err(|error| format!("generate certificate: {error}"))?;
            let cert = generated.cert.der().to_vec();
            let key = generated.key_pair.serialize_der();
            std::fs::write(&cert_path, &cert)
                .map_err(|error| format!("write certificate: {error}"))?;
            std::fs::write(&key_path, &key).map_err(|error| format!("write key: {error}"))?;
            (cert, key)
        }
    };

    let certificate = CertificateDer::from(cert_der.clone());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| format!("TLS versions: {error}"))?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .map_err(|error| format!("TLS certificate: {error}"))?;

    let fingerprint = hex::encode(Sha256::digest(&cert_der));
    Ok(ServerIdentity {
        config: Arc::new(config),
        fingerprint,
    })
}
