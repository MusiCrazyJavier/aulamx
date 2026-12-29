// SPDX-License-Identifier: GPL-3.0-or-later
//! Protocolo de custodia y llave maestra de 24 h.
//!
//! La app custodia (en otro dispositivo) guarda una clave X25519 que nunca sale
//! de él. La app principal solo conoce la clave pública y un `recovery_blob`
//! sellado para esa clave. Para obtener la llave maestra:
//!
//! 1. La app principal genera un reto de un solo uso con una clave efímera.
//! 2. La custodia deriva una clave de respuesta con ECDH + HKDF usando el reto y
//!    el día UTC actual, y devuelve la DEK cifrada con esa clave.
//! 3. La app principal verifica el reto, descifra la DEK y emite una concesión
//!    de 24 h ligada a la sesión. El código de respuesta no sirve en otro equipo
//!    ni para otro reto.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{TimeZone, Utc};
use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, Mac};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroizing;

use crate::crypto::{
    b64d, b64e, decrypt_xchacha, derive_key, encrypt_xchacha, hkdf32, random_array, sha256, Dek, CustodianBinding,
    KEY_LEN, NONCE_LEN,
};
use crate::error::{AppError, AppResult};

pub const ENROLL_PREFIX: &str = "AMXE1";
pub const IMPORT_PREFIX: &str = "AMXI1";
pub const CHALLENGE_PREFIX: &str = "AMXQ2";
pub const RESPONSE_PREFIX: &str = "AMXR2";
pub const CHALLENGE_TTL_SECS: i64 = 10 * 60;
pub const CHALLENGE_FUTURE_SKEW_SECS: i64 = 5 * 60;
pub const CHALLENGE_CUSTODIAN_WINDOW_SECS: i64 = 15 * 60;
pub const RECOVERY_PIN_MIN_LEN: usize = 10;
pub const RECOVERY_PIN_MAX_LEN: usize = 256;
pub const GRANT_TTL_SECS: i64 = 24 * 60 * 60;

type HmacSha256 = Hmac<Sha256>;

/// Forma en que se autentica un reto ante la app custodia.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeMode {
    /// `D`: HMAC derivado de la DEK (flujo normal, la base está desbloqueada).
    Dek,
    /// `P`: HMAC derivado de una clave de autorización de recuperación
    /// proporcionada por el operador (restauración sin DEK previa).
    RecoveryPin,
}

impl ChallengeMode {
    fn code(self) -> char {
        match self {
            ChallengeMode::Dek => 'D',
            ChallengeMode::RecoveryPin => 'P',
        }
    }

    fn from_code(c: char) -> Option<Self> {
        match c {
            'D' => Some(ChallengeMode::Dek),
            'P' => Some(ChallengeMode::RecoveryPin),
            _ => None,
        }
    }
}

pub fn challenge_auth_key_from_dek(dek: &Dek, vault_id: &str) -> [u8; 32] {
    hkdf32(dek.as_bytes(), vault_id.as_bytes(), b"aulamx-challenge-auth-v2")
}

/// Deriva la clave que autentica un reto de recuperación a partir de la clave
/// de autorización que teclea el operador en AulaMX y en la app custodia. No se
/// almacena en el respaldo ni en la base.
pub fn challenge_auth_key_from_recovery_pin(pin: &str, vault_id: &str) -> AppResult<[u8; 32]> {
    let pin = pin.trim();
    let len = pin.chars().count();
    if !(RECOVERY_PIN_MIN_LEN..=RECOVERY_PIN_MAX_LEN).contains(&len) {
        return Err(AppError::BadRequest(format!(
            "La clave de autorización de recuperación debe tener entre {RECOVERY_PIN_MIN_LEN} y {RECOVERY_PIN_MAX_LEN} caracteres."
        )));
    }
    let mut salt_input = b"aulamx-recovery-challenge-v2|".to_vec();
    salt_input.extend_from_slice(vault_id.as_bytes());
    let digest = sha256(&salt_input);
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&digest[..16]);
    let key = derive_key(pin, &salt)?;
    Ok(*key)
}

fn challenge_mac_input(mode: ChallengeMode, vault_id: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + vault_id.len() + payload.len());
    out.extend_from_slice(b"AMXQ2|");
    out.push(mode.code() as u8);
    out.push(b'|');
    out.extend_from_slice(vault_id.as_bytes());
    out.push(b'|');
    out.extend_from_slice(payload);
    out
}

