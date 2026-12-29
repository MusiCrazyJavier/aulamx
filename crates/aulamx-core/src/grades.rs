// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection};

use crate::attendance::active_students_basic;
use crate::catalog::{limites_numericos, NIVELES_LOGRO};
use crate::classrooms::{get_classroom, get_items, require_manage_classroom};
use crate::db::{audit, now_iso, ROL_DIRECTOR, ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::models::{
    GradeCell, GradeLimits, GradeRowInput, GradesResponse, GradesSaveRequest, StudentGrades, UserInfo,
};
use crate::students::list_students;

fn require_grades_access(actor: &UserInfo, classroom: &crate::models::Classroom) -> AppResult<()> {
    if actor.rol == ROL_SECRETARIA {
        return Err(AppError::Forbidden("Secretaría no tiene acceso a calificaciones.".into()));
    }
    if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        return Err(AppError::Forbidden("Sin permiso para consultar calificaciones.".into()));
    }
    require_manage_classroom(actor, classroom)
}

fn validate_periodo(periodo: i64) -> AppResult<()> {
    if !(1..=3).contains(&periodo) {
        return Err(AppError::BadRequest("El periodo debe ser 1, 2 o 3.".into()));
    }
    Ok(())
}

pub fn get_grades(conn: &Connection, actor: &UserInfo, classroom_id: i64, periodo: i64) -> AppResult<GradesResponse> {
    validate_periodo(periodo)?;
    let classroom = get_classroom(conn, classroom_id)?;
    require_grades_access(actor, &classroom)?;
    let items = get_items(conn, classroom_id)?;
    let periodos = crate::db::get_periods(conn)?;
    let students = list_students(conn, actor, classroom_id, false)?;

    let mut existing: HashMap<(i64, i64), (Option<i64>, Option<String>, String)> = HashMap::new();
    {
        let mut stmt = conn.prepare(
            "SELECT student_id, item_id, calificacion, nivel, observacion FROM grades
             WHERE classroom_id = ?1 AND periodo = ?2",
        )?;
        let rows = stmt.query_map(params![classroom_id, periodo], |r| {
            Ok(((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?), (r.get(2)?, r.get(3)?, r.get(4)?)))
        })?;
        for row in rows {
            let (k, v) = row?;
            existing.insert(k, v);
        }
    }

    let es_cualitativo = classroom.eval_mode == "cualitativa";
    let mut estudiantes = Vec::with_capacity(students.len());
    for student in students {
        let mut celdas = Vec::with_capacity(items.len());
        for item in &items {
            let cell = existing.get(&(student.id, item.id));
            celdas.push(GradeCell {
                item_id: item.id,
                calificacion: cell.and_then(|c| c.0),
                nivel: cell.and_then(|c| c.1.clone()),
                observacion: cell.map(|c| c.2.clone()).unwrap_or_default(),
            });
        }
        estudiantes.push(StudentGrades { student, celdas });
    }
    let limites = limites_numericos(&classroom.nivel, classroom.grado, &classroom.eval_mode).map(|(min, max)| GradeLimits { min, max });
    Ok(GradesResponse {
        classroom,
        items,
        periodos,
        estudiantes,
        limites,
        es_cualitativo,
    })
}

fn level_valid(nivel: &str) -> bool {
    NIVELES_LOGRO.iter().any(|(k, _)| *k == nivel)
}

