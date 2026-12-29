// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};

use aulamx_core::crypto::sha256_hex;
use aulamx_core::error::{AppError, AppResult};
use aulamx_core::fsutil::{ensure_private_dir, is_symlink, write_private_atomic};
use if_addrs::IfAddr;
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose,
};

#[derive(Debug, Clone)]
pub struct TlsInfo {
    pub cert_path: PathBuf,
    pub key_path: PathBuf,
    pub ca_path: PathBuf,
    pub ca_pem: String,
    pub fingerprint_sha256: String,
    pub local_ip: Option<Ipv4Addr>,
}

fn collect_sans() -> (Vec<String>, Option<Ipv4Addr>) {
    let mut sans: Vec<String> = vec!["localhost".into(), "127.0.0.1".into(), "::1".into()];
    let mut primary_v4: Option<Ipv4Addr> = None;
    if let Ok(host) = fs::read_to_string("/etc/hostname") {
        let h = host.trim().split_whitespace().next().unwrap_or("").to_lowercase();
        if !h.is_empty()
            && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
            && !sans.iter().any(|s| s == &h)
        {
            sans.push(h);
        }
    }
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            match iface.addr {
                IfAddr::V4(v4) => {
                    if v4.ip.is_loopback() || v4.ip.is_link_local() {
                        continue;
                    }
                    let s = v4.ip.to_string();
                    if !sans.contains(&s) {
                        sans.push(s);
                    }
                    if primary_v4.is_none() {
                        primary_v4 = Some(v4.ip);
                    }
                }
                IfAddr::V6(v6) => {
                    if v6.ip.is_loopback() {
                        continue;
                    }
                    let s = v6.ip.to_string();
                    if !sans.contains(&s) {
                        sans.push(s);
                    }
                }
            }
        }
    }
    (sans, primary_v4)
}

/// Nombres de host locales aceptados en el encabezado `Host`: bucle local,
/// nombre del equipo e IPs de sus interfaces. También alimentan los SAN del
/// certificado TLS LAN.
pub fn allowed_host_names() -> Vec<String> {
    let (sans, _) = collect_sans();
    let mut out: Vec<String> = sans
        .into_iter()
        .map(|s| s.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Genera (o renueva) el certificado TLS local firmado por una CA propia de AulaMX.
/// La CA se conserva entre arranques; el certificado del servidor se renueva para
/// incluir las direcciones IP actuales del equipo anfitrión.
pub fn ensure_tls(data_dir: &Path) -> AppResult<TlsInfo> {
    let dir = data_dir.join("tls");
    ensure_private_dir(&dir)?;
    let ca_cert_path = dir.join("ca.pem");
    let ca_key_path = dir.join("ca.key");
    let cert_path = dir.join("server.pem");
    let key_path = dir.join("server.key");
    if is_symlink(&ca_cert_path) || is_symlink(&ca_key_path) || is_symlink(&cert_path) || is_symlink(&key_path) {
        return Err(AppError::BadRequest("Los archivos TLS no pueden ser enlaces simbólicos.".into()));
    }

    let (ca_pem, ca_key_pem) = if ca_cert_path.exists() && ca_key_path.exists() {
        (fs::read_to_string(&ca_cert_path)?, fs::read_to_string(&ca_key_path)?)
    } else {
        let mut p = CertificateParams::new(Vec::<String>::new())
            .map_err(|e| AppError::Internal(format!("CA rcgen: {e}")))?;
        p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        p.distinguished_name.push(DnType::OrganizationName, "AulaMX");
        p.distinguished_name.push(DnType::CommonName, "AulaMX Local CA");
        p.key_usages = vec![
            KeyUsagePurpose::KeyCertSign,
            KeyUsagePurpose::CrlSign,
            KeyUsagePurpose::DigitalSignature,
        ];
        let key = KeyPair::generate().map_err(|e| AppError::Internal(format!("llave CA: {e}")))?;
        let cert = p.self_signed(&key).map_err(|e| AppError::Internal(format!("cert CA: {e}")))?;
        let pem = cert.pem();
        let key_pem = key.serialize_pem();
        write_private_atomic(&ca_cert_path, pem.as_bytes())?;
        write_private_atomic(&ca_key_path, key_pem.as_bytes())?;
        (pem, key_pem)
    };

    let ca_key = KeyPair::from_pem(&ca_key_pem).map_err(|e| AppError::Internal(format!("llave CA ilegible: {e}")))?;
    let ca_params =
        CertificateParams::from_ca_cert_pem(&ca_pem).map_err(|e| AppError::Internal(format!("CA ilegible: {e}")))?;
    let ca_cert = ca_params
        .self_signed(&ca_key)
        .map_err(|e| AppError::Internal(format!("reconstruir CA: {e}")))?;

    let (sans, primary_v4) = collect_sans();
    let mut lp = CertificateParams::new(sans).map_err(|e| AppError::Internal(format!("SAN rcgen: {e}")))?;
    lp.is_ca = IsCa::NoCa;
    lp.distinguished_name.push(DnType::OrganizationName, "AulaMX");
    lp.distinguished_name.push(DnType::CommonName, "AulaMX Servidor Local");
    lp.key_usages = vec![KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::KeyEncipherment];
    lp.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    let leaf_key = KeyPair::generate().map_err(|e| AppError::Internal(format!("llave servidor: {e}")))?;
    let leaf = lp
        .signed_by(&leaf_key, &ca_cert, &ca_key)
        .map_err(|e| AppError::Internal(format!("cert servidor: {e}")))?;
    write_private_atomic(&cert_path, leaf.pem().as_bytes())?;
    write_private_atomic(&key_path, leaf_key.serialize_pem().as_bytes())?;

    Ok(TlsInfo {
        cert_path,
        key_path,
        ca_path: ca_cert_path,
        ca_pem,
        fingerprint_sha256: sha256_hex(leaf.der()),
        local_ip: primary_v4,
    })
}

/// Comprueba si existe una IP privada IPv4 (útil para mostrar la URL LAN).
pub fn _is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(_) => false,
    }
}
