// SPDX-License-Identifier: GPL-3.0-or-later
//! Coberturas temporales de grupo (suplencias).
//!
//! El grupo conserva su docente oficial en `classrooms.teacher_id`. Una
//! cobertura activa por fecha permite a otro docente —o a personal de
//! dirección, o a un maestro de otro plantel registrado como docente— ver y
//! capturar asistencia, calificaciones, observaciones, PCA y reportes del
//! grupo, sin mezclar sus grupos oficiales ni mover alumnos. Al terminar la
//! vigencia el acceso desaparece; dirección puede finalizarla antes o
//! convertirla en asignación permanente.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::classrooms::{get_classroom, require_academic_lead};
use crate::db::{audit, get_school, now_iso, today_local, validate_date, ROL_DIRECTOR, ROL_DOCENTE, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::models::{Classroom, UserInfo};
use crate::users::{ensure_account_usable, get_user};

pub const COVERAGE_ESTADO_ACTIVA: &str = "activa";
pub const COVERAGE_ESTADO_PROGRAMADA: &str = "programada";
pub const COVERAGE_ESTADO_VENCIDA: &str = "vencida";
pub const COVERAGE_ESTADO_FINALIZADA: &str = "finalizada";
pub const COVERAGE_ESTADO_CONVERTIDA: &str = "convertida";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoverageRow {
    pub id: i64,
    pub classroom_id: i64,
    pub official_teacher_id: Option<i64>,
    pub official_teacher_name: Option<String>,
    pub substitute_user_id: i64,
    pub substitute_username: String,
    pub substitute_nombre: String,
    pub substitute_rol: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub motivo: String,
    pub created_by_username: String,
    pub created_at: String,
    pub ended_at: Option<String>,
    pub ended_by_username: Option<String>,
    pub end_reason: String,
    pub converted_permanent: bool,
    pub estado: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateCoverageRequest {
    pub substitute_user_id: i64,
    pub start_date: String,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub motivo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EndCoverageRequest {
    #[serde(default)]
    pub motivo: String,
}

const COVERAGE_SELECT: &str = "SELECT cv.id, cv.classroom_id, cv.official_teacher_id, uo.nombre,
    cv.substitute_user_id, us.username, us.nombre, us.rol, cv.start_date, cv.end_date, cv.motivo,
    cv.created_by_username, cv.created_at, cv.ended_at, cv.ended_by_username, cv.end_reason,
    cv.converted_permanent
    FROM classroom_coverages cv
    LEFT JOIN users uo ON uo.id = cv.official_teacher_id
    LEFT JOIN users us ON us.id = cv.substitute_user_id";

fn clean_motivo(raw: &str, max: usize) -> AppResult<String> {
    let t = raw.trim();
    if t.chars().count() > max {
        return Err(AppError::BadRequest(format!("El motivo excede {max} caracteres.")));
    }
    if t.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t')) {
        return Err(AppError::BadRequest("El motivo contiene caracteres de control no permitidos.".into()));
    }
    Ok(t.to_string())
}

fn state_for(converted: bool, ended_at: &Option<String>, start: &str, end: &Option<String>, today: &str) -> String {
    if converted {
        return COVERAGE_ESTADO_CONVERTIDA.into();
    }
    if ended_at.is_some() {
        return COVERAGE_ESTADO_FINALIZADA.into();
    }
    if end.as_deref().map(|e| e < today).unwrap_or(false) {
        return COVERAGE_ESTADO_VENCIDA.into();
    }
    if start > today {
        return COVERAGE_ESTADO_PROGRAMADA.into();
    }
    COVERAGE_ESTADO_ACTIVA.into()
}

fn map_coverage(r: &rusqlite::Row<'_>, today: &str) -> rusqlite::Result<CoverageRow> {
    let converted: bool = r.get::<_, i64>(16)? != 0;
    let ended_at: Option<String> = r.get(13)?;
    let start: String = r.get(8)?;
    let end: Option<String> = r.get(9)?;
    Ok(CoverageRow {
        id: r.get(0)?,
        classroom_id: r.get(1)?,
        official_teacher_id: r.get(2)?,
        official_teacher_name: r.get(3)?,
        substitute_user_id: r.get(4)?,
        substitute_username: r.get(5)?,
        substitute_nombre: r.get(6)?,
        substitute_rol: r.get(7)?,
        start_date: start.clone(),
        end_date: end.clone(),
        motivo: r.get(10)?,
        created_by_username: r.get(11)?,
        created_at: r.get(12)?,
        ended_at: ended_at.clone(),
        ended_by_username: r.get(14)?,
        end_reason: r.get(15)?,
        converted_permanent: converted,
        estado: state_for(converted, &ended_at, &start, &end, today),
    })
}

fn get_coverage_row(conn: &Connection, id: i64) -> AppResult<CoverageRow> {
    let today = today_local();
    conn.query_row(
        &format!("{COVERAGE_SELECT} WHERE cv.id = ?1"),
        params![id],
        |r| map_coverage(r, &today),
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Cobertura temporal no encontrada.".into()))
}

fn can_view_coverages(conn: &Connection, actor: &UserInfo, classroom_id: i64, official_teacher_id: Option<i64>) -> AppResult<bool> {
    if matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR) {
        return Ok(true);
    }
    if actor.rol != ROL_DOCENTE {
        return Ok(false);
    }
    if official_teacher_id == Some(actor.id) {
        return Ok(true);
    }
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM classroom_coverages WHERE classroom_id = ?1 AND substitute_user_id = ?2",
        params![classroom_id, actor.id],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// Lista el historial de coberturas de un grupo. Dirección/subdirección ven
/// cualquiera; un docente solo los grupos de los que es titular o donde tiene
/// alguna cobertura.
pub fn list_classroom_coverages(conn: &Connection, actor: &UserInfo, classroom_id: i64) -> AppResult<Vec<CoverageRow>> {
    let classroom = get_classroom(conn, classroom_id)?;
    if !can_view_coverages(conn, actor, classroom_id, classroom.teacher_id)? {
        return Err(AppError::Forbidden("No tienes permiso para consultar las coberturas de este grupo.".into()));
    }
    let today = today_local();
    let mut stmt = conn.prepare(&format!(
        "{COVERAGE_SELECT} WHERE cv.classroom_id = ?1
         ORDER BY (cv.ended_at IS NULL) DESC,
                  CASE WHEN cv.converted_permanent = 1 THEN 1 ELSE 0 END ASC,
                  cv.start_date DESC, cv.id DESC"
    ))?;
    let rows = stmt.query_map(params![classroom_id], |r| map_coverage(r, &today))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Crea una cobertura temporal. Solo dirección/subdirección. El sustituto debe
/// ser una cuenta activa de docencia, subdirección o dirección (incluye a un
/// maestro de otro plantel dado de alta como docente en este plantel).
pub fn create_coverage(
    conn: &Connection,
    actor: &UserInfo,
    classroom_id: i64,
    req: &CreateCoverageRequest,
) -> AppResult<CoverageRow> {
    require_academic_lead(actor)?;
    let classroom = get_classroom(conn, classroom_id)?;
    if !classroom.activo {
        return Err(AppError::BadRequest("No se puede asignar cobertura a un grupo inactivo.".into()));
    }
    let school = get_school(conn)?;
    if classroom.ciclo_escolar != school.ciclo_escolar {
        return Err(AppError::BadRequest("El grupo pertenece a un ciclo escolar cerrado.".into()));
    }
    let substitute = get_user(conn, req.substitute_user_id)?;
    if !matches!(substitute.rol.as_str(), ROL_DOCENTE | ROL_SUBDIRECTOR | ROL_DIRECTOR) {
        return Err(AppError::BadRequest(
            "El sustituto debe ser una cuenta de docencia, subdirección o dirección.".into(),
        ));
    }
    if ensure_account_usable(&substitute).is_err() {
        return Err(AppError::BadRequest("La cuenta del sustituto no está activa o vigente.".into()));
    }
    if classroom.teacher_id == Some(substitute.id) {
        return Err(AppError::BadRequest(
            "El sustituto ya es el docente oficial del grupo.".into(),
        ));
    }
    let start_date = req.start_date.trim().to_string();
    validate_date(&start_date)?;
    let end_date = match req.end_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(v) => {
            validate_date(v)?;
            Some(v.to_string())
        }
        None => None,
    };
    if let Some(end) = &end_date {
        if end < &start_date {
            return Err(AppError::BadRequest("La cobertura termina antes de iniciar.".into()));
        }
    }
    let motivo = clean_motivo(&req.motivo, 500)?;
    let overlap_end = end_date.as_deref().unwrap_or("9999-12-31");
    // Una cobertura cuya fecha de fin ya pasó (aunque nadie la haya finalizado
    // formalmente) no da acceso y no debe bloquear una nueva cobertura.
    let today = today_local();
    let overlaps: i64 = conn.query_row(
        "SELECT count(*) FROM classroom_coverages
         WHERE classroom_id = ?1 AND ended_at IS NULL
           AND (end_date IS NULL OR end_date >= ?4)
           AND start_date <= ?2
           AND (end_date IS NULL OR end_date >= ?3)",
        params![classroom_id, overlap_end, start_date, today],
        |r| r.get(0),
    )?;
    if overlaps > 0 {
        return Err(AppError::Conflict(
            "Ya existe una cobertura temporal vigente o programada que se cruza con esas fechas. Finalízala antes de crear otra.".into(),
        ));
    }
    conn.execute(
        "INSERT INTO classroom_coverages(classroom_id, official_teacher_id, substitute_user_id,
           start_date, end_date, motivo, created_by, created_by_username, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            classroom_id,
            classroom.teacher_id,
            substitute.id,
            start_date,
            end_date,
            motivo,
            actor.id,
            actor.username,
            now_iso()
        ],
    )?;
    let id = conn.last_insert_rowid();
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "cobertura_creada",
        Some("grupo"),
        Some(&classroom_id.to_string()),
        &format!(
            "grupo={}; sustituto={} ({}); vigencia={}..{}; motivo={}",
            classroom.nombre,
            substitute.username,
            substitute.rol,
            start_date,
            end_date.as_deref().unwrap_or("sin límite"),
            motivo
        ),
    );
    get_coverage_row(conn, id)
}

/// Finaliza una cobertura antes de su fecha de fin (o cierra una programada).
/// Solo dirección/subdirección.
pub fn end_coverage(
    conn: &Connection,
    actor: &UserInfo,
    coverage_id: i64,
    req: &EndCoverageRequest,
) -> AppResult<CoverageRow> {
    require_academic_lead(actor)?;
    let row = get_coverage_row(conn, coverage_id)?;
    if row.converted_permanent {
        return Err(AppError::BadRequest("La cobertura ya fue convertida en asignación permanente.".into()));
    }
    if row.ended_at.is_some() {
        return Err(AppError::BadRequest("La cobertura ya fue finalizada.".into()));
    }
    let reason = {
        let cleaned = clean_motivo(&req.motivo, 300)?;
        if cleaned.is_empty() { "Finalizada por dirección".to_string() } else { cleaned }
    };
    conn.execute(
        "UPDATE classroom_coverages SET ended_at = ?1, ended_by = ?2, ended_by_username = ?3,
           end_reason = ?4 WHERE id = ?5 AND ended_at IS NULL",
        params![now_iso(), actor.id, actor.username, reason, coverage_id],
    )?;
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "cobertura_finalizada",
        Some("grupo"),
        Some(&row.classroom_id.to_string()),
        &format!(
            "cobertura={}; sustituto={}; motivo={}",
            coverage_id, row.substitute_username, reason
        ),
    );
    get_coverage_row(conn, coverage_id)
}