fn challenge_mac(key: &[u8; 32], mode: ChallengeMode, vault_id: &str, payload: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC-SHA256 acepta 32 bytes");
    mac.update(&challenge_mac_input(mode, vault_id, payload));
    mac.finalize().into_bytes().into()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ---------------------------------------------------------------------------
// Identidad de la custodia
// ---------------------------------------------------------------------------

pub fn new_custodian_secret() -> StaticSecret {
    StaticSecret::random_from_rng(OsRng)
}

pub fn public_key_of(secret: &StaticSecret) -> [u8; 32] {
    PublicKey::from(secret).to_bytes()
}

pub fn key_id_for(public_key: &[u8; 32]) -> String {
    hex::encode(&sha256(public_key)[..8])
}

fn parse_fixed<const N: usize>(bytes: &[u8], what: &str) -> AppResult<[u8; N]> {
    bytes
        .try_into()
        .map_err(|_| AppError::BadRequest(format!("{what}: longitud inválida")))
}

#[derive(Debug, Clone)]
pub struct Enrollment {
    pub key_id: String,
    pub public_key: [u8; 32],
}

/// Código que imprime la custodia al inicializarse: `AMXE1.<key_id>.<pub_base32>`.
pub fn enrollment_code(public_key: &[u8; 32]) -> String {
    format!(
        "{ENROLL_PREFIX}.{}.{}",
        key_id_for(public_key),
        BASE32_NOPAD.encode(public_key)
    )
}

pub fn parse_enrollment_code(code: &str) -> AppResult<Enrollment> {
    let code = code.trim();
    let mut parts = code.split('.');
    let prefix = parts.next().unwrap_or("");
    let key_id = parts.next().unwrap_or("");
    let pub_b32 = parts.next().unwrap_or("");
    if prefix != ENROLL_PREFIX || parts.next().is_some() {
        return Err(AppError::BadRequest(
            "Código de inscripción de custodia inválido (debe iniciar con AMXE1).".into(),
        ));
    }
    let pub_bytes = BASE32_NOPAD
        .decode(pub_b32.trim().to_ascii_uppercase().as_bytes())
        .map_err(|_| AppError::BadRequest("Clave pública de custodia inválida.".into()))?;
    let public_key = parse_fixed::<32>(&pub_bytes, "clave pública de custodia")?;
    if key_id_for(&public_key) != key_id.to_ascii_lowercase() {
        return Err(AppError::BadRequest(
            "La huella del código de custodia no coincide con su clave pública.".into(),
        ));
    }
    Ok(Enrollment {
        key_id: key_id.to_ascii_lowercase(),
        public_key,
    })
}

// ---------------------------------------------------------------------------
// Sellado de la DEK para la custodia
// ---------------------------------------------------------------------------

fn seal_aad(vault_id: &str) -> Vec<u8> {
    let mut aad = b"aulamx-custodian-seal-v1|".to_vec();
    aad.extend_from_slice(vault_id.as_bytes());
    aad
}

/// Sella la DEK para la clave pública de custodia. Devuelve base64 estándar de
/// `ephemeral_pub (32) || nonce (24) || ciphertext (48)`.
pub fn seal_dek_for_custodian(custodian_pub: &[u8; 32], vault_id: &str, dek: &Dek) -> AppResult<String> {
    let ephemeral = StaticSecret::random_from_rng(OsRng);
    let eph_pub = PublicKey::from(&ephemeral).to_bytes();
    let shared = ephemeral.diffie_hellman(&PublicKey::from(*custodian_pub));
    let key = hkdf32(shared.as_bytes(), vault_id.as_bytes(), b"aulamx-custodian-seal-v1");
    let nonce = random_array::<NONCE_LEN>();
    let ct = encrypt_xchacha(&key, &nonce, dek.as_bytes(), &seal_aad(vault_id))?;
    let mut blob = Vec::with_capacity(32 + NONCE_LEN + ct.len());
    blob.extend_from_slice(&eph_pub);
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&ct);
    Ok(b64e(&blob))
}