pub fn save_grades(conn: &Connection, actor: &UserInfo, classroom_id: i64, req: &GradesSaveRequest) -> AppResult<GradesResponse> {
    if req.filas.len() > 10_000 {
        return Err(AppError::BadRequest("Demasiadas filas de calificaciones en una sola solicitud.".into()));
    }
    validate_periodo(req.periodo)?;
    let classroom = get_classroom(conn, classroom_id)?;
    require_grades_access(actor, &classroom)?;
    if !classroom.activo {
        return Err(AppError::BadRequest("El grupo está inactivo.".into()));
    }
    let items = get_items(conn, classroom_id)?;
    let item_map: HashMap<i64, &crate::models::Item> = items.iter().map(|i| (i.id, i)).collect();
    let active_ids: HashSet<i64> = active_students_basic(conn, classroom_id)?.into_iter().map(|s| s.0).collect();
    let es_cualitativo = classroom.eval_mode == "cualitativa";
    let limits = limites_numericos(&classroom.nivel, classroom.grado, &classroom.eval_mode);

    enum Op {
        Delete,
        Upsert { cal: Option<i64>, nivel: Option<String>, obs: String },
    }
    let mut ops: Vec<(i64, i64, Op)> = Vec::new();
    for row in &req.filas {
        let _ = row;
    }
    let mut saved_count = 0usize;
    for GradeRowInput { student_id, item_id, calificacion, nivel, observacion } in &req.filas {
        if !active_ids.contains(student_id) {
            return Err(AppError::BadRequest(format!("El alumno {student_id} no está activo en este grupo.")));
        }
        if !item_map.contains_key(item_id) {
            return Err(AppError::BadRequest(format!("El rubro {item_id} no pertenece a este grupo.")));
        }
        let obs = observacion.as_deref().unwrap_or("").trim().to_string();
        if obs.chars().count() > 2000 {
            return Err(AppError::BadRequest("La observación excede 2000 caracteres.".into()));
        }
        let nivel_clean = nivel.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| s.to_string());
        let (cal, niv) = if es_cualitativo {
            if calificacion.is_some() {
                return Err(AppError::BadRequest("Un grupo cualitativo no admite calificaciones numéricas.".into()));
            }
            if let Some(n) = &nivel_clean {
                if !level_valid(n) {
                    return Err(AppError::BadRequest(format!("Nivel de logro inválido: {n}")));
                }
            }
            (None, nivel_clean)
        } else {
            if nivel_clean.is_some() {
                return Err(AppError::BadRequest("Un grupo numérico no admite niveles cualitativos.".into()));
            }
            if let Some(c) = calificacion {
                let (min, max) = limits.unwrap_or((5, 10));
                if *c < min || *c > max {
                    return Err(AppError::BadRequest(format!(
                        "Calificación fuera de escala: {c}. Para este grado la escala es de {min} a {max}."
                    )));
                }
            }
            (*calificacion, None)
        };
        if cal.is_none() && niv.is_none() && obs.is_empty() {
            ops.push((*student_id, *item_id, Op::Delete));
        } else {
            saved_count += 1;
            ops.push((*student_id, *item_id, Op::Upsert { cal, nivel: niv, obs }));
        }
    }

    let tx = conn.unchecked_transaction()?;
    for (student_id, item_id, op) in &ops {
        match op {
            Op::Delete => {
                tx.execute(
                    "DELETE FROM grades WHERE student_id = ?1 AND item_id = ?2 AND periodo = ?3",
                    params![student_id, item_id, req.periodo],
                )?;
            }
            Op::Upsert { cal, nivel, obs } => {
                tx.execute(
                    "INSERT INTO grades(student_id, classroom_id, item_id, periodo, calificacion, nivel, observacion, actualizado_por, actualizado_en)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                     ON CONFLICT(student_id, item_id, periodo) DO UPDATE SET
                       calificacion = excluded.calificacion, nivel = excluded.nivel,
                       observacion = excluded.observacion, actualizado_por = excluded.actualizado_por,
                       actualizado_en = excluded.actualizado_en",
                    params![student_id, classroom_id, item_id, req.periodo, cal, nivel, obs, actor.id, now_iso()],
                )?;
            }
        }
    }
    tx.commit()?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "calificaciones_guardadas",
        Some("grupo"),
        Some(&classroom_id.to_string()),
        &format!("periodo={}; celdas_con_valor={saved_count}", req.periodo),
    )?;
    get_grades(conn, actor, classroom_id, req.periodo)
}