/// Convierte una cobertura activa en la asignación oficial del grupo
/// (`classrooms.teacher_id = sustituto`). Finaliza las demás coberturas
/// abiertas del grupo. Solo dirección/subdirección.
pub fn make_coverage_permanent(
    conn: &Connection,
    actor: &UserInfo,
    coverage_id: i64,
) -> AppResult<(CoverageRow, Classroom)> {
    require_academic_lead(actor)?;
    let row = get_coverage_row(conn, coverage_id)?;
    if row.converted_permanent {
        return Err(AppError::BadRequest("La cobertura ya es permanente.".into()));
    }
    if row.ended_at.is_some() {
        return Err(AppError::BadRequest("La cobertura ya fue finalizada; no puede hacerse permanente.".into()));
    }
    let today = today_local();
    if row.start_date > today {
        return Err(AppError::BadRequest("La cobertura aún no inicia; no puede hacerse permanente todavía.".into()));
    }
    if row.end_date.as_deref().map(|e| e < today.as_str()).unwrap_or(false) {
        return Err(AppError::BadRequest("La cobertura ya venció; crea una nueva si deseas asignar el grupo.".into()));
    }
    let classroom = get_classroom(conn, row.classroom_id)?;
    let substitute = get_user(conn, row.substitute_user_id)?;
    if !matches!(substitute.rol.as_str(), ROL_DOCENTE | ROL_SUBDIRECTOR | ROL_DIRECTOR) {
        return Err(AppError::BadRequest(
            "La cuenta del sustituto ya no tiene un rol académico válido para ser docente oficial.".into(),
        ));
    }
    if ensure_account_usable(&substitute).is_err() {
        return Err(AppError::BadRequest("La cuenta del sustituto no está activa o vigente.".into()));
    }
    let school = get_school(conn)?;
    if classroom.ciclo_escolar != school.ciclo_escolar {
        return Err(AppError::BadRequest("El grupo pertenece a un ciclo escolar cerrado.".into()));
    }
    let now = now_iso();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE classrooms SET teacher_id = ?1 WHERE id = ?2",
        params![substitute.id, classroom.id],
    )?;
    // La cobertura convertida y cualquier otra abierta del grupo quedan cerradas.
    tx.execute(
        "UPDATE classroom_coverages
         SET ended_at = ?1, ended_by = ?2, ended_by_username = ?3,
             end_reason = 'Convertida en asignación permanente',
             converted_permanent = 1
         WHERE id = ?4",
        params![now, actor.id, actor.username, coverage_id],
    )?;
    tx.execute(
        "UPDATE classroom_coverages
         SET ended_at = ?1, ended_by = ?2, ended_by_username = ?3,
             end_reason = 'Finalizada al hacer permanente otra cobertura'
         WHERE classroom_id = ?4 AND ended_at IS NULL AND id <> ?5",
        params![now, actor.id, actor.username, classroom.id, coverage_id],
    )?;
    tx.commit()?;
    let old_teacher = classroom.teacher_id;
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "cobertura_permanente",
        Some("grupo"),
        Some(&classroom.id.to_string()),
        &format!(
            "grupo={}; docente_anterior={:?}; docente_nuevo={} ({}); cobertura={}",
            classroom.nombre, old_teacher, substitute.username, substitute.rol, coverage_id
        ),
    );
    let updated = get_classroom(conn, classroom.id)?;
    let cov = get_coverage_row(conn, coverage_id)?;
    Ok((cov, updated))
}
