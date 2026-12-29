// SPDX-License-Identifier: GPL-3.0-or-later
//! Consola de autoridad escolar: activación de cuentas de autoridad y actos
//! con dos testigos.
//!
//! Las cuentas de autoridad no tienen envoltura de DEK: no pueden desbloquear
//! la base ni consultar datos académicos. Su consola solo permite:
//! - consultar el directorio mínimo del personal;
//! - asignar/restituir director(a) con dos testigos;
//! - crear, cesar, reactivar o regenerar el acceso de otras autoridades;
//! - consultar los actos de autoridad, sus evidencias y constancias.
//!
//! Las cuentas de autoridad usan contraseña convencional sin caducidad y un
//! código de activación de un solo uso que no vence por tiempo.

use std::io::Cursor;

use data_encoding::BASE32_NOPAD;
use image::{DynamicImage, ImageFormat};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::crypto::{
    b64d, b64e, generate_password, hash_password, random_bytes, sha256_hex, validate_password_policy,
    verify_dummy_password, verify_password, Dek,
};
use crate::db::{
    audit, now_iso, read_vault, write_vault, MAX_AUTORIDADES_ACTIVAS, ROL_AUTORIDAD, ROL_DIRECTOR,
    ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR,
};
use crate::error::{AppError, AppResult};
use crate::models::UserInfo;
use crate::users::{
    ensure_account_usable, get_user, get_user_by_username, valid_person_name, validate_username,
};