pub fn open_sealed_dek(custodian_secret: &StaticSecret, vault_id: &str, sealed_b64: &str) -> AppResult<Dek> {
    let blob = b64d(sealed_b64)?;
    if blob.len() != 32 + NONCE_LEN + KEY_LEN + 16 {
        return Err(AppError::BadRequest("Bloque de custodia inválido.".into()));
    }
    let eph_pub = parse_fixed::<32>(&blob[..32], "clave efímera")?;
    let nonce = parse_fixed::<NONCE_LEN>(&blob[32..56], "nonce")?;
    let ct = &blob[56..];
    let shared = custodian_secret.diffie_hellman(&PublicKey::from(eph_pub));
    let key = Zeroizing::new(hkdf32(shared.as_bytes(), vault_id.as_bytes(), b"aulamx-custodian-seal-v1"));
    let plain = Zeroizing::new(decrypt_xchacha(&key, &nonce, ct, &seal_aad(vault_id))
        .map_err(|_| AppError::MasterInvalid)?);
    Dek::from_slice(&plain)
}

/// Crea el `CustodianBinding` que la app principal guarda en su vault.
pub fn bind_custodian(enrollment: &Enrollment, vault_id: &str, dek: &Dek) -> AppResult<CustodianBinding> {
    let sealed = seal_dek_for_custodian(&enrollment.public_key, vault_id, dek)?;
    Ok(CustodianBinding {
        key_id: enrollment.key_id.clone(),
        public_key_b64: b64e(&enrollment.public_key),
        recovery_blob_b64: sealed,
        enrolled_at: Utc::now().to_rfc3339(),
    })
}

// ---------------------------------------------------------------------------
// Código de importación (app principal -> custodia)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPayload {
    pub v: u32,
    pub vault_id: String,
    pub label: String,
    pub key_id: String,
    pub custodian_pub_b64: String,
    pub sealed_dek_b64: String,
}

pub fn build_import_code(vault_id: &str, label: &str, binding: &CustodianBinding) -> AppResult<String> {
    let payload = ImportPayload {
        v: 1,
        vault_id: vault_id.to_string(),
        label: label.to_string(),
        key_id: binding.key_id.clone(),
        custodian_pub_b64: binding.public_key_b64.clone(),
        sealed_dek_b64: binding.recovery_blob_b64.clone(),
    };
    let json = serde_json::to_vec(&payload)?;
    Ok(format!("{IMPORT_PREFIX}.{}", URL_SAFE_NO_PAD.encode(json)))
}

pub fn parse_import_code(code: &str) -> AppResult<ImportPayload> {
    let code = code.trim();
    let body = code
        .strip_prefix(&format!("{IMPORT_PREFIX}."))
        .ok_or_else(|| AppError::BadRequest("Código de importación inválido (debe iniciar con AMXI1).".into()))?;
    let json = URL_SAFE_NO_PAD
        .decode(body.trim().as_bytes())
        .map_err(|_| AppError::BadRequest("Código de importación corrupto.".into()))?;
    let payload: ImportPayload =
        serde_json::from_slice(&json).map_err(|_| AppError::BadRequest("Código de importación ilegible.".into()))?;
    if payload.v != 1 {
        return Err(AppError::BadRequest("Versión de custodia no soportada.".into()));
    }
    let pub_bytes = b64d(&payload.custodian_pub_b64)?;
    let pub_key = parse_fixed::<32>(&pub_bytes, "clave pública de custodia")?;
    if key_id_for(&pub_key) != payload.key_id {
        return Err(AppError::BadRequest("La huella de la custodia no coincide.".into()));
    }
    Ok(payload)
}

/// Verifica que el código de importación corresponde a esta custodia y extrae la DEK.
pub fn accept_import_code(custodian_secret: &StaticSecret, code: &str) -> AppResult<(String, String, Dek)> {
    let payload = parse_import_code(code)?;
    let mine = public_key_of(custodian_secret);
    let expected = b64e(&mine);
    if payload.custodian_pub_b64 != expected {
        return Err(AppError::BadRequest(
            "Este código fue emitido para otra custodia (la clave pública no coincide).".into(),
        ));
    }
    let dek = open_sealed_dek(custodian_secret, &payload.vault_id, &payload.sealed_dek_b64)?;
    Ok((payload.vault_id, payload.label, dek))
}

