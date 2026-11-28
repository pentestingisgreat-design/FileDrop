//! TLS identity generation and certificate fingerprint pinning.
//!
//! FileDrop does not use a public CA. Each device generates a self-signed
//! certificate once and publishes its SHA-256 fingerprint over local discovery.
//! Clients pin that fingerprint for every connection, which prevents a
//! man-in-the-middle from substituting a different certificate even though the
//! certificate itself is not publicly trusted.

use std::fs;
use std::path::Path;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{ring, verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::storage::atomic_write;

const CERT_FILE: &str = "cert.pem";
const KEY_FILE: &str = "key.pem";

#[derive(Debug, Clone)]
pub struct TlsIdentity {
    pub cert_pem: String,
    pub key_pem: String,
    pub fingerprint: String,
}

/// Load this device's certificate/key, generating and persisting them on first
/// use. Private key material is written with owner-only permissions.
pub fn load_or_create_identity(dir: &Path) -> Result<TlsIdentity> {
    let cert_path = dir.join(CERT_FILE);
    let key_path = dir.join(KEY_FILE);
    if cert_path.is_file() && key_path.is_file() {
        let cert_pem = fs::read_to_string(&cert_path)?;
        let key_pem = fs::read_to_string(&key_path)?;
        if let Ok(identity) = from_pem(cert_pem, key_pem) {
            return Ok(identity);
        }
        tracing::warn!("stored TLS identity could not be parsed; regenerating");
    }
    let (cert_pem, key_pem) = generate_pem()?;
    let identity = from_pem(cert_pem, key_pem)?;
    atomic_write(&cert_path, identity.cert_pem.as_bytes())?;
    atomic_write(&key_path, identity.key_pem.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
    }
    tracing::info!(dir = %dir.display(), "generated new TLS identity");
    Ok(identity)
}

fn from_pem(cert_pem: String, key_pem: String) -> Result<TlsIdentity> {
    let mut cert_reader = cert_pem.as_bytes();
    let certs: Vec<CertificateDer<'static>> =
        rustls_pemfile::certs(&mut cert_reader).collect::<std::result::Result<_, _>>()?;
    let der = certs
        .first()
        .ok_or_else(|| Error::security("TLS certificate file is empty"))?;
    let fingerprint = sha256_hex(der.as_ref());
    Ok(TlsIdentity {
        cert_pem,
        key_pem,
        fingerprint,
    })
}

fn generate_pem() -> Result<(String, String)> {
    use rcgen::{CertificateParams, DnType, KeyPair};

    let key_pair =
        KeyPair::generate().map_err(|e| Error::security(format!("key generation failed: {e}")))?;
    let mut params = CertificateParams::new(vec![
        "filedrop.local".to_string(),
        "localhost".to_string(),
        "127.0.0.1".to_string(),
    ])
    .map_err(|e| Error::security(format!("certificate parameters failed: {e}")))?;
    params
        .distinguished_name
        .push(DnType::CommonName, "FileDrop Device");
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| Error::security(format!("certificate signing failed: {e}")))?;
    Ok((cert.pem(), key_pair.serialize_pem()))
}

/// Build a rustls server config from stored PEM material.
pub fn server_config(identity: &TlsIdentity) -> Result<Arc<ServerConfig>> {
    let mut cert_reader = identity.cert_pem.as_bytes();
    let certs: Vec<CertificateDer<'static>> =
        rustls_pemfile::certs(&mut cert_reader).collect::<std::result::Result<_, _>>()?;
    if certs.is_empty() {
        return Err(Error::security("no certificate available"));
    }
    let mut key_reader = identity.key_pem.as_bytes();
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_reader)?
        .ok_or_else(|| Error::security("no private key available"))?;

    let provider = Arc::new(ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::security(format!("TLS configuration failed: {e}")))?
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| Error::security(format!("TLS certificate rejected: {e}")))?;
    Ok(Arc::new(config))
}

/// Build a client config that trusts exactly one certificate fingerprint.
pub fn pinned_client_config(fingerprint: &str) -> Result<ClientConfig> {
    let expected = fingerprint.trim().to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::security("invalid certificate fingerprint"));
    }
    let provider = Arc::new(ring::default_provider());
    let verifier = Arc::new(PinnedVerifier {
        expected,
        provider: provider.clone(),
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| Error::security(format!("TLS configuration failed: {e}")))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    Ok(config)
}

#[derive(Debug)]
struct PinnedVerifier {
    expected: String,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let observed = sha256_hex(end_entity.as_ref());
        if observed == self.expected {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(
                "server certificate fingerprint does not match the discovered device".to_string(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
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
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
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

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_is_persisted_and_stable() {
        let dir = tempfile::tempdir().unwrap();
        let first = load_or_create_identity(dir.path()).unwrap();
        let second = load_or_create_identity(dir.path()).unwrap();
        assert_eq!(first.fingerprint, second.fingerprint);
        assert_eq!(first.fingerprint.len(), 64);
        assert!(dir.path().join(CERT_FILE).exists());
        assert!(dir.path().join(KEY_FILE).exists());
    }

    #[test]
    fn server_and_client_configs_build() {
        let dir = tempfile::tempdir().unwrap();
        let identity = load_or_create_identity(dir.path()).unwrap();
        let server = server_config(&identity).unwrap();
        assert!(!server.alpn_protocols.iter().any(|p| p.is_empty()));
        let client = pinned_client_config(&identity.fingerprint).unwrap();
        assert!(client.alpn_protocols.is_empty());
    }

    #[test]
    fn invalid_fingerprint_is_rejected() {
        assert!(pinned_client_config("not-a-fingerprint").is_err());
        assert!(pinned_client_config("").is_err());
    }
}
