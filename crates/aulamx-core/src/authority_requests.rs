// SPDX-License-Identifier: GPL-3.0-or-later
//! Solicitudes de acto de autoridad con firmas asíncronas de testigos.
//!
//! El actor (autoridad o director) crea una solicitud con los datos del acto y
//! evidencia opcional. Cada testigo elegible recibe el aviso en su propia
//! sesión abierta, revisa la solicitud y firma o rechaza con su contraseña en su
//! propio dispositivo. Cuando hay dos firmas válidas, el actor ejecuta el acto.
//! Las contraseñas de los testigos nunca viajan al dispositivo del actor.

use chrono::{Duration, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::authority::{
    clean_common_payload, count_active_authorities,
    execute_authority_management, execute_director_assignment, execute_rescue_authority,
    normalize_evidence, resolve_director_action, resolve_rescue_target, validate_cargo,
    AssignDirectorRequest, AuthorityEvidence, AuthorityManagementResult, CleanCommon,
    DirectorAssignmentResult, DirectorTarget, EvidenceData, ManageAuthorityRequest, ResolvedWitness,
    SIGN_REQUEST_TTL_HOURS,
};
use crate::crypto::{b64e, verify_password, Dek};
use crate::db::{
    audit, now_iso, MAX_AUTORIDADES_ACTIVAS, ROL_AUTORIDAD, ROL_DIRECTOR, ROL_DOCENTE,
    ROL_SECRETARIA, ROL_SUBDIRECTOR,
};
use crate::error::{AppError, AppResult};
use crate::models::UserInfo;
use crate::users::{
    ensure_account_usable, get_user, get_user_by_username, valid_person_name, validate_username,
};

pub const REQUEST_STATUS_PENDIENTE: &str = "pendiente";
pub const REQUEST_STATUS_FIRMADA: &str = "firmada";
pub const REQUEST_STATUS_EJECUTANDO: &str = "ejecutando";
pub const REQUEST_STATUS_EJECUTADA: &str = "ejecutada";
pub const REQUEST_STATUS_RECHAZADA: &str = "rechazada";
pub const REQUEST_STATUS_CANCELADA: &str = "cancelada";
pub const REQUEST_STATUS_EXPIRADA: &str = "expirada";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestSignature {
    pub username: String,
    pub rol: String,
    pub decision: String,
    pub signed_at: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignRequestSummary {
    pub id: i64,
    pub kind: String,
    pub action: String,
    pub status: String,
    pub actor_username: String,
    pub actor_rol: String,
    pub target_user_id: Option<i64>,
    pub target_username: Option<String>,
    pub target_nombre: String,
    pub motivo: String,
    pub doc_ref: String,
    pub doc_resguardo: String,
    pub evidence_disponible: bool,
    pub evidence_sha256: String,
    pub created_at: String,
    pub expires_at: String,
    pub firmas: Vec<RequestSignature>,
    pub error_message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignRequestSignOutcome {
    pub ok: bool,
    pub status: String,
    pub mensaje: String,
    pub firmas_restantes: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", content = "result", rename_all = "snake_case")]
pub enum SignRequestExecution {
    Director(DirectorAssignmentResult),
    Authority(AuthorityManagementResult),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DirectorPayload {
    accion: String,
    #[serde(default)]
    user_id: Option<i64>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    nombre: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AuthorityPayload {
    accion: String,
    #[serde(default)]
    user_id: Option<i64>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    nombre: Option<String>,
    #[serde(default)]
    cargo: Option<String>,
}

const REQUEST_COLS: &str = "id, kind, action, status, local_origin, actor_user_id, actor_username, actor_rol, \
    target_user_id, target_username, target_nombre, payload_json, common_json, evidence_mime, \
    evidence_sha256, created_at, expires_at, resolved_at, result_json, error_message, \
    CASE WHEN evidence_blob IS NOT NULL THEN 1 ELSE 0 END";

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct RequestRow {
    id: i64,
    kind: String,
    action: String,
    status: String,
    local_origin: bool,
    actor_user_id: Option<i64>,
    actor_username: String,
    actor_rol: String,
    target_user_id: Option<i64>,
    target_username: Option<String>,
    target_nombre: String,
    payload_json: String,
    common_json: String,
    evidence_mime: Option<String>,
    evidence_sha256: String,
    created_at: String,
    expires_at: String,
    resolved_at: Option<String>,
    result_json: String,
    error_message: String,
    has_evidence: bool,
}

impl RequestRow {
    fn common(&self) -> AppResult<CleanCommon> {
        serde_json::from_str(&self.common_json)
            .map_err(|e| AppError::Internal(format!("Solicitud de acto con datos comunes inválidos: {e}")))
    }
}

fn map_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<RequestRow> {
    Ok(RequestRow {
        id: r.get(0)?,
        kind: r.get(1)?,
        action: r.get(2)?,
        status: r.get(3)?,
        local_origin: r.get::<_, i64>(4)? != 0,
        actor_user_id: r.get(5)?,
        actor_username: r.get(6)?,
        actor_rol: r.get(7)?,
        target_user_id: r.get(8)?,
        target_username: r.get(9)?,
        target_nombre: r.get(10)?,
        payload_json: r.get(11)?,
        common_json: r.get(12)?,
        evidence_mime: r.get(13)?,
        evidence_sha256: r.get(14)?,
        created_at: r.get(15)?,
        expires_at: r.get(16)?,
        resolved_at: r.get(17)?,
        result_json: r.get(18)?,
        error_message: r.get(19)?,
        has_evidence: r.get::<_, i64>(20)? != 0,
    })
}

fn get_request_row(conn: &Connection, id: i64) -> AppResult<RequestRow> {
    conn.query_row(
        &format!("SELECT {REQUEST_COLS} FROM authority_sign_requests WHERE id = ?1"),
        params![id],
        map_row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Solicitud de acto no encontrada.".into()))
}

fn expires_at() -> String {
    (Utc::now() + Duration::hours(SIGN_REQUEST_TTL_HOURS)).to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn expire_stale_requests(conn: &Connection) -> AppResult<()> {
    let now = now_iso();
    conn.execute(
        "UPDATE authority_sign_requests
         SET status = ?1, resolved_at = ?2, evidence_blob = NULL
         WHERE status IN (?3, ?4) AND expires_at <= ?2",
        params![REQUEST_STATUS_EXPIRADA, now, REQUEST_STATUS_PENDIENTE, REQUEST_STATUS_FIRMADA],
    )?;
    Ok(())
}

fn signatures_for_request(conn: &Connection, request_id: i64) -> AppResult<Vec<RequestSignature>> {
    let mut stmt = conn.prepare(
        "SELECT username, rol, decision, signed_at, reason
         FROM authority_sign_signatures WHERE request_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map(params![request_id], |r| {
        Ok(RequestSignature {
            username: r.get(0)?,
            rol: r.get(1)?,
            decision: r.get(2)?,
            signed_at: r.get(3)?,
            reason: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn summary_from_row(conn: &Connection, row: &RequestRow) -> AppResult<SignRequestSummary> {
    let common = row.common()?;
    Ok(SignRequestSummary {
        id: row.id,
        kind: row.kind.clone(),
        action: row.action.clone(),
        status: row.status.clone(),
        actor_username: row.actor_username.clone(),
        actor_rol: row.actor_rol.clone(),
        target_user_id: row.target_user_id,
        target_username: row.target_username.clone(),
        target_nombre: row.target_nombre.clone(),
        motivo: common.motivo,
        doc_ref: common.doc_ref,
        doc_resguardo: common.doc_resguardo,
        evidence_disponible: row.has_evidence,
        evidence_sha256: row.evidence_sha256.clone(),
        created_at: row.created_at.clone(),
        expires_at: row.expires_at.clone(),
        firmas: signatures_for_request(conn, row.id)?,
        error_message: row.error_message.clone(),
    })
}

#[allow(clippy::too_many_arguments)]
fn insert_request(
    conn: &Connection,
    kind: &str,
    action: &str,
    local_origin: bool,
    actor: &UserInfo,
    target_user_id: Option<i64>,
    target_username: Option<String>,
    target_nombre: String,
    payload: &impl Serialize,
    common: &CleanCommon,
    evidence: Option<&EvidenceData>,
) -> AppResult<SignRequestSummary> {
    let now = now_iso();
    let exp = expires_at();
    let payload_json = serde_json::to_string(payload)?;
    let common_json = serde_json::to_string(common)?;
    conn.execute(
        "INSERT INTO authority_sign_requests(kind, action, status, local_origin, actor_user_id, actor_username,
           actor_rol, target_user_id, target_username, target_nombre, payload_json, common_json,
           evidence_mime, evidence_blob, evidence_sha256, created_at, expires_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
        params![
            kind,
            action,
            REQUEST_STATUS_PENDIENTE,
            local_origin as i64,
            actor.id,
            actor.username,
            actor.rol,
            target_user_id,
            target_username,
            target_nombre,
            payload_json,
            common_json,
            evidence.map(|e| e.mime.as_str()),
            evidence.map(|e| e.blob.as_slice()),
            evidence.map(|e| e.sha256.as_str()).unwrap_or(""),
            now,
            exp,
        ],
    )?;
    let id = conn.last_insert_rowid();
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "solicitud_acto_creada",
        Some("solicitud_acto"),
        Some(&id.to_string()),
        &format!(
            "tipo={kind}; accion={action}; objetivo={} ({})",
            target_username.as_deref().unwrap_or("—"),
            target_nombre
        ),
    );
    let row = get_request_row(conn, id)?;
    summary_from_row(conn, &row)
}

/// Crea una solicitud de acto sobre la dirección (autoridad o entrega voluntaria
/// del director). Los testigos ya no envían su contraseña al actor.
pub fn create_director_request(
    conn: &Connection,
    actor: &UserInfo,
    req: &AssignDirectorRequest,
) -> AppResult<SignRequestSummary> {
    let (accion, target) = resolve_director_action(
        conn,
        actor,
        &req.accion,
        req.user_id,
        req.username.as_deref(),
        req.nombre.as_deref(),
    )?;
    let (target_user_id, target_username, target_nombre) = match &target {
        DirectorTarget::Promote(id) | DirectorTarget::Restore(id) => {
            let u = get_user(conn, *id)?;
            (Some(*id), Some(u.username), u.nombre)
        }
        DirectorTarget::Create { username, nombre } => (None, Some(username.clone()), nombre.clone()),
    };
    let common = clean_common_payload(&req.common)?;
    let evidence = normalize_evidence(req.common.evidence_base64.as_deref())?;
    let payload = DirectorPayload {
        accion: accion.clone(),
        user_id: req.user_id,
        username: req.username.as_deref().map(|s| s.trim().to_lowercase()),
        nombre: req.nombre.as_deref().map(|s| s.trim().to_string()),
    };
    insert_request(
        conn,
        "director",
        &accion,
        false,
        actor,
        target_user_id,
        target_username,
        target_nombre,
        &payload,
        &common,
        evidence.as_ref(),
    )
}

/// Crea una solicitud de gestión de cuentas de autoridad.
pub fn create_authority_request(
    conn: &Connection,
    actor: &UserInfo,
    req: &ManageAuthorityRequest,
) -> AppResult<SignRequestSummary> {
    if actor.rol != ROL_AUTORIDAD {
        return Err(AppError::Forbidden(
            "Solo una cuenta de autoridad puede gestionar cuentas de autoridad.".into(),
        ));
    }
    let accion = req.accion.trim().to_lowercase();
    if !matches!(accion.as_str(), "crear" | "cesar" | "reactivar" | "codigo") {
        return Err(AppError::BadRequest("Acción de autoridad inválida.".into()));
    }
    if accion == "crear" {
        let username = validate_username(req.username.as_deref().unwrap_or(""))?;
        let nombre = req.nombre.as_deref().unwrap_or("").trim().to_string();
        if !valid_person_name(&nombre) {
            return Err(AppError::BadRequest(
                "El nombre de la autoridad es obligatorio, máximo 120 caracteres y sin controles.".into(),
            ));
        }
        let cargo = validate_cargo(req.cargo.as_deref().unwrap_or(""))?;
        if get_user_by_username(conn, &username)?.is_some() {
            return Err(AppError::Conflict("Ese nombre de usuario ya existe.".into()));
        }
        if count_active_authorities(conn)? >= MAX_AUTORIDADES_ACTIVAS {
            return Err(AppError::Conflict(format!(
                "Máximo {MAX_AUTORIDADES_ACTIVAS} cuentas de autoridad activas; inhabilita una antes de crear otra."
            )));
        }
        let payload = AuthorityPayload {
            accion: accion.clone(),
            user_id: None,
            username: Some(username.clone()),
            nombre: Some(nombre.clone()),
            cargo: Some(cargo),
        };
        let common = clean_common_payload(&req.common)?;
        let evidence = normalize_evidence(req.common.evidence_base64.as_deref())?;
        return insert_request(
            conn,
            "authority",
            &accion,
            false,
            actor,
            None,
            Some(username),
            nombre,
            &payload,
            &common,
            evidence.as_ref(),
        );
    }

    let target = if let Some(id) = req.user_id {
        get_user(conn, id)?
    } else if let Some(username) = req.username.as_deref() {
        get_user_by_username(conn, username)?
            .ok_or_else(|| AppError::NotFound("Cuenta de autoridad no encontrada.".into()))?
    } else {
        return Err(AppError::BadRequest("Indica la cuenta de autoridad objetivo.".into()));
    };
    if target.rol != ROL_AUTORIDAD {
        return Err(AppError::BadRequest("La cuenta objetivo no es de autoridad.".into()));
    }
    if target.id == actor.id {
        return Err(AppError::BadRequest(
            "Una autoridad no puede cesar, reactivar o regenerar su propia cuenta; pídelo a otra.".into(),
        ));
    }
    let common = clean_common_payload(&req.common)?;
    let evidence = normalize_evidence(req.common.evidence_base64.as_deref())?;
    let payload = AuthorityPayload {
        accion: accion.clone(),
        user_id: Some(target.id),
        username: None,
        nombre: None,
        cargo: None,
    };
    insert_request(
        conn,
        "authority",
        &accion,
        false,
        actor,
        Some(target.id),
        Some(target.username.clone()),
        target.nombre.clone(),
        &payload,
        &common,
        evidence.as_ref(),
    )
}

/// Crea una solicitud de rescate local de autoridades (break-glass). Solo el
/// director del anfitrión y con cero o una autoridad activada.
pub fn create_rescue_request(
    conn: &Connection,
    actor: &UserInfo,
    local_origin: bool,
    req: &ManageAuthorityRequest,
) -> AppResult<SignRequestSummary> {
    if !local_origin {
        return Err(AppError::Forbidden(
            "El rescate de autoridades solo puede solicitarse en el equipo anfitrión.".into(),
        ));
    }
    let target = resolve_rescue_target(conn, actor, req)?;
    let (target_user_id, target_username, target_nombre) = match &target {
        crate::authority::RescueTarget::Existing { id } => {
            let u = get_user(conn, *id)?;
            (Some(*id), Some(u.username), u.nombre)
        }
        crate::authority::RescueTarget::Create { username, nombre, .. } => {
            (None, Some(username.clone()), nombre.clone())
        }
    };
    let common = clean_common_payload(&req.common)?;
    let evidence = normalize_evidence(req.common.evidence_base64.as_deref())?;
    let payload = AuthorityPayload {
        accion: "rescate".into(),
        user_id: req.user_id,
        username: req.username.as_deref().map(|s| s.trim().to_lowercase()),
        nombre: req.nombre.as_deref().map(|s| s.trim().to_string()),
        cargo: req.cargo.as_deref().map(|s| s.trim().to_string()),
    };
    insert_request(
        conn,
        "rescue",
        "rescate",
        true,
        actor,
        target_user_id,
        target_username,
        target_nombre,
        &payload,
        &common,
        evidence.as_ref(),
    )
}

/// Lista las solicitudes creadas por el actor (o pendientes de ejecución).
pub fn list_my_requests(conn: &Connection, actor: &UserInfo) -> AppResult<Vec<SignRequestSummary>> {
    expire_stale_requests(conn)?;
    let mut stmt = conn.prepare(&format!(
        "SELECT {REQUEST_COLS} FROM authority_sign_requests
         WHERE actor_user_id = ?1 ORDER BY id DESC LIMIT 60"
    ))?;
    let rows = stmt.query_map(params![actor.id], map_row)?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        out.push(summary_from_row(conn, &row)?);
    }
    Ok(out)
}

/// Lista las solicitudes pendientes que el testigo puede firmar desde su sesión.
pub fn list_pending_for_witness(
    conn: &Connection,
    witness: &UserInfo,
) -> AppResult<Vec<SignRequestSummary>> {
    let current = get_user(conn, witness.id)?;
    ensure_account_usable(&current)?;
    if current.must_change_password {
        return Err(AppError::PasswordChangeRequired);
    }
    if !matches!(current.rol.as_str(), ROL_DOCENTE | ROL_SECRETARIA | ROL_SUBDIRECTOR) {
        return Err(AppError::Forbidden(
            "Solo docencia, secretaría o subdirección pueden firmar como testigos.".into(),
        ));
    }
    expire_stale_requests(conn)?;
    let now = now_iso();
    let mut stmt = conn.prepare(&format!(
        "SELECT {REQUEST_COLS} FROM authority_sign_requests r
         WHERE r.status = ?1 AND r.expires_at > ?2
           AND (r.actor_user_id IS NULL OR r.actor_user_id <> ?3)
           AND (r.target_user_id IS NULL OR r.target_user_id <> ?3)
           AND NOT EXISTS (
             SELECT 1 FROM authority_sign_signatures s
             WHERE s.request_id = r.id AND s.user_id = ?3
           )
         ORDER BY r.id ASC LIMIT 30"
    ))?;
    let rows = stmt.query_map(params![REQUEST_STATUS_PENDIENTE, now, current.id], map_row)?;
    let mut out = Vec::new();
    for row in rows {
        let row = row?;
        out.push(summary_from_row(conn, &row)?);
    }
    Ok(out)
}

fn clean_rejection_reason(raw: &str) -> AppResult<String> {
    let t = raw.trim();
    if t.chars().count() > 300 {
        return Err(AppError::BadRequest("El motivo de rechazo excede 300 caracteres.".into()));
    }
    if t.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return Err(AppError::BadRequest("El motivo de rechazo contiene caracteres no permitidos.".into()));
    }
    Ok(t.to_string())
}

/// Firma o rechaza una solicitud desde la sesión y contraseña del propio testigo.
pub fn sign_request(
    conn: &Connection,
    witness: &UserInfo,
    request_id: i64,
    password: &str,
    approve: bool,
    reason: &str,
) -> AppResult<SignRequestSignOutcome> {
    if password.is_empty() || password.len() > 256 {
        return Err(AppError::BadRequest("Escribe tu contraseña para firmar.".into()));
    }
    let current = get_user(conn, witness.id)?;
    ensure_account_usable(&current)?;
    if current.must_change_password {
        return Err(AppError::PasswordChangeRequired);
    }
    if !matches!(current.rol.as_str(), ROL_DOCENTE | ROL_SECRETARIA | ROL_SUBDIRECTOR) {
        return Err(AppError::Forbidden(
            "Solo docencia, secretaría o subdirección pueden firmar como testigos.".into(),
        ));
    }
    let hash: String = conn.query_row("SELECT password_hash FROM users WHERE id = ?1", params![current.id], |r| r.get(0))?;
    if !verify_password(password, &hash) {
        return Err(AppError::BadRequest("Contraseña incorrecta. No se registró tu firma.".into()));
    }
    expire_stale_requests(conn)?;
    let reason_clean = clean_rejection_reason(reason).unwrap_or_default();
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    let row = get_request_row(&tx, request_id)?;
    if row.status != REQUEST_STATUS_PENDIENTE {
        return Err(AppError::BadRequest(match row.status.as_str() {
            REQUEST_STATUS_FIRMADA => "La solicitud ya tiene las dos firmas requeridas.".into(),
            REQUEST_STATUS_EJECUTADA => "La solicitud ya fue ejecutada.".into(),
            REQUEST_STATUS_EXPIRADA => "La solicitud expiró; pide al actor crear una nueva.".into(),
            REQUEST_STATUS_RECHAZADA => "La solicitud fue rechazada por un testigo.".into(),
            REQUEST_STATUS_CANCELADA => "La solicitud fue cancelada por quien la creó.".into(),
            _ => "La solicitud ya no está pendiente de firmas.".into(),
        }));
    }
    if row.actor_user_id == Some(current.id) || row.target_user_id == Some(current.id) {
        return Err(AppError::Forbidden(
            "No puedes firmar como testigo un acto del que eres actor o persona designada.".into(),
        ));
    }
    let existing: i64 = tx.query_row(
        "SELECT count(*) FROM authority_sign_signatures WHERE request_id = ?1 AND user_id = ?2",
        params![request_id, current.id],
        |r| r.get(0),
    )?;
    if existing > 0 {
        return Err(AppError::BadRequest("Ya registraste tu firma o rechazo en esta solicitud.".into()));
    }
    let now = now_iso();
    let decision = if approve { "firmada" } else { "rechazada" };
    tx.execute(
        "INSERT INTO authority_sign_signatures(request_id, user_id, username, rol, decision, reason, signed_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![request_id, current.id, current.username, current.rol, decision, reason_clean, now],
    )?;
    if !approve {
        tx.execute(
            "UPDATE authority_sign_requests SET status = ?1, resolved_at = ?2, evidence_blob = NULL, error_message = ?3
             WHERE id = ?4 AND status = ?5",
            params![
                REQUEST_STATUS_RECHAZADA,
                now,
                format!("Rechazada por @{}: {}", current.username, reason_clean),
                request_id,
                REQUEST_STATUS_PENDIENTE
            ],
        )?;
        let _ = audit(
            &tx,
            Some(current.id),
            &current.username,
            &current.rol,
            "solicitud_acto_rechazada",
            Some("solicitud_acto"),
            Some(&request_id.to_string()),
            &format!("testigo={}; motivo={}", current.username, reason_clean),
        );
        tx.commit()?;
        return Ok(SignRequestSignOutcome {
            ok: true,
            status: REQUEST_STATUS_RECHAZADA.into(),
            mensaje: "Rechazo registrado. La solicitud no podrá ejecutarse; el actor deberá crear una nueva.".into(),
            firmas_restantes: 0,
        });
    }
    let firmadas: i64 = tx.query_row(
        "SELECT count(*) FROM authority_sign_signatures WHERE request_id = ?1 AND decision = 'firmada'",
        params![request_id],
        |r| r.get(0),
    )?;
    if firmadas > 2 {
        return Err(AppError::Conflict("La solicitud ya tiene dos firmas; no se admiten más.".into()));
    }
    let new_status = if firmadas == 2 {
        tx.execute(
            "UPDATE authority_sign_requests SET status = ?1, error_message = '' WHERE id = ?2 AND status = ?3",
            params![REQUEST_STATUS_FIRMADA, request_id, REQUEST_STATUS_PENDIENTE],
        )?;
        REQUEST_STATUS_FIRMADA
    } else {
        REQUEST_STATUS_PENDIENTE
    };
    let _ = audit(
        &tx,
        Some(current.id),
        &current.username,
        &current.rol,
        "solicitud_acto_firmada",
        Some("solicitud_acto"),
        Some(&request_id.to_string()),
        &format!("testigo={}; rol={}; firmas={firmadas}", current.username, current.rol),
    );
    tx.commit()?;
    let restantes = (2 - firmadas).max(0);
    Ok(SignRequestSignOutcome {
        ok: true,
        status: new_status.into(),
        mensaje: if restantes == 0 {
            "Firma registrada. La solicitud ya tiene dos testigos y el actor puede ejecutarla.".into()
        } else {
            format!("Firma registrada. Falta {restantes} firma de testigo.")
        },
        firmas_restantes: restantes,
    })
}

pub fn cancel_request(conn: &Connection, actor: &UserInfo, request_id: i64) -> AppResult<()> {
    let row = get_request_row(conn, request_id)?;
    if row.actor_user_id != Some(actor.id) {
        return Err(AppError::Forbidden("Solo quien creó la solicitud puede cancelarla.".into()));
    }
    if !matches!(row.status.as_str(), REQUEST_STATUS_PENDIENTE | REQUEST_STATUS_FIRMADA) {
        return Err(AppError::BadRequest("La solicitud ya no se puede cancelar.".into()));
    }
    let now = now_iso();
    conn.execute(
        "UPDATE authority_sign_requests SET status = ?1, resolved_at = ?2, evidence_blob = NULL
         WHERE id = ?3 AND status IN (?4, ?5)",
        params![
            REQUEST_STATUS_CANCELADA,
            now,
            request_id,
            REQUEST_STATUS_PENDIENTE,
            REQUEST_STATUS_FIRMADA
        ],
    )?;
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "solicitud_acto_cancelada",
        Some("solicitud_acto"),
        Some(&request_id.to_string()),
        "Cancelada por quien la creó",
    );
    Ok(())
}

fn load_request_evidence(conn: &Connection, request_id: i64) -> AppResult<Option<EvidenceData>> {
    let row: Option<(Option<String>, Option<Vec<u8>>, String)> = conn
        .query_row(
            "SELECT evidence_mime, evidence_blob, evidence_sha256 FROM authority_sign_requests WHERE id = ?1",
            params![request_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(match row {
        Some((Some(mime), Some(blob), sha256)) => Some(EvidenceData { blob, mime, sha256 }),
        _ => None,
    })
}

/// Devuelve la evidencia de una solicitud al actor o a un testigo elegible.
pub fn get_request_evidence(
    conn: &Connection,
    actor: &UserInfo,
    request_id: i64,
) -> AppResult<AuthorityEvidence> {
    expire_stale_requests(conn)?;
    let row = get_request_row(conn, request_id)?;
    let es_actor = row.actor_user_id == Some(actor.id);
    let es_testigo = matches!(actor.rol.as_str(), ROL_DOCENTE | ROL_SECRETARIA | ROL_SUBDIRECTOR)
        && row.actor_user_id != Some(actor.id)
        && row.target_user_id != Some(actor.id);
    if !es_actor && !es_testigo {
        return Err(AppError::Forbidden("No tienes acceso a la evidencia de esta solicitud.".into()));
    }
    if !matches!(row.status.as_str(), REQUEST_STATUS_PENDIENTE | REQUEST_STATUS_FIRMADA) {
        return Err(AppError::NotFound("La evidencia de la solicitud ya no está disponible.".into()));
    }
    let ev = load_request_evidence(conn, request_id)?
        .ok_or_else(|| AppError::NotFound("Esta solicitud no tiene evidencia adjunta.".into()))?;
    Ok(AuthorityEvidence {
        id: request_id,
        mime: ev.mime,
        sha256: ev.sha256,
        base64: b64e(&ev.blob),
    })
}

fn validate_signature_witness(
    conn: &Connection,
    sig: &(i64, Option<i64>, String, String, String, String),
    actor: &UserInfo,
    target_user_id: Option<i64>,
    seen: &mut Vec<i64>,
) -> AppResult<ResolvedWitness> {
    let user_id = sig.1.ok_or_else(|| AppError::BadRequest("Una firma de testigo ya no tiene cuenta válida.".into()))?;
    let user = get_user(conn, user_id)?;
    ensure_account_usable(&user)?;
    if user.must_change_password {
        return Err(AppError::BadRequest(format!(
            "El testigo @{} debe cambiar su contraseña inicial antes de que el acto pueda ejecutarse.",
            user.username
        )));
    }
    if !matches!(user.rol.as_str(), ROL_DOCENTE | ROL_SECRETARIA | ROL_SUBDIRECTOR) {
        return Err(AppError::BadRequest(format!(
            "El testigo @{} ya no tiene un rol elegible para firmar.",
            user.username
        )));
    }
    if user.rol != sig.3 {
        return Err(AppError::BadRequest(format!(
            "El rol del testigo @{} cambió después de firmar; se requiere una nueva firma.",
            user.username
        )));
    }
    if user.id == actor.id || target_user_id == Some(user.id) {
        return Err(AppError::BadRequest(
            "Un testigo ya no puede ser actor ni persona designada del acto.".into(),
        ));
    }
    if seen.contains(&user.id) {
        return Err(AppError::BadRequest("Las dos firmas deben ser de testigos distintos.".into()));
    }
    seen.push(user.id);
    Ok(ResolvedWitness {
        id: user.id,
        username: user.username,
        rol: user.rol,
        signed_at: sig.5.clone(),
    })
}

/// Ejecuta la solicitud cuando ya cuenta con dos firmas válidas. Solo el actor
/// que la creó puede ejecutarla; los secretos resultantes se devuelven una vez.
pub fn execute_request(
    conn: &Connection,
    data_dir: &std::path::Path,
    actor: &UserInfo,
    request_id: i64,
    dek: &Dek,
) -> AppResult<SignRequestExecution> {
    let current_actor = get_user(conn, actor.id)?;
    ensure_account_usable(&current_actor)?;
    if current_actor.must_change_password {
        return Err(AppError::PasswordChangeRequired);
    }
    expire_stale_requests(conn)?;
    let row = get_request_row(conn, request_id)?;
    if row.actor_user_id != Some(current_actor.id) {
        return Err(AppError::Forbidden("Solo quien creó la solicitud puede ejecutar el acto.".into()));
    }
    if row.actor_rol != current_actor.rol {
        return Err(AppError::Forbidden(
            "El rol de quien creó la solicitud cambió; la solicitud ya no puede ejecutarse.".into(),
        ));
    }
    if row.status != REQUEST_STATUS_FIRMADA {
        return Err(AppError::BadRequest(match row.status.as_str() {
            REQUEST_STATUS_PENDIENTE => "La solicitud aún no tiene las dos firmas de testigos.".into(),
            REQUEST_STATUS_EJECUTADA => "La solicitud ya fue ejecutada.".into(),
            REQUEST_STATUS_EXPIRADA => "La solicitud expiró; crea una nueva.".into(),
            REQUEST_STATUS_RECHAZADA => "La solicitud fue rechazada por un testigo.".into(),
            REQUEST_STATUS_CANCELADA => "La solicitud fue cancelada.".into(),
            _ => "La solicitud no está lista para ejecutarse.".into(),
        }));
    }
    match row.kind.as_str() {
        "director" => {
            if !matches!(current_actor.rol.as_str(), ROL_AUTORIDAD | ROL_DIRECTOR) {
                return Err(AppError::Forbidden("El actor ya no puede realizar actos de dirección.".into()));
            }
        }
        "authority" => {
            if current_actor.rol != ROL_AUTORIDAD {
                return Err(AppError::Forbidden("Solo una cuenta de autoridad puede ejecutar este acto.".into()));
            }
        }
        "rescue" => {
            if current_actor.rol != ROL_DIRECTOR || !row.local_origin {
                return Err(AppError::Forbidden("El rescate local solo puede ejecutarlo la dirección desde el anfitrión.".into()));
            }
        }
        _ => return Err(AppError::Internal("Tipo de solicitud de acto desconocido.".into())),
    }

    // Firmas vigentes: exactamente dos firmas afirmativas de cuentas válidas.
    let mut stmt = conn.prepare(
        "SELECT id, user_id, username, rol, decision, signed_at
         FROM authority_sign_signatures WHERE request_id = ?1 AND decision = 'firmada'
         ORDER BY id",
    )?;
    let sigs: Vec<(i64, Option<i64>, String, String, String, String)> = stmt
        .query_map(params![request_id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if sigs.len() != 2 {
        return Err(AppError::BadRequest("La solicitud requiere exactamente dos firmas de testigos.".into()));
    }
    let mut seen = Vec::new();
    let w1 = validate_signature_witness(conn, &sigs[0], &current_actor, row.target_user_id, &mut seen)?;
    let w2 = validate_signature_witness(conn, &sigs[1], &current_actor, row.target_user_id, &mut seen)?;
    let common = row.common()?;
    let evidence = load_request_evidence(conn, request_id)?;

    // Marca atómica para evitar doble ejecución concurrente.
    let claimed = conn.execute(
        "UPDATE authority_sign_requests SET status = ?1, error_message = '' WHERE id = ?2 AND status = ?3",
        params![REQUEST_STATUS_EJECUTANDO, request_id, REQUEST_STATUS_FIRMADA],
    )?;
    if claimed != 1 {
        return Err(AppError::Conflict("La solicitud ya está siendo ejecutada o cambió de estado.".into()));
    }

    let outcome: AppResult<SignRequestExecution> = (|| match row.kind.as_str() {
        "director" => {
            let payload: DirectorPayload = serde_json::from_str(&row.payload_json)
                .map_err(|e| AppError::Internal(format!("Solicitud de dirección inválida: {e}")))?;
            let (accion, target) = resolve_director_action(
                conn,
                &current_actor,
                &payload.accion,
                payload.user_id,
                payload.username.as_deref(),
                payload.nombre.as_deref(),
            )?;
            if target.existing_id() != row.target_user_id {
                return Err(AppError::BadRequest(
                    "La persona designada cambió desde que se creó la solicitud; crea una nueva.".into(),
                ));
            }
            let res = execute_director_assignment(
                conn,
                data_dir,
                &current_actor,
                &accion,
                &target,
                &common,
                evidence.as_ref(),
                &w1,
                &w2,
                dek,
            )?;
            Ok(SignRequestExecution::Director(res))
        }
        "authority" => {
            let payload: AuthorityPayload = serde_json::from_str(&row.payload_json)
                .map_err(|e| AppError::Internal(format!("Solicitud de autoridad inválida: {e}")))?;
            let req = ManageAuthorityRequest {
                accion: payload.accion.clone(),
                user_id: payload.user_id,
                username: payload.username,
                nombre: payload.nombre,
                cargo: payload.cargo,
                common: Default::default(),
            };
            let res = execute_authority_management(
                conn,
                &current_actor,
                &payload.accion,
                &req,
                &common,
                evidence.as_ref(),
                &w1,
                &w2,
                false,
            )?;
            Ok(SignRequestExecution::Authority(res))
        }
        "rescue" => {
            let payload: AuthorityPayload = serde_json::from_str(&row.payload_json)
                .map_err(|e| AppError::Internal(format!("Solicitud de rescate inválida: {e}")))?;
            let req = ManageAuthorityRequest {
                accion: "rescate".into(),
                user_id: payload.user_id,
                username: payload.username,
                nombre: payload.nombre,
                cargo: payload.cargo,
                common: Default::default(),
            };
            let res = execute_rescue_authority(
                conn,
                &current_actor,
                &req,
                &common,
                evidence.as_ref(),
                &w1,
                &w2,
                true,
            )?;
            Ok(SignRequestExecution::Authority(res))
        }
        _ => Err(AppError::Internal("Tipo de solicitud de acto desconocido.".into())),
    })();

    match outcome {
        Ok(execution) => {
            let now = now_iso();
            let result_summary = match &execution {
                SignRequestExecution::Director(r) => json!({
                    "act_id": r.act_id,
                    "director_user_id": r.director_user_id,
                    "director_username": r.director_username,
                    "director_nombre": r.director_nombre,
                    "inhabilitados": r.inhabilitados,
                }),
                SignRequestExecution::Authority(r) => json!({
                    "act_id": r.act_id,
                    "user_id": r.user_id,
                    "username": r.username,
                }),
            };
            let _ = conn.execute(
                "UPDATE authority_sign_requests
                 SET status = ?1, resolved_at = ?2, evidence_blob = NULL, result_json = ?3, error_message = ''
                 WHERE id = ?4",
                params![
                    REQUEST_STATUS_EJECUTADA,
                    now,
                    serde_json::to_string(&result_summary)?,
                    request_id
                ],
            );
            let _ = audit(
                conn,
                Some(current_actor.id),
                &current_actor.username,
                &current_actor.rol,
                "solicitud_acto_ejecutada",
                Some("solicitud_acto"),
                Some(&request_id.to_string()),
                &format!(
                    "tipo={}; accion={}; testigos={} y {}",
                    row.kind, row.action, w1.username, w2.username
                ),
            );
            Ok(execution)
        }
        Err(e) => {
            let _ = conn.execute(
                "UPDATE authority_sign_requests SET status = ?1, error_message = ?2 WHERE id = ?3 AND status = ?4",
                params![
                    REQUEST_STATUS_FIRMADA,
                    e.to_string().chars().take(500).collect::<String>(),
                    request_id,
                    REQUEST_STATUS_EJECUTANDO
                ],
            );
            Err(e)
        }
    }
}