// ---------------------------------------------------------------------------
// Retos y respuestas de llave maestra
// ---------------------------------------------------------------------------

pub struct MasterChallenge {
    pub vault_id: String,
    pub mode: ChallengeMode,
    pub nonce: [u8; 16],
    pub ephemeral_secret: StaticSecret,
    pub ephemeral_public: [u8; 32],
    pub custodian_public: [u8; 32],
    pub issued_at: i64,
    pub expires_at: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedChallenge {
    pub vault_id: String,
    pub mode: ChallengeMode,
    pub nonce: [u8; 16],
    pub ephemeral_public: [u8; 32],
    pub issued_at: i64,
    pub mac: [u8; 32],
}

fn challenge_payload(nonce: &[u8; 16], eph_pub: &[u8; 32], issued_at: i64) -> Vec<u8> {
    let mut payload = Vec::with_capacity(56);
    payload.extend_from_slice(nonce);
    payload.extend_from_slice(eph_pub);
    payload.extend_from_slice(&issued_at.to_be_bytes());
    payload
}

pub fn create_master_challenge(
    vault_id: &str,
    custodian_public: &[u8; 32],
    now_secs: i64,
    mode: ChallengeMode,
    auth_key: &[u8; 32],
) -> (MasterChallenge, String) {
    let nonce = random_array::<16>();
    let ephemeral_secret = StaticSecret::random_from_rng(OsRng);
    let ephemeral_public = PublicKey::from(&ephemeral_secret).to_bytes();
    let payload = challenge_payload(&nonce, &ephemeral_public, now_secs);
    let mac = challenge_mac(auth_key, mode, vault_id, &payload);
    let mut body = Vec::with_capacity(payload.len() + mac.len());
    body.extend_from_slice(&payload);
    body.extend_from_slice(&mac);
    let code = format!(
        "{CHALLENGE_PREFIX}.{}.{}.{}",
        mode.code(),
        vault_id,
        BASE32_NOPAD.encode(&body)
    );
    let challenge = MasterChallenge {
        vault_id: vault_id.to_string(),
        mode,
        nonce,
        ephemeral_secret,
        ephemeral_public,
        custodian_public: *custodian_public,
        issued_at: now_secs,
        expires_at: now_secs + CHALLENGE_TTL_SECS,
    };
    (challenge, code)
}

pub fn parse_challenge_code(code: &str) -> AppResult<ParsedChallenge> {
    let code = code.trim();
    let rest = code
        .strip_prefix(&format!("{CHALLENGE_PREFIX}."))
        .ok_or_else(|| AppError::BadRequest("Reto inválido (debe iniciar con AMXQ2).".into()))?;
    let (mode_char, rest) = rest.split_once('.').ok_or_else(|| AppError::BadRequest("Reto incompleto.".into()))?;
    let mut mode_chars = mode_char.chars();
    let mode = mode_chars
        .next()
        .and_then(ChallengeMode::from_code)
        .filter(|_| mode_chars.next().is_none())
        .ok_or_else(|| AppError::BadRequest("Modo de reto no reconocido.".into()))?;
    let (vault_id, body) = rest
        .split_once('.')
        .ok_or_else(|| AppError::BadRequest("Reto incompleto.".into()))?;
    if vault_id.is_empty() {
        return Err(AppError::BadRequest("Reto sin identificador de bóveda.".into()));
    }
    let bytes = BASE32_NOPAD
        .decode(body.trim().to_ascii_uppercase().as_bytes())
        .map_err(|_| AppError::BadRequest("Reto corrupto.".into()))?;
    if bytes.len() != 56 + 32 {
        return Err(AppError::BadRequest("Reto con longitud inválida.".into()));
    }
    let nonce = parse_fixed::<16>(&bytes[..16], "nonce")?;
    let ephemeral_public = parse_fixed::<32>(&bytes[16..48], "clave efímera")?;
    let issued_at = i64::from_be_bytes(bytes[48..56].try_into().expect("8 bytes"));
    let mac = parse_fixed::<32>(&bytes[56..88], "firma del reto")?;
    Ok(ParsedChallenge {
        vault_id: vault_id.to_string(),
        mode,
        nonce,
        ephemeral_public,
        issued_at,
        mac,
    })
}

/// Comprueba que el reto fue emitido por quien conoce la clave de
/// autenticación y que su fecha está dentro de la ventana de tolerancia.
pub fn verify_challenge_auth(parsed: &ParsedChallenge, auth_key: &[u8; 32], now_secs: i64) -> AppResult<()> {
    if parsed.issued_at > now_secs + CHALLENGE_FUTURE_SKEW_SECS
        || now_secs - parsed.issued_at > CHALLENGE_CUSTODIAN_WINDOW_SECS
    {
        return Err(AppError::BadRequest(
            "El reto está fuera de la ventana de validez; genera uno nuevo en AulaMX.".into(),
        ));
    }
    let payload = challenge_payload(&parsed.nonce, &parsed.ephemeral_public, parsed.issued_at);
    let expected = challenge_mac(auth_key, parsed.mode, &parsed.vault_id, &payload);
    if !constant_time_eq(&expected, &parsed.mac) {
        return Err(AppError::BadRequest(
            "El reto no está autenticado para esta instalación o la clave de autorización no coincide.".into(),
        ));
    }
    Ok(())
}

pub fn current_bucket(now_secs: i64) -> i64 {
    now_secs.div_euclid(86_400)
}

fn response_key(shared: &[u8; 32], vault_id: &str, nonce: &[u8; 16]) -> [u8; 32] {
    let mut ikm = Vec::with_capacity(48);
    ikm.extend_from_slice(shared);
    ikm.extend_from_slice(nonce);
    hkdf32(&ikm, vault_id.as_bytes(), b"aulamx-master-response-v1")
}

fn response_nonce(key: &[u8; 32], challenge_nonce: &[u8; 16]) -> [u8; NONCE_LEN] {
    let derived = hkdf32(key, challenge_nonce, b"aulamx-response-nonce-v1");
    let mut nonce = [0u8; NONCE_LEN];
    nonce.copy_from_slice(&derived[..NONCE_LEN]);
    nonce
}

fn response_aad(vault_id: &str, mode: ChallengeMode, bucket: i64, nonce: &[u8; 16], eph_pub: &[u8; 32]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(64);
    aad.extend_from_slice(b"AMXR2|");
    aad.push(mode.code() as u8);
    aad.push(b'|');
    aad.extend_from_slice(vault_id.as_bytes());
    aad.push(b'|');
    aad.extend_from_slice(&bucket.to_be_bytes());
    aad.push(b'|');
    aad.extend_from_slice(nonce);
    aad.extend_from_slice(eph_pub);
    aad
}

/// Custodia: verifica la autenticación y vigencia del reto y responde con la
/// DEK cifrada para el día UTC en curso. En modo `RecoveryPin` exige la clave
/// de autorización de recuperación que también se capturó en AulaMX.
pub fn respond_to_challenge(
    custodian_secret: &StaticSecret,
    vault_id: &str,
    dek: &Dek,
    challenge_code: &str,
    now_secs: i64,
    recovery_pin: Option<&str>,
) -> AppResult<String> {
    let challenge = parse_challenge_code(challenge_code)?;
    if challenge.vault_id != vault_id {
        return Err(AppError::BadRequest(
            "El reto pertenece a otra instalación de AulaMX; esta custodia no tiene su llave.".into(),
        ));
    }
    let auth_key: Zeroizing<[u8; 32]> = match challenge.mode {
        ChallengeMode::Dek => Zeroizing::new(challenge_auth_key_from_dek(dek, &challenge.vault_id)),
        ChallengeMode::RecoveryPin => {
            let pin = recovery_pin.ok_or_else(|| {
                AppError::BadRequest(
                    "Este reto es de recuperación: indica la clave de autorización de recuperación.".into(),
                )
            })?;
            Zeroizing::new(challenge_auth_key_from_recovery_pin(pin, &challenge.vault_id)?)
        }
    };
    verify_challenge_auth(&challenge, &auth_key, now_secs)?;
    let bucket = current_bucket(now_secs);
    let shared = custodian_secret.diffie_hellman(&PublicKey::from(challenge.ephemeral_public));
    let key = Zeroizing::new(response_key(shared.as_bytes(), vault_id, &challenge.nonce));
    let nonce24 = response_nonce(&key, &challenge.nonce);
    let aad = response_aad(vault_id, challenge.mode, bucket, &challenge.nonce, &challenge.ephemeral_public);
    let ct = encrypt_xchacha(&key, &nonce24, dek.as_bytes(), &aad)?;
    Ok(format!("{RESPONSE_PREFIX}.{bucket}.{}", URL_SAFE_NO_PAD.encode(ct)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MasterGrantInfo {
    pub bucket: i64,
    pub expires_at: i64,
}

/// App principal: valida la respuesta de custodia y recupera la DEK.
/// Acepta el día UTC actual y el anterior por desfase de reloj (máx. 24 h).
pub fn verify_master_response(
    challenge: &MasterChallenge,
    response_code: &str,
    now_secs: i64,
) -> AppResult<(Dek, MasterGrantInfo)> {
    if now_secs > challenge.expires_at {
        return Err(AppError::MasterInvalid);
    }
    let code = response_code.trim();
    let rest = code
        .strip_prefix(&format!("{RESPONSE_PREFIX}."))
        .ok_or(AppError::MasterInvalid)?;
    let (bucket_str, body) = rest.split_once('.').ok_or(AppError::MasterInvalid)?;
    let bucket: i64 = bucket_str.parse().map_err(|_| AppError::MasterInvalid)?;
    let today = current_bucket(now_secs);
    if !(today - 1..=today).contains(&bucket) {
        return Err(AppError::MasterInvalid);
    }
    let ct = URL_SAFE_NO_PAD.decode(body.trim().as_bytes()).map_err(|_| AppError::MasterInvalid)?;
    if ct.len() != KEY_LEN + 16 {
        return Err(AppError::MasterInvalid);
    }
    let shared = challenge.ephemeral_secret.diffie_hellman(&PublicKey::from(challenge.custodian_public));
    let key = Zeroizing::new(response_key(shared.as_bytes(), &challenge.vault_id, &challenge.nonce));
    let nonce24 = response_nonce(&key, &challenge.nonce);
    let aad = response_aad(&challenge.vault_id, challenge.mode, bucket, &challenge.nonce, &challenge.ephemeral_public);
    let plain = Zeroizing::new(decrypt_xchacha(&key, &nonce24, &ct, &aad).map_err(|_| AppError::MasterInvalid)?);
    let dek = Dek::from_slice(&plain).map_err(|_| AppError::MasterInvalid)?;
    let expires_at = now_secs + GRANT_TTL_SECS;
    Ok((dek, MasterGrantInfo { bucket, expires_at }))
}

pub fn utc_rfc3339(secs: i64) -> String {
    Utc.timestamp_opt(secs, 0)
        .single()
        .map(|d| d.to_rfc3339())
        .unwrap_or_else(|| secs.to_string())
}

/// Genera un código de importación para una custodia recién creada, útil en pruebas.
pub fn seal_import_for_enrollment(vault_id: &str, label: &str, enrollment: &Enrollment, dek: &Dek) -> AppResult<String> {
    let binding = bind_custodian(enrollment, vault_id, dek)?;
    build_import_code(vault_id, label, &binding)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_master_flow() {
        let secret = new_custodian_secret();
        let public = public_key_of(&secret);
        let enrollment = parse_enrollment_code(&enrollment_code(&public)).unwrap();
        assert_eq!(enrollment.public_key, public);

        let vault_id = "a1b2c3d4e5f60718";
        let dek = Dek::generate();
        let binding = bind_custodian(&enrollment, vault_id, &dek).unwrap();
        let import = build_import_code(vault_id, "Escuela Primaria Benito Juárez", &binding).unwrap();
        let (v, label, recovered) = accept_import_code(&secret, &import).unwrap();
        assert_eq!(v, vault_id);
        assert!(label.contains("Benito"));
        assert_eq!(recovered.as_bytes(), dek.as_bytes());

        let now = 1_800_000_000;
        let auth_key = challenge_auth_key_from_dek(&dek, vault_id);
        let (challenge, challenge_code) =
            create_master_challenge(vault_id, &public, now, ChallengeMode::Dek, &auth_key);
        let response = respond_to_challenge(&secret, vault_id, &dek, &challenge_code, now + 30, None).unwrap();
        let (recovered2, grant) = verify_master_response(&challenge, &response, now + 40).unwrap();
        assert_eq!(recovered2.as_bytes(), dek.as_bytes());
        assert_eq!(grant.bucket, current_bucket(now));
        assert_eq!(grant.expires_at, now + 40 + GRANT_TTL_SECS);

        // Un reto no se puede usar con otra bóveda.
        assert!(respond_to_challenge(&secret, "otra", &dek, &challenge_code, now, None).is_err());
        // Un reto firmado con otra clave (no autenticado) se rechaza.
        let wrong_key = [9u8; 32];
        let (_, fake_code) = create_master_challenge(vault_id, &public, now, ChallengeMode::Dek, &wrong_key);
        assert!(respond_to_challenge(&secret, vault_id, &dek, &fake_code, now, None).is_err());
        // Respuesta alterada.
        let mut bad = response.clone().into_bytes();
        let last = bad.len() - 1;
        bad[last] = if bad[last] == b'A' { b'B' } else { b'A' };
        let bad = String::from_utf8(bad).unwrap();
        assert!(verify_master_response(&challenge, &bad, now + 40).is_err());
    }

    #[test]
    fn reto_de_recuperacion_con_clave_de_operador() {
        let secret = new_custodian_secret();
        let public = public_key_of(&secret);
        let vault_id = "a1b2c3d4e5f60718";
        let dek = Dek::generate();
        let now = 1_800_000_000;
        let pin = "ClaveRecuperacion2026";
        let key = challenge_auth_key_from_recovery_pin(pin, vault_id).unwrap();
        let (challenge, code) =
            create_master_challenge(vault_id, &public, now, ChallengeMode::RecoveryPin, &key);
        // Sin clave o con una clave distinta el reto no se autentica.
        assert!(respond_to_challenge(&secret, vault_id, &dek, &code, now + 10, None).is_err());
        assert!(respond_to_challenge(&secret, vault_id, &dek, &code, now + 10, Some("OtraClaveRecuperacion2026")).is_err());
        // Con la misma clave de autorización responde y el servidor recupera la DEK.
        let response = respond_to_challenge(&secret, vault_id, &dek, &code, now + 10, Some(pin)).unwrap();
        assert!(response.starts_with("AMXR2."));
        let (recovered, _grant) = verify_master_response(&challenge, &response, now + 20).unwrap();
        assert_eq!(recovered.as_bytes(), dek.as_bytes());
        // Una clave demasiado corta no se acepta.
        assert!(challenge_auth_key_from_recovery_pin("corta", vault_id).is_err());
        // El formato antiguo AMXQ1 ya no se acepta.
        assert!(parse_challenge_code("AMXQ1.a1b2c3d4e5f60718.AAAA").is_err());
        // Un reto fuera de la ventana de tolerancia de la custodia se rechaza.
        let (_, stale_code) = create_master_challenge(vault_id, &public, now, ChallengeMode::RecoveryPin, &key);
        assert!(respond_to_challenge(
            &secret,
            vault_id,
            &dek,
            &stale_code,
            now + CHALLENGE_CUSTODIAN_WINDOW_SECS + 1,
            Some(pin)
        )
        .is_err());
    }

    #[test]
    fn old_response_is_rejected() {
        let secret = new_custodian_secret();
        let public = public_key_of(&secret);
        let vault_id = "0011223344556677";
        let dek = Dek::generate();
        let now = 1_800_000_000;
        let auth_key = challenge_auth_key_from_dek(&dek, vault_id);
        let (challenge, challenge_code) =
            create_master_challenge(vault_id, &public, now, ChallengeMode::Dek, &auth_key);
        let response = respond_to_challenge(&secret, vault_id, &dek, &challenge_code, now, None).unwrap();
        // Tres días después la respuesta ya no pertenece a la ventana vigente.
        assert!(verify_master_response(&challenge, &response, now + 3 * 86_400).is_err());
        // El reto expira a los 10 minutos.
        assert!(verify_master_response(&challenge, &response, now + CHALLENGE_TTL_SECS + 1).is_err());
        // La custodia tampoco responde un reto viejo.
        assert!(respond_to_challenge(
            &secret,
            vault_id,
            &dek,
            &challenge_code,
            now + CHALLENGE_CUSTODIAN_WINDOW_SECS + 60,
            None
        )
        .is_err());
    }
}
