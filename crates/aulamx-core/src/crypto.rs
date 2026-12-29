// SPDX-License-Identifier: GPL-3.0-or-later
//! Primitivas criptográficas de AulaMX.
//!
//! - La base SQLCipher usa una clave aleatoria de 32 bytes (DEK).
//! - Cada contraseña de usuario envuelve la DEK con Argon2id + XChaCha20-Poly1305.
//! - Ninguna contraseña, DEK ni semilla de custodia se guarda en claro.

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Algorithm, Argon2, Params, Version,
};
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD},
    Engine,
};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
pub const SALT_LEN: usize = 16;
/// Argon2id interactivo: 19 MiB, 2 pasadas, 1 hilo (recomendación OWASP mínima).
pub const ARGON_M_COST: u32 = 19 * 1024;
pub const ARGON_T_COST: u32 = 2;
pub const ARGON_P_COST: u32 = 1;

/// Clave de base de datos (DEK). Se limpia de memoria al destruirse.
#[derive(Clone)]
pub struct Dek(Zeroizing<[u8; KEY_LEN]>);

impl Dek {
    pub fn generate() -> Self {
        let mut b = [0u8; KEY_LEN];
        OsRng.fill_bytes(&mut b);
        Self(Zeroizing::new(b))
    }

    pub fn from_slice(bytes: &[u8]) -> AppResult<Self> {
        if bytes.len() != KEY_LEN {
            return Err(AppError::Internal("longitud de DEK inválida".into()));
        }
        let mut b = Zeroizing::new([0u8; KEY_LEN]);
        b.copy_from_slice(bytes);
        Ok(Self(Zeroizing::new(*b)))
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    pub fn to_hex(&self) -> Zeroizing<String> {
        Zeroizing::new(hex::encode(self.0.as_ref()))
    }
}

impl std::fmt::Debug for Dek {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Dek([REDACTADO])")
    }
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    OsRng.fill_bytes(&mut b);
    b
}

pub fn random_array<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    OsRng.fill_bytes(&mut b);
    b
}

pub fn random_hex(n_bytes: usize) -> String {
    hex::encode(random_bytes(n_bytes))
}

pub fn b64e(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn b64d(s: &str) -> AppResult<Vec<u8>> {
    STANDARD
        .decode(s.trim())
        .map_err(|_| AppError::BadRequest("texto base64 inválido".into()))
}

pub fn b64url_e(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn b64url_d(s: &str) -> AppResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(s.trim())
        .map_err(|_| AppError::BadRequest("texto base64url inválido".into()))
}

pub fn b64_std_nopad_e(bytes: &[u8]) -> String {
    STANDARD_NO_PAD.encode(bytes)
}

pub fn b64_std_nopad_d(s: &str) -> AppResult<Vec<u8>> {
    STANDARD_NO_PAD
        .decode(s.trim())
        .map_err(|_| AppError::BadRequest("texto base64 inválido".into()))
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(sha256(data))
}

pub fn argon2id() -> Argon2<'static> {
    let params = Params::new(ARGON_M_COST, ARGON_T_COST, ARGON_P_COST, Some(KEY_LEN))
        .expect("parámetros Argon2id válidos");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Deriva una clave de 32 bytes a partir de una contraseña y sal aleatoria.
pub fn derive_key(password: &str, salt: &[u8]) -> AppResult<Zeroizing<[u8; KEY_LEN]>> {
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    argon2id()
        .hash_password_into(password.as_bytes(), salt, out.as_mut())
        .map_err(|e| AppError::Internal(format!("Argon2id: {e}")))?;
    Ok(out)
}

/// Hash PHC de contraseña para la tabla `users`.
pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(argon2id()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::Internal(format!("hash de contraseña: {e}")))?
        .to_string())
}

pub fn verify_password(password: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(parsed) => argon2id().verify_password(password.as_bytes(), &parsed).is_ok(),
        Err(_) => false,
    }
}

