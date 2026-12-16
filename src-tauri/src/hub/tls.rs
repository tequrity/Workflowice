//! The node's own root. On enable or reissue: a new EC P-256 root, limited by Name Constraints
//! to the node name only (`pc-<8 hex>.wf-direct`), signs the node certificate for 10 years — and the root key is
//! destroyed right away. The root goes into the QR (the client trusts only it), and nothing else can be signed with it
//! anymore.

use crate::tr;
use std::sync::Arc;

use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose,
    GeneralSubtree, IsCa, KeyPair, KeyUsagePurpose, NameConstraints, PKCS_ECDSA_P256_SHA256,
    SanType,
};
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

/// Node name zone: does not exist in DNS, so a node name never collides with a real website.
pub const ZONE: &str = "wf-direct";
const YEARS: i64 = 10;

/// What is stored in `hub.db`: name, root (DER — for the QR), node certificate and key (PKCS#8). No root key.
pub struct Identity {
    pub name: String,
    pub root_der: Vec<u8>,
    pub cert_der: Vec<u8>,
    pub key_der: Zeroizing<Vec<u8>>,
}

fn err(e: rcgen::Error) -> AppError {
    AppError::Crypto(tr!(NodeCert, e = e))
}

pub fn random_name() -> String {
    let b: [u8; 4] = crate::crypto::random_bytes();
    format!("pc-{}.{ZONE}", data_encoding::HEXLOWER.encode(&b))
}

fn validity(p: &mut CertificateParams) {
    let now = time::OffsetDateTime::now_utc();
    // A day back, because the phone clock may lag a little.
    p.not_before = now - time::Duration::days(1);
    p.not_after = now + time::Duration::days(365 * YEARS + 3);
}

/// New root and node certificate for `name`. The root key lives only inside this function.
pub fn issue(name: &str) -> AppResult<Identity> {
    let root_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let mut root = CertificateParams::default();
    root.distinguished_name = DistinguishedName::new();
    root.distinguished_name
        .push(DnType::CommonName, format!("Workflowice {name}"));
    root.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    root.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    root.name_constraints = Some(NameConstraints {
        permitted_subtrees: vec![GeneralSubtree::DnsName(name.to_string())],
        excluded_subtrees: vec![],
    });
    validity(&mut root);
    let root_cert = root.self_signed(&root_key).map_err(err)?;
    let issuer = rcgen::Issuer::new(root, root_key);

    let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let mut leaf = CertificateParams::default();
    leaf.distinguished_name = DistinguishedName::new();
    leaf.distinguished_name.push(DnType::CommonName, name);
    leaf.subject_alt_names = vec![SanType::DnsName(
        name.try_into().map_err(|e: rcgen::Error| err(e))?,
    )];
    leaf.is_ca = IsCa::ExplicitNoCa;
    leaf.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    leaf.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    validity(&mut leaf);
    let cert = leaf.signed_by(&key, &issuer).map_err(err)?;
    // The root key is destroyed here: `issuer` (together with it) goes out of scope.
    drop(issuer);
    Ok(Identity {
        name: name.to_string(),
        root_der: root_cert.der().to_vec(),
        cert_der: cert.der().to_vec(),
        key_der: Zeroizing::new(key.serialize_der()),
    })
}

/// Root fingerprint — so the user can compare the QR on the PC and on the phone (first 16 characters of SHA-256).
pub fn fingerprint(root_der: &[u8]) -> String {
    use sha2::Digest;
    let hex = data_encoding::HEXUPPER.encode(&sha2::Sha256::digest(root_der));
    hex.as_bytes()[..16]
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Node server TLS: rustls with ring (like the client), HTTP/2 and HTTP/1.1.
pub fn server_config(id: &Identity) -> AppResult<Arc<rustls::ServerConfig>> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| AppError::Other(format!("TLS: {e}").into()))?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(id.cert_der.clone())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(id.key_der.to_vec())),
        )
        .map_err(|e| AppError::Other(tr!(NodeTls, e = e)))?;
    cfg.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(Arc::new(cfg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};

    /// The same check as the client's (`sync::net::tls_config`): webpki with a single root.
    fn verify(root: &[u8], leaf: &[u8], name: &str) -> Result<(), rustls::Error> {
        use rustls::client::danger::ServerCertVerifier;
        let mut roots = rustls::RootCertStore::empty();
        roots.add(CertificateDer::from(root.to_vec())).unwrap();
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        rustls::client::WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider)
            .build()
            .unwrap()
            .verify_server_cert(
                &CertificateDer::from(leaf.to_vec()),
                &[],
                &ServerName::try_from(name.to_string()).unwrap(),
                &[],
                UnixTime::now(),
            )
            .map(|_| ())
    }

    #[test]
    fn the_client_accepts_the_node_chain_with_name_constraints() {
        let name = random_name();
        assert!(name.starts_with("pc-") && name.ends_with(".wf-direct") && name.len() == 21);
        let id = issue(&name).unwrap();
        verify(&id.root_der, &id.cert_der, &name).unwrap();
        assert!(
            verify(&id.root_der, &id.cert_der, "pc-00000000.wf-direct").is_err(),
            "certificate is valid only for its own name"
        );
        assert!(
            id.root_der.len() < 700,
            "root fits into the QR: {}",
            id.root_der.len()
        );
        server_config(&id).unwrap();
    }

    #[test]
    fn a_root_signs_nothing_outside_its_node_name() {
        // Even if the root key were stolen (it isn't even stored), it couldn't sign a certificate for another site.
        let name = random_name();
        let root_key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let mut root = CertificateParams::default();
        root.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        root.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        root.name_constraints = Some(NameConstraints {
            permitted_subtrees: vec![GeneralSubtree::DnsName(name.clone())],
            excluded_subtrees: vec![],
        });
        let root_cert = root.self_signed(&root_key).unwrap();
        let issuer = rcgen::Issuer::new(root, root_key);
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).unwrap();
        let evil = CertificateParams::new(vec!["bank.example".to_string()])
            .unwrap()
            .signed_by(&key, &issuer)
            .unwrap();
        assert!(verify(root_cert.der(), evil.der(), "bank.example").is_err());
    }

    #[test]
    fn every_issue_gives_a_new_root() {
        let a = issue("pc-aaaaaaaa.wf-direct").unwrap();
        let b = issue("pc-aaaaaaaa.wf-direct").unwrap();
        assert_ne!(a.root_der, b.root_der);
        assert!(verify(&a.root_der, &b.cert_der, "pc-aaaaaaaa.wf-direct").is_err());
        assert_eq!(fingerprint(&a.root_der).len(), 19);
    }
}