pub const ACTIVATION_PREFIX: &str = "AMXA1";
pub const RECOVERY_PREFIX: &str = "AMXRC1";
pub const RECOVERY_CODE_COUNT: usize = 5;
pub const WITNESS_MIN: usize = 2;
pub const SIGN_REQUEST_TTL_HOURS: i64 = 24;
const MAX_EVIDENCE_INPUT_BYTES: usize = 8 * 1024 * 1024;
const MAX_EVIDENCE_DIM: u32 = 10_000;
const MAX_EVIDENCE_PIXELS: u64 = 40_000_000;
const MAX_EVIDENCE_SIDE: u32 = 1600;
pub(crate) const INVALID_PASSWORD_HASH: &str = "!activacion-pendiente";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WitnessCredentials {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AuthorityActCommon {
    #[serde(default)]
    pub motivo: String,
    #[serde(default)]
    pub doc_ref: String,
    #[serde(default)]
    pub doc_resguardo: String,
    #[serde(default)]
    pub evidence_base64: Option<String>,
    #[serde(default)]
    pub testigo1: Option<WitnessCredentials>,
    #[serde(default)]
    pub testigo2: Option<WitnessCredentials>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignDirectorRequest {
    /// `promover` (docente activo), `crear` (cuenta nueva) o `restituir`
    /// (director inhabilitado, solo autoridad).
    pub accion: String,
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub nombre: Option<String>,
    #[serde(flatten)]
    pub common: AuthorityActCommon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManageAuthorityRequest {
    /// `crear`, `cesar`, `reactivar`, `codigo`
    pub accion: String,
    #[serde(default)]
    pub user_id: Option<i64>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub nombre: Option<String>,
    #[serde(default)]
    pub cargo: Option<String>,
    #[serde(flatten)]
    pub common: AuthorityActCommon,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WitnessSummary {
    pub user_id: Option<i64>,
    pub username: String,
    pub rol: String,
    pub signed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisabledUser {
    pub id: i64,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorAssignmentResult {
    pub ok: bool,
    pub act_id: i64,
    pub message: String,
    pub director_user_id: i64,
    pub director_username: String,
    pub director_nombre: String,
    pub temporary_password: String,
    pub inhabilitados: Vec<DisabledUser>,
    pub testigos: Vec<WitnessSummary>,
    pub evidence_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityManagementResult {
    pub ok: bool,
    pub act_id: i64,
    pub user_id: i64,
    pub username: String,
    pub activation_code: Option<String>,
    pub message: String,
    pub testigos: Vec<WitnessSummary>,
    pub evidence_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityStaffItem {
    pub id: i64,
    pub username: String,
    pub nombre: String,
    pub rol: String,
    pub activo: bool,
    pub cargo: Option<String>,
    pub pendiente_activacion: bool,
    pub puede_testificar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityActRow {
    pub id: i64,
    pub tipo: String,
    pub created_at: String,
    pub executed_at: String,
    pub created_by_username: String,
    pub created_by_rol: String,
    pub target_user_id: Option<i64>,
    pub target_username: Option<String>,
    pub target_nombre: String,
    pub detalle: Value,
    pub motivo: String,
    pub doc_ref: String,
    pub doc_resguardo: String,
    pub witness1: Option<WitnessSummary>,
    pub witness2: Option<WitnessSummary>,
    pub result: Value,
    pub evidence_sha256: String,
    pub evidence_disponible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityEvidence {
    pub id: i64,
    pub mime: String,
    pub sha256: String,
    pub base64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityActivationResult {
    pub user: UserInfo,
    pub message: String,
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedWitness {
    pub(crate) id: i64,
    pub(crate) username: String,
    pub(crate) rol: String,
    pub(crate) signed_at: String,
}

impl ResolvedWitness {
    pub(crate) fn summary(&self) -> WitnessSummary {
        WitnessSummary {
            user_id: Some(self.id),
            username: self.username.clone(),
            rol: self.rol.clone(),
            signed_at: self.signed_at.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct EvidenceData {
    pub(crate) blob: Vec<u8>,
    pub(crate) mime: String,
    pub(crate) sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CleanCommon {
    pub(crate) motivo: String,
    pub(crate) doc_ref: String,
    pub(crate) doc_resguardo: String,
}

fn clean_text(label: &str, raw: &str, max: usize, multiline: bool) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > max {
        return Err(AppError::BadRequest(format!("{label} excede {max} caracteres.")));
    }
    if trimmed.chars().any(|c| {
        c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t'))
    }) {
        return Err(AppError::BadRequest(format!("{label} contiene caracteres de control no permitidos.")));
    }
    Ok(trimmed.to_string())
}

pub(crate) fn clean_common_payload(common: &AuthorityActCommon) -> AppResult<CleanCommon> {
    Ok(CleanCommon {
        motivo: clean_text("El motivo o referencia", &common.motivo, 1000, true)?,
        doc_ref: clean_text("La referencia del oficio", &common.doc_ref, 200, false)?,
        doc_resguardo: clean_text("La nota de resguardo", &common.doc_resguardo, 500, true)?,
    })
}

fn clean_common(common: &AuthorityActCommon) -> AppResult<CleanCommon> {
    if common.testigo1.is_none() || common.testigo2.is_none() {
        return Err(AppError::BadRequest("Se requieren dos testigos activos para autorizar el acto.".into()));
    }
    clean_common_payload(common)
}

pub fn generate_activation_code() -> String {
    let token = BASE32_NOPAD.encode(&random_bytes(20));
    format!("{ACTIVATION_PREFIX}.{token}")
}

pub fn hash_activation_code(code: &str) -> String {
    sha256_hex(code.trim().as_bytes())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn count_active_authorities(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM users WHERE rol = ?1 AND activo = 1",
        params![ROL_AUTORIDAD],
        |r| r.get(0),
    )?)
}

pub fn count_all_authorities(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM users WHERE rol = ?1",
        params![ROL_AUTORIDAD],
        |r| r.get(0),
    )?)
}

pub fn count_pending_authorities(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM users u
         JOIN authority_activations a ON a.user_id = u.id
         WHERE u.rol = ?1 AND u.activo = 1",
        params![ROL_AUTORIDAD],
        |r| r.get(0),
    )?)
}

fn count_activated_authorities_excluding(conn: &Connection, exclude_id: Option<i64>) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM users u
         WHERE u.rol = ?1 AND u.activo = 1
           AND (?2 IS NULL OR u.id <> ?2)
           AND NOT EXISTS (SELECT 1 FROM authority_activations a WHERE a.user_id = u.id)",
        params![ROL_AUTORIDAD, exclude_id],
        |r| r.get(0),
    )?)
}

pub fn count_activated_authorities(conn: &Connection) -> AppResult<i64> {
    count_activated_authorities_excluding(conn, None)
}

/// Cuenta testigos potencialmente disponibles: roles docente/secretaría/subdirección,
/// activos, con contraseña ya cambiada y dentro de vigencia.
pub fn count_eligible_witnesses(conn: &Connection) -> AppResult<i64> {
    let today = crate::db::today_local();
    Ok(conn.query_row(
        "SELECT count(*) FROM users
         WHERE rol IN (?1, ?2, ?3) AND activo = 1 AND must_change_password = 0
           AND (valid_from IS NULL OR valid_from = '' OR valid_from <= ?4)
           AND (valid_until IS NULL OR valid_until = '' OR valid_until >= ?4)",
        params![ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR, today],
        |r| r.get(0),
    )?)
}

pub(crate) fn set_authority_activation(conn: &Connection, user_id: i64, created_by: Option<i64>) -> AppResult<String> {
    let code = generate_activation_code();
    conn.execute(
        "INSERT INTO authority_activations(user_id, code_hash, created_at, created_by)
         VALUES (?1,?2,?3,?4)
         ON CONFLICT(user_id) DO UPDATE SET code_hash = excluded.code_hash, created_at = excluded.created_at,
           created_by = excluded.created_by",
        params![user_id, hash_activation_code(&code), now_iso(), created_by],
    )?;
    Ok(code)
}

pub(crate) fn validate_cargo(raw: &str) -> AppResult<String> {
    let cleaned = clean_text("El cargo de la autoridad", raw, 80, false)?;
    if cleaned.is_empty() {
        return Err(AppError::BadRequest("Indica el cargo de la autoridad (supervisor, jefe de sector, encargado…).".into()));
    }
    Ok(cleaned)
}

/// Inserta una cuenta de autoridad con código de activación pendiente. No crea
/// envoltura de DEK. Debe llamarse dentro de una transacción controlada por el
/// llamador. Devuelve `(user_id, activation_code)`.
pub(crate) fn insert_authority_account(
    conn: &Connection,
    username_raw: &str,
    nombre_raw: &str,
    cargo_raw: &str,
    created_by: Option<i64>,
) -> AppResult<(i64, String)> {
    let username = validate_username(username_raw)?;
    if !valid_person_name(nombre_raw) {
        return Err(AppError::BadRequest(
            "El nombre de la autoridad es obligatorio, máximo 120 caracteres y sin controles.".into(),
        ));
    }
    let cargo = validate_cargo(cargo_raw)?;
    if count_active_authorities(conn)? >= MAX_AUTORIDADES_ACTIVAS {
        return Err(AppError::Conflict(format!(
            "Máximo {MAX_AUTORIDADES_ACTIVAS} cuentas de autoridad activas; inhabilita una antes de crear otra."
        )));
    }
    if get_user_by_username(conn, &username)?.is_some() {
        return Err(AppError::Conflict("Ese nombre de usuario ya existe.".into()));
    }
    let now = now_iso();
    conn.execute(
        "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
         VALUES (?1,?2,?3,?4,1,0,?5)",
        params![username, nombre_raw.trim(), ROL_AUTORIDAD, INVALID_PASSWORD_HASH, now],
    )?;
    let user_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO authority_profiles(user_id, cargo, created_at) VALUES (?1,?2,?3)
         ON CONFLICT(user_id) DO UPDATE SET cargo = excluded.cargo",
        params![user_id, cargo, now],
    )?;
    let code = set_authority_activation(conn, user_id, created_by)?;
    Ok((user_id, code))
}

const RECOVERY_CODE_LABEL: &str = "Código de recuperación inválido o no disponible.";

pub fn normalize_recovery_code(code: &str) -> String {
    code.trim().to_ascii_uppercase()
}

pub fn hash_recovery_code(code: &str) -> String {
    sha256_hex(normalize_recovery_code(code).as_bytes())
}

fn generate_recovery_code() -> String {
    format!("{RECOVERY_PREFIX}.{}", BASE32_NOPAD.encode(&random_bytes(16)))
}

/// Reemplaza el lote de códigos de recuperación de una cuenta de autoridad y
/// devuelve los códigos en claro una sola vez. Solo se guardan sus hashes.
pub fn set_authority_recovery_codes(conn: &Connection, user_id: i64) -> AppResult<Vec<String>> {
    conn.execute("DELETE FROM authority_recovery_codes WHERE user_id = ?1", params![user_id])?;
    let now = now_iso();
    let mut codes = Vec::with_capacity(RECOVERY_CODE_COUNT);
    for _ in 0..RECOVERY_CODE_COUNT {
        let code = generate_recovery_code();
        conn.execute(
            "INSERT INTO authority_recovery_codes(user_id, code_hash, created_at) VALUES (?1,?2,?3)",
            params![user_id, hash_recovery_code(&code), now],
        )?;
        codes.push(code);
    }
    Ok(codes)
}

/// Activa la contraseña de una cuenta de autoridad con su código de un solo
/// uso y genera un lote inicial de códigos de recuperación personales.
pub fn activate_authority_with_recovery(
    conn: &Connection,
    username_raw: &str,
    code_raw: &str,
    new_password: &str,
) -> AppResult<(UserInfo, Vec<String>)> {
    let username = username_raw.trim().to_lowercase();
    let code = code_raw.trim();
    if username.is_empty() || code.is_empty() || code.len() > 160 {
        return Err(AppError::BadRequest("Código de activación inválido o cuenta no disponible.".into()));
    }
    let row: Option<(i64, String, i64, Option<String>)> = conn
        .query_row(
            "SELECT u.id, u.rol, u.activo, a.code_hash
             FROM users u LEFT JOIN authority_activations a ON a.user_id = u.id
             WHERE u.username = ?1 COLLATE NOCASE",
            params![username],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let Some((user_id, rol, activo, hash)) = row else {
        verify_dummy_password(new_password);
        return Err(AppError::BadRequest("Código de activación inválido o cuenta no disponible.".into()));
    };
    if rol != ROL_AUTORIDAD || activo == 0 || hash.is_none() {
        return Err(AppError::BadRequest("Código de activación inválido o cuenta no disponible.".into()));
    }
    let expected = hash.unwrap_or_default();
    if !constant_time_eq(&expected, &hash_activation_code(code)) {
        return Err(AppError::BadRequest("Código de activación inválido o cuenta no disponible.".into()));
    }
    validate_password_policy(new_password)?;
    let new_hash = hash_password(new_password)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 0, activo = 1 WHERE id = ?2",
        params![new_hash, user_id],
    )?;
    tx.execute("DELETE FROM authority_activations WHERE user_id = ?1", params![user_id])?;
    let recovery_codes = set_authority_recovery_codes(&tx, user_id)?;
    tx.commit()?;
    let user = get_user(conn, user_id)?;
    let _ = audit(
        conn,
        Some(user.id),
        &user.username,
        &user.rol,
        "autoridad_activada",
        Some("usuario"),
        Some(&user.id.to_string()),
        "La autoridad activó su contraseña con código de un solo uso y recibió códigos de recuperación",
    );
    Ok((user, recovery_codes))
}

/// Compatibilidad: activa sin devolver los códigos de recuperación generados.
pub fn activate_authority(
    conn: &Connection,
    username_raw: &str,
    code_raw: &str,
    new_password: &str,
) -> AppResult<UserInfo> {
    Ok(activate_authority_with_recovery(conn, username_raw, code_raw, new_password)?.0)
}

/// Restablece la contraseña de una autoridad con un código de recuperación de
/// un solo uso. Emite un lote nuevo de códigos de recuperación.
pub fn recover_authority_with_code(
    conn: &Connection,
    username_raw: &str,
    code_raw: &str,
    new_password: &str,
) -> AppResult<(UserInfo, Vec<String>)> {
    let username = username_raw.trim().to_lowercase();
    let code = normalize_recovery_code(code_raw);
    if username.is_empty() || code.is_empty() || code.len() > 200 {
        return Err(AppError::BadRequest(RECOVERY_CODE_LABEL.into()));
    }
    let row: Option<(i64, String, i64)> = conn
        .query_row(
            "SELECT id, rol, activo FROM users WHERE username = ?1 COLLATE NOCASE",
            params![username],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((user_id, rol, activo)) = row else {
        verify_dummy_password(new_password);
        return Err(AppError::BadRequest(RECOVERY_CODE_LABEL.into()));
    };
    if rol != ROL_AUTORIDAD || activo == 0 {
        return Err(AppError::BadRequest(RECOVERY_CODE_LABEL.into()));
    }
    let code_hash = hash_recovery_code(&code);
    let mut matched = false;
    {
        let mut stmt = conn.prepare(
            "SELECT code_hash FROM authority_recovery_codes WHERE user_id = ?1 AND used_at IS NULL",
        )?;
        let rows = stmt.query_map(params![user_id], |r| r.get::<_, String>(0))?;
        for row in rows {
            if constant_time_eq(&row?, &code_hash) {
                matched = true;
            }
        }
    }
    if !matched {
        return Err(AppError::BadRequest(RECOVERY_CODE_LABEL.into()));
    }
    validate_password_policy(new_password)?;
    let new_hash = hash_password(new_password)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 0, activo = 1 WHERE id = ?2",
        params![new_hash, user_id],
    )?;
    tx.execute("DELETE FROM authority_activations WHERE user_id = ?1", params![user_id])?;
    let recovery_codes = set_authority_recovery_codes(&tx, user_id)?;
    tx.commit()?;
    let user = get_user(conn, user_id)?;
    let _ = audit(
        conn,
        Some(user.id),
        &user.username,
        &user.rol,
        "autoridad_recuperada",
        Some("usuario"),
        Some(&user.id.to_string()),
        "La autoridad restableció su contraseña con un código de recuperación de un solo uso",
    );
    Ok((user, recovery_codes))
}

/// Regenera los códigos de recuperación de la autoridad autenticada tras
/// confirmar su contraseña actual. Invalida los códigos anteriores.
pub fn regenerate_recovery_codes(
    conn: &Connection,
    actor: &UserInfo,
    current_password: &str,
) -> AppResult<Vec<String>> {
    if actor.rol != ROL_AUTORIDAD {
        return Err(AppError::Forbidden("Solo una cuenta de autoridad puede regenerar sus códigos de recuperación.".into()));
    }
    if current_password.is_empty() || current_password.len() > 256 {
        return Err(AppError::BadRequest("La contraseña actual no es correcta.".into()));
    }
    let hash: String = conn.query_row(
        "SELECT password_hash FROM users WHERE id = ?1",
        params![actor.id],
        |r| r.get(0),
    )?;
    if !verify_password(current_password, &hash) {
        return Err(AppError::BadRequest("La contraseña actual no es correcta.".into()));
    }
    let tx = conn.unchecked_transaction()?;
    let codes = set_authority_recovery_codes(&tx, actor.id)?;
    tx.commit()?;
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "codigos_recuperacion_regenerados",
        Some("usuario"),
        Some(&actor.id.to_string()),
        "Se regeneraron los códigos de recuperación de la autoridad; los anteriores quedaron invalidados",
    );
    Ok(codes)
}

pub(crate) fn normalize_evidence(raw: Option<&str>) -> AppResult<Option<EvidenceData>> {
    let Some(input) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let b64 = if let Some(pos) = input.find(',') {
        if input[..pos].starts_with("data:") {
            &input[pos + 1..]
        } else {
            input
        }
    } else {
        input
    };
    let bytes = b64d(b64).map_err(|_| AppError::BadRequest("La fotografía del documento no es base64 válido.".into()))?;
    if bytes.len() > MAX_EVIDENCE_INPUT_BYTES {
        return Err(AppError::BadRequest("La fotografía del documento excede 8 MB.".into()));
    }
    let reader = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| AppError::BadRequest("No se pudo interpretar la fotografía del documento.".into()))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|_| AppError::BadRequest("No se pudo interpretar la fotografía del documento.".into()))?;
    if w == 0 || h == 0 || w > MAX_EVIDENCE_DIM || h > MAX_EVIDENCE_DIM || (w as u64) * (h as u64) > MAX_EVIDENCE_PIXELS {
        return Err(AppError::BadRequest("La fotografía del documento tiene dimensiones demasiado grandes.".into()));
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|_| AppError::BadRequest("Formato de imagen no soportado (usa JPG, PNG o WebP).".into()))?;
    let resized = if w.max(h) > MAX_EVIDENCE_SIDE {
        let scale = MAX_EVIDENCE_SIDE as f32 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        img.resize(nw, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut jpeg = Vec::new();
    DynamicImage::ImageRgb8(resized.to_rgb8())
        .write_to(&mut Cursor::new(&mut jpeg), ImageFormat::Jpeg)
        .map_err(|_| AppError::BadRequest("No se pudo procesar la fotografía del documento.".into()))?;
    if jpeg.len() > MAX_EVIDENCE_INPUT_BYTES {
        return Err(AppError::BadRequest("La fotografía procesada excede el tamaño permitido.".into()));
    }
    let sha256 = sha256_hex(&jpeg);
    Ok(Some(EvidenceData {
        blob: jpeg,
        mime: "image/jpeg".into(),
        sha256,
    }))
}

fn verify_witness(
    conn: &Connection,
    creds: &WitnessCredentials,
    actor_id: i64,
    target_id: Option<i64>,
    other_witness: Option<i64>,
    label: &str,
) -> AppResult<ResolvedWitness> {
    let username = creds.username.trim();
    let password = &creds.password;
    if username.is_empty() || username.chars().count() > 64 || password.is_empty() || password.len() > 256 {
        return Err(AppError::BadRequest(format!("Credenciales del {label} inválidas.")));
    }
    let Some(user) = get_user_by_username(conn, username)? else {
        verify_dummy_password(password);
        return Err(AppError::BadRequest(format!("Credenciales del {label} inválidas o cuenta no elegible.")));
    };
    if !matches!(user.rol.as_str(), ROL_DOCENTE | ROL_SECRETARIA | ROL_SUBDIRECTOR) {
        return Err(AppError::BadRequest(format!(
            "El {label} debe ser una cuenta activa de docente, secretaría o subdirector(a)."
        )));
    }
    if user.id == actor_id || target_id == Some(user.id) || other_witness == Some(user.id) {
        return Err(AppError::BadRequest(format!(
            "El {label} no puede ser la autoridad, la persona designada ni el otro testigo."
        )));
    }
    if ensure_account_usable(&user).is_err() {
        return Err(AppError::BadRequest(format!("La cuenta del {label} no está activa o vigente.")));
    }
    if user.must_change_password {
        return Err(AppError::BadRequest(format!(
            "El {label} debe cambiar su contraseña inicial antes de firmar como testigo."
        )));
    }
    let hash: String = conn.query_row("SELECT password_hash FROM users WHERE id = ?1", params![user.id], |r| r.get(0))?;
    if !verify_password(password, &hash) {
        return Err(AppError::BadRequest(format!("Credenciales del {label} inválidas.")));
    }
    Ok(ResolvedWitness {
        id: user.id,
        username: user.username,
        rol: user.rol,
        signed_at: now_iso(),
    })
}

fn resolve_witnesses(
    conn: &Connection,
    actor_id: i64,
    target_id: Option<i64>,
    common: &AuthorityActCommon,
) -> AppResult<(ResolvedWitness, ResolvedWitness)> {
    let c1 = common
        .testigo1
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("Falta la cuenta del testigo 1.".into()))?;
    let c2 = common
        .testigo2
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("Falta la cuenta del testigo 2.".into()))?;
    if c1.username.trim().eq_ignore_ascii_case(c2.username.trim()) {
        return Err(AppError::BadRequest("Los dos testigos deben ser cuentas distintas.".into()));
    }
    let w1 = verify_witness(conn, c1, actor_id, target_id, None, "testigo 1")?;
    let w2 = verify_witness(conn, c2, actor_id, target_id, Some(w1.id), "testigo 2")?;
    Ok((w1, w2))
}

#[allow(clippy::too_many_arguments)]
fn insert_authority_act(
    conn: &Connection,
    tipo: &str,
    actor: &UserInfo,
    target_user_id: Option<i64>,
    target_username: Option<&str>,
    target_nombre: &str,
    detalle: Value,
    common: &CleanCommon,
    witnesses: &(ResolvedWitness, ResolvedWitness),
    result: Value,
    evidence: Option<&EvidenceData>,
) -> AppResult<i64> {
    let now = now_iso();
    conn.execute(
        "INSERT INTO authority_acts(tipo, created_at, executed_at, created_by, created_by_username, created_by_rol,
           target_user_id, target_username, target_nombre, detalle_json, motivo, doc_ref, doc_resguardo,
           witness1_user_id, witness1_username, witness1_rol, witness1_signed_at,
           witness2_user_id, witness2_username, witness2_rol, witness2_signed_at,
           result_json, evidence_sha256)
         VALUES (?1,?2,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22)",
        params![
            tipo,
            now,
            actor.id,
            actor.username,
            actor.rol,
            target_user_id,
            target_username,
            target_nombre,
            serde_json::to_string(&detalle)?,
            common.motivo,
            common.doc_ref,
            common.doc_resguardo,
            witnesses.0.id,
            witnesses.0.username,
            witnesses.0.rol,
            witnesses.0.signed_at,
            witnesses.1.id,
            witnesses.1.username,
            witnesses.1.rol,
            witnesses.1.signed_at,
            serde_json::to_string(&result)?,
            evidence.map(|e| e.sha256.as_str()).unwrap_or(""),
        ],
    )?;
    let act_id = conn.last_insert_rowid();
    if let Some(ev) = evidence {
        conn.execute(
            "INSERT INTO authority_act_documents(act_id, mime, blob, sha256) VALUES (?1,?2,?3,?4)",
            params![act_id, ev.mime, ev.blob, ev.sha256],
        )?;
    }
    Ok(act_id)
}

#[derive(Debug, Clone)]
pub(crate) enum DirectorTarget {
    Promote(i64),
    Create { username: String, nombre: String },
    Restore(i64),
}

impl DirectorTarget {
    pub(crate) fn existing_id(&self) -> Option<i64> {
        match self {
            DirectorTarget::Promote(id) | DirectorTarget::Restore(id) => Some(*id),
            DirectorTarget::Create { .. } => None,
        }
    }
}

/// Valida rol del actor, acción y objetivo de un acto de dirección sin exigir aún
/// testigos. Se usa tanto en la ruta síncrona como al crear/ejecutar solicitudes.
pub(crate) fn resolve_director_action(
    conn: &Connection,
    actor: &UserInfo,
    accion_raw: &str,
    user_id: Option<i64>,
    username: Option<&str>,
    nombre: Option<&str>,
) -> AppResult<(String, DirectorTarget)> {
    let es_autoridad = actor.rol == ROL_AUTORIDAD;
    let es_director = actor.rol == ROL_DIRECTOR;
    if !es_autoridad && !es_director {
        return Err(AppError::Forbidden(
            "Solo la autoridad escolar o el director en funciones pueden realizar esta acción.".into(),
        ));
    }
    let accion = accion_raw.trim().to_lowercase();
    if !matches!(accion.as_str(), "promover" | "crear" | "restituir") {
        return Err(AppError::BadRequest("Acción de dirección inválida.".into()));
    }
    if accion == "restituir" && !es_autoridad {
        return Err(AppError::Forbidden(
            "Solo la autoridad escolar puede restituir a un director inhabilitado.".into(),
        ));
    }
    let target = match accion.as_str() {
        "promover" => {
            let id = user_id.ok_or_else(|| {
                AppError::BadRequest("Selecciona el docente o subdirector(a) que será director(a).".into())
            })?;
            let u = get_user(conn, id)?;
            if !matches!(u.rol.as_str(), ROL_DOCENTE | ROL_SUBDIRECTOR) || !u.activo {
                return Err(AppError::BadRequest(
                    "Solo puede promoverse a un docente o subdirector(a) activo.".into(),
                ));
            }
            DirectorTarget::Promote(id)
        }
        "crear" => {
            let username = validate_username(username.unwrap_or(""))?;
            let nombre = nombre.unwrap_or("").trim().to_string();
            if !valid_person_name(&nombre) {
                return Err(AppError::BadRequest(
                    "El nombre del nuevo director(a) es obligatorio y no puede tener controles.".into(),
                ));
            }
            if get_user_by_username(conn, &username)?.is_some() {
                return Err(AppError::Conflict("Ese nombre de usuario ya existe.".into()));
            }
            DirectorTarget::Create { username, nombre }
        }
        "restituir" => {
            let id = user_id.ok_or_else(|| {
                AppError::BadRequest("Selecciona el director(a) inhabilitado a restituir.".into())
            })?;
            let u = get_user(conn, id)?;
            if u.rol != ROL_DIRECTOR || u.activo {
                return Err(AppError::BadRequest(
                    "Solo puede restituirse una cuenta de director(a) inhabilitada.".into(),
                ));
            }
            DirectorTarget::Restore(id)
        }
        _ => unreachable!(),
    };
    Ok((accion, target))
}

/// Ejecuta un acto de dirección con dos testigos ya validados (firma síncrona o
/// solicitud firmada desde las sesiones de los testigos).
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_director_assignment(
    conn: &Connection,
    data_dir: &std::path::Path,
    actor: &UserInfo,
    accion: &str,
    target: &DirectorTarget,
    common: &CleanCommon,
    evidence: Option<&EvidenceData>,
    w1: &ResolvedWitness,
    w2: &ResolvedWitness,
    dek: &Dek,
) -> AppResult<DirectorAssignmentResult> {
    let es_director = actor.rol == ROL_DIRECTOR;
    let es_autoridad = actor.rol == ROL_AUTORIDAD;
    if !es_autoridad && !es_director {
        return Err(AppError::Forbidden(
            "Solo la autoridad escolar o el director en funciones pueden realizar esta acción.".into(),
        ));
    }
    let old_vault = read_vault(data_dir)?.ok_or_else(|| AppError::Internal("No existe vault.json".into()))?;
    let mut new_vault = old_vault.clone();
    let temp_password = generate_password();
    let new_hash = hash_password(&temp_password)?;
    let tx = conn.unchecked_transaction()?;

    let outcome = (|| -> AppResult<(i64, i64, String, String, Vec<DisabledUser>, String)> {
        let active_dirs: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, username FROM users WHERE rol = ?1 AND activo = 1 ORDER BY id")?;
            let rows = stmt.query_map(params![ROL_DIRECTOR], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            let mut v = Vec::new();
            for row in rows {
                v.push(row?);
            }
            v
        };
        let now = now_iso();
        let (target_id, target_username, target_nombre, detail_prev_role) = match target {
            DirectorTarget::Promote(id) | DirectorTarget::Restore(id) => {
                if matches!(target, DirectorTarget::Promote(_)) {
                    let u = get_user(&tx, *id)?;
                    if !matches!(u.rol.as_str(), ROL_DOCENTE | ROL_SUBDIRECTOR) || !u.activo {
                        return Err(AppError::BadRequest(
                            "Solo puede promoverse a un docente o subdirector(a) activo.".into(),
                        ));
                    }
                }
                let u = get_user(&tx, *id)?;
                tx.execute(
                    "UPDATE users SET rol = ?1, activo = 1, must_change_password = 1, password_hash = ?2,
                       valid_from = NULL, valid_until = NULL WHERE id = ?3",
                    params![ROL_DIRECTOR, new_hash, id],
                )?;
                if matches!(target, DirectorTarget::Promote(_)) {
                    // Al dejar la docencia/subdirección para dirigir, sus grupos quedan sin responsable.
                    tx.execute("UPDATE classrooms SET teacher_id = NULL WHERE teacher_id = ?1", params![id])?;
                }
                (*id, u.username, u.nombre, Some(u.rol))
            }
            DirectorTarget::Create { username, nombre } => {
                if get_user_by_username(&tx, username)?.is_some() {
                    return Err(AppError::Conflict("Ese nombre de usuario ya existe.".into()));
                }
                tx.execute(
                    "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
                     VALUES (?1,?2,?3,?4,1,1,?5)",
                    params![username, nombre, ROL_DIRECTOR, new_hash, now],
                )?;
                let id = tx.last_insert_rowid();
                (id, username.clone(), nombre.clone(), None)
            }
        };
        let wrap = new_vault.wrap_for(target_id, &target_username, dek, &temp_password)?;
        new_vault.upsert_wrap(wrap);
        write_vault(data_dir, &new_vault)?;

        let mut inhabilitados = Vec::new();
        for (old_id, old_username) in active_dirs {
            if old_id == target_id {
                continue;
            }
            tx.execute("UPDATE users SET activo = 0 WHERE id = ?1", params![old_id])?;
            tx.execute("UPDATE classrooms SET teacher_id = NULL WHERE teacher_id = ?1", params![old_id])?;
            inhabilitados.push(DisabledUser { id: old_id, username: old_username });
        }
        let tipo = if es_director {
            "entrega_director"
        } else if accion == "restituir" {
            "restituir_director"
        } else {
            "asignar_director"
        };
        let detalle = json!({
            "accion": accion,
            "rol_anterior": detail_prev_role,
            "directores_inhabilitados": inhabilitados,
            "origen": if es_director { "director_en_funciones" } else { "autoridad_escolar" },
            "firmas": "sesiones_de_testigos",
        });
        let result_json = json!({
            "director_user_id": target_id,
            "director_username": target_username,
            "director_nombre": target_nombre,
            "inhabilitados": inhabilitados,
        });
        let witnesses = (w1.clone(), w2.clone());
        let act_id = insert_authority_act(
            &tx,
            tipo,
            actor,
            Some(target_id),
            Some(&target_username),
            &target_nombre,
            detalle,
            common,
            &witnesses,
            result_json,
            evidence,
        )?;
        let audit_action = if es_director {
            "direccion_entregada"
        } else if accion == "restituir" {
            "director_restituido"
        } else {
            "director_asignado"
        };
        let _ = audit(
            &tx,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            audit_action,
            Some("usuario"),
            Some(&target_id.to_string()),
            &format!(
                "director={target_username}; inhabilitados={}; testigos={} ({}) y {} ({}); motivo={}; doc_ref={}; acta={act_id}",
                inhabilitados.iter().map(|d| d.username.as_str()).collect::<Vec<_>>().join(","),
                w1.username, w1.rol, w2.username, w2.rol, common.motivo, common.doc_ref
            ),
        );
        tx.commit()?;
        Ok((act_id, target_id, target_username, target_nombre, inhabilitados, temp_password.clone()))
    })();

    match outcome {
        Ok((act_id, target_id, target_username, target_nombre, inhabilitados, temp_password)) => {
            Ok(DirectorAssignmentResult {
                ok: true,
                act_id,
                message: if es_director {
                    "Dirección entregada. El nuevo director(a) deberá cambiar su contraseña temporal al ingresar.".into()
                } else if accion == "restituir" {
                    "Director(a) restituido(a). El director anterior quedó inhabilitado.".into()
                } else {
                    "Director(a) asignado(a). El director anterior quedó inhabilitado y puede restituirse después.".into()
                },
                director_user_id: target_id,
                director_username: target_username,
                director_nombre: target_nombre,
                temporary_password: temp_password,
                inhabilitados,
                testigos: vec![w1.summary(), w2.summary()],
                evidence_sha256: evidence.map(|e| e.sha256.clone()).unwrap_or_default(),
            })
        }
        Err(e) => {
            let _ = write_vault(data_dir, &old_vault);
            Err(e)
        }
    }
}

/// Versión síncrona de compatibilidad para pruebas del núcleo: recibe las
/// credenciales de los testigos en la misma petición. La API usa solicitudes
/// firmadas desde la sesión propia de cada testigo.
pub fn assign_director(
    conn: &Connection,
    data_dir: &std::path::Path,
    actor: &UserInfo,
    req: &AssignDirectorRequest,
    dek: &Dek,
) -> AppResult<DirectorAssignmentResult> {
    let (accion, target) = resolve_director_action(
        conn,
        actor,
        &req.accion,
        req.user_id,
        req.username.as_deref(),
        req.nombre.as_deref(),
    )?;
    let common = clean_common(&req.common)?;
    let evidence = normalize_evidence(req.common.evidence_base64.as_deref())?;
    let (w1, w2) = resolve_witnesses(conn, actor.id, target.existing_id(), &req.common)?;
    execute_director_assignment(
        conn,
        data_dir,
        actor,
        &accion,
        &target,
        &common,
        evidence.as_ref(),
        &w1,
        &w2,
        dek,
    )
}

fn authority_management_peek_target(
    conn: &Connection,
    actor: &UserInfo,
    accion: &str,
    req: &ManageAuthorityRequest,
) -> AppResult<Option<UserInfo>> {
    if accion == "crear" {
        return Ok(None);
    }
    let u = if let Some(id) = req.user_id {
        get_user(conn, id)?
    } else if let Some(username) = req.username.as_deref() {
        get_user_by_username(conn, username)?
            .ok_or_else(|| AppError::NotFound("Cuenta de autoridad no encontrada.".into()))?
    } else {
        return Err(AppError::BadRequest("Indica la cuenta de autoridad objetivo.".into()));
    };
    if u.rol != ROL_AUTORIDAD {
        return Err(AppError::BadRequest("La cuenta objetivo no es de autoridad.".into()));
    }
    if u.id == actor.id {
        return Err(AppError::BadRequest(
            "Una autoridad no puede cesar, reactivar o regenerar su propia cuenta; pídelo a otra.".into(),
        ));
    }
    Ok(Some(u))
}

/// Ejecuta un acto sobre cuentas de autoridad con dos testigos ya validados.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_authority_management(
    conn: &Connection,
    actor: &UserInfo,
    accion: &str,
    req: &ManageAuthorityRequest,
    common: &CleanCommon,
    evidence: Option<&EvidenceData>,
    w1: &ResolvedWitness,
    w2: &ResolvedWitness,
    bootstrap: bool,
) -> AppResult<AuthorityManagementResult> {
    if actor.rol != ROL_AUTORIDAD && !bootstrap {
        return Err(AppError::Forbidden(
            "Solo una cuenta de autoridad puede gestionar cuentas de autoridad.".into(),
        ));
    }
    if accion == "crear" {
        let tx = conn.unchecked_transaction()?;
        let outcome = (|| -> AppResult<(i64, i64, String, String)> {
            let (target_id, code) = insert_authority_account(
                &tx,
                req.username.as_deref().unwrap_or(""),
                req.nombre.as_deref().unwrap_or(""),
                req.cargo.as_deref().unwrap_or(""),
                Some(actor.id),
            )?;
            let target = get_user(&tx, target_id)?;
            let origen = if bootstrap { "bootstrap_director" } else { "consola_autoridad" };
            let detalle = json!({
                "accion": "crear",
                "cargo": validate_cargo(req.cargo.as_deref().unwrap_or(""))?,
                "origen": origen,
                "firmas": "sesiones_de_testigos",
            });
            let result_json = json!({"usuario": target.username, "cargo": req.cargo.as_deref().unwrap_or("").trim()});
            let act_id = insert_authority_act(
                &tx,
                "alta_autoridad",
                actor,
                Some(target_id),
                Some(&target.username),
                &target.nombre,
                detalle,
                common,
                &(w1.clone(), w2.clone()),
                result_json,
                evidence,
            )?;
            let _ = audit(
                &tx,
                Some(actor.id),
                &actor.username,
                &actor.rol,
                "autoridad_creada",
                Some("usuario"),
                Some(&target_id.to_string()),
                &format!("usuario={}; testigos={} y {}; acta={act_id}", target.username, w1.username, w2.username),
            );
            tx.commit()?;
            Ok((act_id, target_id, target.username, code))
        })();
        let (act_id, target_id, username, code) = outcome?;
        return Ok(AuthorityManagementResult {
            ok: true,
            act_id,
            user_id: target_id,
            username: username.clone(),
            activation_code: Some(code),
            message: format!("Cuenta de autoridad {username} creada. Entrega el código de activación en sobre sellado; no vence y es de un solo uso."),
            testigos: vec![w1.summary(), w2.summary()],
            evidence_sha256: evidence.map(|e| e.sha256.clone()).unwrap_or_default(),
        });
    }

    let target = authority_management_peek_target(conn, actor, accion, req)?
        .ok_or_else(|| AppError::BadRequest("Indica la cuenta de autoridad objetivo.".into()))?;
    let tx = conn.unchecked_transaction()?;
    let tipo;
    let mut activation_code = None;
    let message;
    let detalle;
    match accion {
        "cesar" => {
            if !target.activo {
                return Err(AppError::BadRequest("La cuenta de autoridad ya está inhabilitada.".into()));
            }
            if count_activated_authorities_excluding(&tx, Some(target.id))? < 1 {
                return Err(AppError::BadRequest(
                    "No se puede inhabilitar a la última autoridad activada; crea o activa otra antes.".into(),
                ));
            }
            tx.execute("UPDATE users SET activo = 0 WHERE id = ?1", params![target.id])?;
            tx.execute("DELETE FROM authority_activations WHERE user_id = ?1", params![target.id])?;
            tx.execute("DELETE FROM authority_recovery_codes WHERE user_id = ?1", params![target.id])?;
            tipo = "cese_autoridad";
            detalle = json!({"accion": "cesar", "firmas": "sesiones_de_testigos"});
            message = format!("La cuenta de autoridad {} quedó inhabilitada; su historial se conserva.", target.username);
        }
        "reactivar" => {
            if target.activo {
                return Err(AppError::BadRequest("La cuenta de autoridad ya está activa; para renovar su acceso usa «generar código».".into()));
            }
            if count_active_authorities(&tx)? >= MAX_AUTORIDADES_ACTIVAS {
                return Err(AppError::Conflict(format!("Máximo {MAX_AUTORIDADES_ACTIVAS} cuentas de autoridad activas.")));
            }
            tx.execute(
                "UPDATE users SET activo = 1, password_hash = ?1 WHERE id = ?2",
                params![INVALID_PASSWORD_HASH, target.id],
            )?;
            tx.execute("DELETE FROM authority_recovery_codes WHERE user_id = ?1", params![target.id])?;
            let code = set_authority_activation(&tx, target.id, Some(actor.id))?;
            activation_code = Some(code);
            tipo = "reactivar_autoridad";
            detalle = json!({"accion": "reactivar", "firmas": "sesiones_de_testigos"});
            message = format!("Cuenta de autoridad {} reactivada. Debe activar una contraseña nueva con el código generado.", target.username);
        }
        "codigo" => {
            if !target.activo {
                return Err(AppError::BadRequest("La cuenta de autoridad está inhabilitada; primero reactívala.".into()));
            }
            if count_activated_authorities_excluding(&tx, Some(target.id))? < 1 {
                return Err(AppError::BadRequest(
                    "No se puede invalidar la contraseña de la última autoridad activada; crea o activa otra antes.".into(),
                ));
            }
            tx.execute("UPDATE users SET password_hash = ?1 WHERE id = ?2", params![INVALID_PASSWORD_HASH, target.id])?;
            tx.execute("DELETE FROM authority_recovery_codes WHERE user_id = ?1", params![target.id])?;
            let code = set_authority_activation(&tx, target.id, Some(actor.id))?;
            activation_code = Some(code);
            tipo = "codigo_autoridad";
            detalle = json!({"accion": "codigo", "firmas": "sesiones_de_testigos"});
            message = format!("Se generó un nuevo código de activación para {}. El anterior quedó invalidado; el código no vence y es de un solo uso.", target.username);
        }
        _ => return Err(AppError::BadRequest("Acción de autoridad inválida.".into())),
    }
    let act_id = insert_authority_act(
        &tx,
        tipo,
        actor,
        Some(target.id),
        Some(&target.username),
        &target.nombre,
        detalle,
        common,
        &(w1.clone(), w2.clone()),
        json!({"usuario": target.username, "accion": accion}),
        evidence,
    )?;
    let audit_action = match accion {
        "cesar" => "autoridad_cesada",
        "reactivar" => "autoridad_reactivada",
        _ => "codigo_autoridad_regenerado",
    };
    let _ = audit(
        &tx,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        audit_action,
        Some("usuario"),
        Some(&target.id.to_string()),
        &format!("usuario={}; testigos={} y {}; acta={act_id}", target.username, w1.username, w2.username),
    );
    tx.commit()?;
    Ok(AuthorityManagementResult {
        ok: true,
        act_id,
        user_id: target.id,
        username: target.username,
        activation_code,
        message,
        testigos: vec![w1.summary(), w2.summary()],
        evidence_sha256: evidence.map(|e| e.sha256.clone()).unwrap_or_default(),
    })
}

/// Gestiona cuentas de autoridad con testigos síncronos (compatibilidad/pruebas).
pub fn manage_authority_account(
    conn: &Connection,
    actor: &UserInfo,
    req: &ManageAuthorityRequest,
) -> AppResult<AuthorityManagementResult> {
    let accion = req.accion.trim().to_lowercase();
    if !matches!(accion.as_str(), "crear" | "cesar" | "reactivar" | "codigo") {
        return Err(AppError::BadRequest("Acción de autoridad inválida.".into()));
    }
    let bootstrap = actor.rol == ROL_DIRECTOR
        && accion == "crear"
        && count_all_authorities(conn)? == 0;
    if actor.rol != ROL_AUTORIDAD && !bootstrap {
        return Err(AppError::Forbidden(
            "Solo una cuenta de autoridad puede gestionar cuentas de autoridad.".into(),
        ));
    }
    let common = clean_common(&req.common)?;
    let evidence = normalize_evidence(req.common.evidence_base64.as_deref())?;
    let target_id = authority_management_peek_target(conn, actor, &accion, req)?.map(|u| u.id);
    let (w1, w2) = resolve_witnesses(conn, actor.id, target_id, &req.common)?;
    execute_authority_management(
        conn,
        actor,
        &accion,
        req,
        &common,
        evidence.as_ref(),
        &w1,
        &w2,
        bootstrap,
    )
}

#[derive(Debug, Clone)]
pub(crate) enum RescueTarget {
    Existing { id: i64 },
    Create { username: String, nombre: String, cargo: String },
}

impl RescueTarget {
    pub(crate) fn existing_id(&self) -> Option<i64> {
        match self {
            RescueTarget::Existing { id } => Some(*id),
            RescueTarget::Create { .. } => None,
        }
    }
}

/// Valida las condiciones del rescate local de autoridades (break-glass):
/// director autenticado en el anfitrión y como máximo una autoridad activada.
pub(crate) fn resolve_rescue_target(
    conn: &Connection,
    actor: &UserInfo,
    req: &ManageAuthorityRequest,
) -> AppResult<RescueTarget> {
    if actor.rol != ROL_DIRECTOR {
        return Err(AppError::Forbidden(
            "El rescate local de autoridades solo puede solicitarlo la dirección del plantel.".into(),
        ));
    }
    let activated = count_activated_authorities(conn)?;
    if activated > 1 {
        return Err(AppError::Forbidden(
            "El rescate local solo está disponible cuando hay cero o una autoridad activada; con dos o más, otra autoridad debe gestionar el acto.".into(),
        ));
    }
    if req.user_id.is_some() {
        let target = get_user(conn, req.user_id.unwrap())?;
        if target.rol != ROL_AUTORIDAD {
            return Err(AppError::BadRequest("La cuenta objetivo no es de autoridad.".into()));
        }
        if !target.activo {
            return Err(AppError::BadRequest("La cuenta de autoridad objetivo no está activa.".into()));
        }
        if activated == 1 && count_activated_authorities_excluding(conn, Some(target.id))? > 0 {
            return Err(AppError::Forbidden(
                "Con una autoridad activada, el rescate solo puede regenerar el código de esa misma autoridad.".into(),
            ));
        }
        return Ok(RescueTarget::Existing { id: target.id });
    }
    if activated >= 1 {
        return Err(AppError::Forbidden(
            "Con una autoridad activada, el rescate solo puede regenerar su código; no crear cuentas nuevas.".into(),
        ));
    }
    let username = validate_username(req.username.as_deref().unwrap_or(""))?;
    let nombre = req.nombre.as_deref().unwrap_or("").trim().to_string();
    if !valid_person_name(&nombre) {
        return Err(AppError::BadRequest(
            "El nombre de la autoridad de rescate es obligatorio y no puede tener controles.".into(),
        ));
    }
    let cargo = validate_cargo(req.cargo.as_deref().unwrap_or(""))?;
    if get_user_by_username(conn, &username)?.is_some() {
        return Err(AppError::Conflict("Ese nombre de usuario ya existe.".into()));
    }
    if count_active_authorities(conn)? >= MAX_AUTORIDADES_ACTIVAS {
        return Err(AppError::Conflict(format!(
            "Máximo {MAX_AUTORIDADES_ACTIVAS} cuentas de autoridad activas; selecciona una cuenta existente para regenerar su código."
        )));
    }
    Ok(RescueTarget::Create { username, nombre, cargo })
}

/// Ejecuta el rescate local de autoridades con dos testigos ya validados.
#[allow(clippy::too_many_arguments)]
pub(crate) fn execute_rescue_authority(
    conn: &Connection,
    actor: &UserInfo,
    req: &ManageAuthorityRequest,
    common: &CleanCommon,
    evidence: Option<&EvidenceData>,
    w1: &ResolvedWitness,
    w2: &ResolvedWitness,
    signed: bool,
) -> AppResult<AuthorityManagementResult> {
    let target = resolve_rescue_target(conn, actor, req)?;
    let activated_before = count_activated_authorities(conn)?;
    if let Some(tid) = target.existing_id() {
        if tid == w1.id || tid == w2.id || tid == actor.id {
            return Err(AppError::BadRequest("Un testigo no puede ser la cuenta rescatada.".into()));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let outcome = (|| -> AppResult<(i64, i64, String, String, Option<String>)> {
        let (target_id, target_username, target_nombre, detalle, result_json, code) = match &target {
            RescueTarget::Existing { id } => {
                let u = get_user(&tx, *id)?;
                tx.execute(
                    "UPDATE users SET password_hash = ?1, activo = 1, must_change_password = 0 WHERE id = ?2",
                    params![INVALID_PASSWORD_HASH, id],
                )?;
                tx.execute("DELETE FROM authority_recovery_codes WHERE user_id = ?1", params![id])?;
                let code = set_authority_activation(&tx, *id, Some(actor.id))?;
                (
                    *id,
                    u.username.clone(),
                    u.nombre,
                    json!({
                        "accion": "rescate",
                        "modo": "regenerar_codigo",
                        "autoridades_activadas_antes": activated_before,
                        "origen": "rescate_local_anfitrion",
                        "firmas": if signed { "sesiones_de_testigos" } else { "credenciales_en_acto" },
                    }),
                    json!({"usuario": u.username, "modo": "regenerar_codigo"}),
                    Some(code),
                )
            }
            RescueTarget::Create { username, nombre, cargo } => {
                let (id, code) = insert_authority_account(&tx, username, nombre, cargo, Some(actor.id))?;
                let u = get_user(&tx, id)?;
                (
                    id,
                    u.username.clone(),
                    u.nombre,
                    json!({
                        "accion": "rescate",
                        "modo": "crear_cuenta",
                        "cargo": cargo,
                        "autoridades_activadas_antes": activated_before,
                        "origen": "rescate_local_anfitrion",
                        "firmas": if signed { "sesiones_de_testigos" } else { "credenciales_en_acto" },
                    }),
                    json!({"usuario": u.username, "modo": "crear_cuenta"}),
                    Some(code),
                )
            }
        };
        let act_id = insert_authority_act(
            &tx,
            "rescate_autoridad",
            actor,
            Some(target_id),
            Some(&target_username),
            &target_nombre,
            detalle,
            common,
            &(w1.clone(), w2.clone()),
            result_json,
            evidence,
        )?;
        let _ = audit(
            &tx,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            "rescate_autoridad",
            Some("usuario"),
            Some(&target_id.to_string()),
            &format!("usuario={target_username}; testigos={} y {}; acta={act_id}", w1.username, w2.username),
        );
        tx.commit()?;
        Ok((act_id, target_id, target_username, target_nombre, code))
    })();
    let (act_id, target_id, username, _nombre, activation_code) = outcome?;
    Ok(AuthorityManagementResult {
        ok: true,
        act_id,
        user_id: target_id,
        username: username.clone(),
        activation_code,
        message: format!("Rescate local aplicado sobre {username}. Entrega el código de activación en sobre sellado; no vence y es de un solo uso."),
        testigos: vec![w1.summary(), w2.summary()],
        evidence_sha256: evidence.map(|e| e.sha256.clone()).unwrap_or_default(),
    })
}

pub fn list_authority_staff(conn: &Connection) -> AppResult<Vec<AuthorityStaffItem>> {
    let mut stmt = conn.prepare(
        "SELECT u.id, u.username, u.nombre, u.rol, u.activo, p.cargo,
                CASE WHEN a.user_id IS NOT NULL THEN 1 ELSE 0 END,
                u.must_change_password, u.valid_from, u.valid_until
         FROM users u
         LEFT JOIN authority_profiles p ON p.user_id = u.id
         LEFT JOIN authority_activations a ON a.user_id = u.id
         WHERE u.rol IN ('director','subdirector','docente','secretaria','autoridad')
         ORDER BY CASE u.rol WHEN 'director' THEN 0 WHEN 'subdirector' THEN 1 WHEN 'autoridad' THEN 2 WHEN 'docente' THEN 3 ELSE 4 END,
                  u.activo DESC, u.nombre COLLATE NOCASE",
    )?;
    let today = crate::db::today_local();
    let rows = stmt.query_map([], |r| {
        let rol: String = r.get(3)?;
        let activo = r.get::<_, i64>(4)? != 0;
        let must_change = r.get::<_, i64>(7)? != 0;
        let valid_from: Option<String> = r.get(8)?;
        let valid_until: Option<String> = r.get(9)?;
        let vigente = valid_from.as_deref().map(|v| v.is_empty() || today.as_str() >= v).unwrap_or(true)
            && valid_until.as_deref().map(|v| v.is_empty() || today.as_str() <= v).unwrap_or(true);
        let puede_testificar = activo
            && !must_change
            && vigente
            && matches!(rol.as_str(), ROL_DOCENTE | ROL_SECRETARIA | ROL_SUBDIRECTOR);
        Ok(AuthorityStaffItem {
            id: r.get(0)?,
            username: r.get(1)?,
            nombre: r.get(2)?,
            rol,
            activo,
            cargo: r.get(5)?,
            pendiente_activacion: r.get::<_, i64>(6)? != 0,
            puede_testificar,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn list_authority_acts(conn: &Connection) -> AppResult<Vec<AuthorityActRow>> {
    let mut stmt = conn.prepare(
        "SELECT a.id, a.tipo, a.created_at, a.executed_at, a.created_by_username, a.created_by_rol,
                a.target_user_id, a.target_username, a.target_nombre, a.detalle_json, a.motivo, a.doc_ref, a.doc_resguardo,
                a.witness1_user_id, a.witness1_username, a.witness1_rol, a.witness1_signed_at,
                a.witness2_user_id, a.witness2_username, a.witness2_rol, a.witness2_signed_at,
                a.result_json, a.evidence_sha256,
                CASE WHEN d.act_id IS NOT NULL THEN 1 ELSE 0 END
         FROM authority_acts a
         LEFT JOIN authority_act_documents d ON d.act_id = a.id
         ORDER BY a.id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let parse_json = |s: String| serde_json::from_str::<Value>(&s).unwrap_or_else(|_| json!({}));
        let w1_user: Option<i64> = r.get(13)?;
        let w1_username: Option<String> = r.get(14)?;
        let w1_rol: Option<String> = r.get(15)?;
        let w1_at: Option<String> = r.get(16)?;
        let witness1 = match (w1_username, w1_rol) {
            (Some(username), Some(rol)) => Some(WitnessSummary {
                user_id: w1_user,
                username,
                rol,
                signed_at: w1_at.unwrap_or_default(),
            }),
            _ => None,
        };
        let w2_user: Option<i64> = r.get(17)?;
        let w2_username: Option<String> = r.get(18)?;
        let w2_rol: Option<String> = r.get(19)?;
        let w2_at: Option<String> = r.get(20)?;
        let witness2 = match (w2_username, w2_rol) {
            (Some(username), Some(rol)) => Some(WitnessSummary {
                user_id: w2_user,
                username,
                rol,
                signed_at: w2_at.unwrap_or_default(),
            }),
            _ => None,
        };
        Ok(AuthorityActRow {
            id: r.get(0)?,
            tipo: r.get(1)?,
            created_at: r.get(2)?,
            executed_at: r.get(3)?,
            created_by_username: r.get(4)?,
            created_by_rol: r.get(5)?,
            target_user_id: r.get(6)?,
            target_username: r.get(7)?,
            target_nombre: r.get(8)?,
            detalle: parse_json(r.get(9)?),
            motivo: r.get(10)?,
            doc_ref: r.get(11)?,
            doc_resguardo: r.get(12)?,
            witness1,
            witness2,
            result: parse_json(r.get(21)?),
            evidence_sha256: r.get(22)?,
            evidence_disponible: r.get::<_, i64>(23)? != 0,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_authority_act_evidence(conn: &Connection, act_id: i64) -> AppResult<AuthorityEvidence> {
    conn.query_row(
        "SELECT act_id, mime, blob, sha256 FROM authority_act_documents WHERE act_id = ?1",
        params![act_id],
        |r| {
            let blob: Vec<u8> = r.get(2)?;
            Ok(AuthorityEvidence {
                id: r.get(0)?,
                mime: r.get(1)?,
                sha256: r.get(3)?,
                base64: b64e(&blob),
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Este acto no tiene evidencia fotográfica adjunta.".into()))
}

/// Verifica que el código de activación de una cuenta de autoridad aún exista
/// (uso interno de pruebas/diagnóstico; no expone el código).
pub fn authority_has_pending_activation(conn: &Connection, user_id: i64) -> AppResult<bool> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM authority_activations WHERE user_id = ?1",
        params![user_id], |r| r.get(0),
    )?;
    Ok(n > 0)
}