/// Ejecuta una verificación Argon2id señuelo para usuarios inexistentes y
/// evitar que el tiempo de respuesta delate qué cuentas existen.
pub fn verify_dummy_password(password: &str) {
    static DUMMY: OnceLock<String> = OnceLock::new();
    let hash = DUMMY.get_or_init(|| {
        // Contraseña señuelo aleatoria por proceso: nunca es una credencial real.
        let dummy = generate_password();
        hash_password(&dummy).unwrap_or_default()
    });
    let _ = verify_password(password, hash);
}

/// Política mínima: 10 a 256 caracteres, al menos una letra y un dígito.
pub fn validate_password_policy(password: &str) -> AppResult<()> {
    if password.chars().count() < 10 {
        return Err(AppError::BadRequest(
            "La contraseña debe tener al menos 10 caracteres.".into(),
        ));
    }
    if password.chars().count() > 256 {
        return Err(AppError::BadRequest(
            "La contraseña no puede exceder 256 caracteres.".into(),
        ));
    }
    if !password.chars().any(|c| c.is_alphabetic()) || !password.chars().any(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest(
            "La contraseña debe incluir al menos una letra y un número.".into(),
        ));
    }
    Ok(())
}

fn choose_char(alphabet: &[u8]) -> char {
    let n = alphabet.len() as u32;
    let zone = u32::MAX - (u32::MAX % n);
    loop {
        let v = OsRng.next_u32();
        if v < zone {
            return alphabet[(v % n) as usize] as char;
        }
    }
}

/// Genera una contraseña aleatoria legible (sin caracteres ambiguos).
pub fn generate_password() -> String {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    const DIGITS: &[u8] = b"23456789";
    let mut out = String::with_capacity(16);
    // 4 letras + 1 dígito + 4 letras + 1 dígito + 4 letras + 2 dígitos = 16
    for _ in 0..4 {
        out.push(choose_char(LETTERS));
    }
    out.push(choose_char(DIGITS));
    for _ in 0..4 {
        out.push(choose_char(LETTERS));
    }
    out.push(choose_char(DIGITS));
    for _ in 0..4 {
        out.push(choose_char(LETTERS));
    }
    for _ in 0..2 {
        out.push(choose_char(DIGITS));
    }
    out
}

pub fn encrypt_xchacha(key: &[u8; KEY_LEN], nonce: &[u8; NONCE_LEN], plaintext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| AppError::Internal("clave XChaCha20 inválida".into()))?;
    cipher
        .encrypt(XNonce::from_slice(nonce), Payload { msg: plaintext, aad })
        .map_err(|_| AppError::Internal("error al cifrar".into()))
}

pub fn decrypt_xchacha(key: &[u8; KEY_LEN], nonce: &[u8; NONCE_LEN], ciphertext: &[u8], aad: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| AppError::Internal("clave XChaCha20 inválida".into()))?;
    cipher
        .decrypt(XNonce::from_slice(nonce), Payload { msg: ciphertext, aad })
        .map_err(|_| AppError::MasterInvalid)
}

fn wrap_aad(vault_id: &str, user_id: i64, username: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(64);
    aad.extend_from_slice(b"aulamx-keywrap-v1|");
    aad.extend_from_slice(vault_id.as_bytes());
    aad.push(b'|');
    aad.extend_from_slice(user_id.to_string().as_bytes());
    aad.push(b'|');
    aad.extend_from_slice(username.as_bytes());
    aad
}

/// Envoltura de la DEK con la contraseña de un usuario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyWrap {
    pub user_id: i64,
    pub username: String,
    pub salt_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

pub fn wrap_dek_for_user(vault_id: &str, user_id: i64, username: &str, dek: &Dek, password: &str) -> AppResult<KeyWrap> {
    let salt = random_array::<SALT_LEN>();
    let nonce = random_array::<NONCE_LEN>();
    let kek = derive_key(password, &salt)?;
    let aad = wrap_aad(vault_id, user_id, username);
    let ct = encrypt_xchacha(&kek, &nonce, dek.as_bytes(), &aad)?;
    Ok(KeyWrap {
        user_id,
        username: username.to_string(),
        salt_b64: b64e(&salt),
        nonce_b64: b64e(&nonce),
        ciphertext_b64: b64e(&ct),
    })
}

pub fn unwrap_dek_with_password(vault_id: &str, wrap: &KeyWrap, password: &str) -> AppResult<Dek> {
    let salt = b64d(&wrap.salt_b64).map_err(|_| AppError::MasterInvalid)?;
    let nonce_vec = b64d(&wrap.nonce_b64).map_err(|_| AppError::MasterInvalid)?;
    let ct = b64d(&wrap.ciphertext_b64).map_err(|_| AppError::MasterInvalid)?;
    if salt.len() != SALT_LEN || nonce_vec.len() != NONCE_LEN {
        return Err(AppError::MasterInvalid);
    }
    let nonce: [u8; NONCE_LEN] = nonce_vec.try_into().map_err(|_| AppError::MasterInvalid)?;
    let kek = derive_key(password, &salt).map_err(|_| AppError::MasterInvalid)?;
    let aad = wrap_aad(vault_id, wrap.user_id, &wrap.username);
    let plain = Zeroizing::new(decrypt_xchacha(&kek, &nonce, &ct, &aad).map_err(|_| AppError::MasterInvalid)?);
    Dek::from_slice(&plain)
}

/// HKDF-SHA256 de 32 bytes.
pub fn hkdf32(ikm: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let hk = hkdf::Hkdf::<Sha256>::new(Some(salt), ikm);
    let mut out = [0u8; 32];
    hk.expand(info, &mut out).expect("32 bytes es una longitud HKDF válida");
    out
}

// ---------------------------------------------------------------------------
// Vault (metadatos de desbloqueo; vive fuera de la base cifrada)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustodianBinding {
    pub key_id: String,
    pub public_key_b64: String,
    pub recovery_blob_b64: String,
    pub enrolled_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vault {
    pub version: u32,
    pub vault_id: String,
    pub created_at: String,
    pub wraps: Vec<KeyWrap>,
    #[serde(default)]
    pub custodian: Option<CustodianBinding>,
}

impl Vault {
    pub fn wrap_for(&self, user_id: i64, username: &str, dek: &Dek, password: &str) -> AppResult<KeyWrap> {
        wrap_dek_for_user(&self.vault_id, user_id, username, dek, password)
    }

    pub fn find_wrap(&self, username: &str) -> Option<&KeyWrap> {
        self.wraps.iter().find(|w| w.username.eq_ignore_ascii_case(username))
    }

    pub fn upsert_wrap(&mut self, wrap: KeyWrap) {
        if let Some(existing) = self.wraps.iter_mut().find(|w| w.user_id == wrap.user_id) {
            *existing = wrap;
        } else {
            self.wraps.push(wrap);
        }
    }

    pub fn remove_wrap_user(&mut self, user_id: i64) {
        self.wraps.retain(|w| w.user_id != user_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_unwrap_dek() {
        let dek = Dek::generate();
        let vault_id = random_hex(8);
        let wrap = wrap_dek_for_user(&vault_id, 7, "docente", &dek, "ContraseñaSegura2026").unwrap();
        let out = unwrap_dek_with_password(&vault_id, &wrap, "ContraseñaSegura2026").unwrap();
        assert_eq!(dek.as_bytes(), out.as_bytes());
        assert!(unwrap_dek_with_password(&vault_id, &wrap, "incorrecta").is_err());
    }

    #[test]
    fn password_hash_roundtrip() {
        let h = hash_password("PruebaClave123").unwrap();
        assert!(verify_password("PruebaClave123", &h));
        assert!(!verify_password("OtraClave123", &h));
    }

    #[test]
    fn policy_and_generation() {
        for _ in 0..200 {
            let p = generate_password();
            assert!(validate_password_policy(&p).is_ok(), "contraseña generada inválida");
        }
        assert!(validate_password_policy("corta1").is_err());
        assert!(validate_password_policy("sinNumerosSoloLetras").is_err());
        let max_ok = format!("a1{}", "x".repeat(254));
        assert_eq!(max_ok.chars().count(), 256);
        assert!(validate_password_policy(&max_ok).is_ok());
        let too_long = format!("a1{}", "x".repeat(255));
        assert!(validate_password_policy(&too_long).is_err());
    }
}
