// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{params, Connection, OptionalExtension};

use crate::catalog::{
    curriculum_for, default_eval_mode, es_nivel_valido, eval_mode_permitido, fase_de, grados_de,
    CurriculumItemDef,
};
use crate::db::{audit, get_school, now_iso, ROL_DIRECTOR, ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::models::{Classroom, ClassroomInput, Item, UserInfo};

pub fn require_director(actor: &UserInfo) -> AppResult<()> {
    if actor.rol == ROL_DIRECTOR {
        Ok(())
    } else {
        Err(AppError::Forbidden("Solo el director puede realizar esta acción.".into()))
    }
}

/// Dirección o subdirección: apoyo académico sin facultades de administración.
pub fn require_academic_lead(actor: &UserInfo) -> AppResult<()> {
    if matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR) {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "Solo la dirección o subdirección pueden realizar esta acción académica.".into(),
        ))
    }
}

pub fn can_view_classroom(actor: &UserInfo, c: &Classroom) -> bool {
    match actor.rol.as_str() {
        ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_SECRETARIA => true,
        ROL_DOCENTE => {
            c.teacher_id == Some(actor.id) || c.coverage_substitute_id == Some(actor.id)
        }
        _ => false,
    }
}

pub fn can_manage_classroom(actor: &UserInfo, c: &Classroom) -> bool {
    match actor.rol.as_str() {
        ROL_DIRECTOR | ROL_SUBDIRECTOR => true,
        ROL_DOCENTE => {
            c.teacher_id == Some(actor.id) || c.coverage_substitute_id == Some(actor.id)
        }
        _ => false,
    }
}

pub fn require_view_classroom(actor: &UserInfo, c: &Classroom) -> AppResult<()> {
    if can_view_classroom(actor, c) {
        Ok(())
    } else {
        Err(AppError::Forbidden("Este grupo no está asignado a tu cuenta ni tienes una cobertura activa.".into()))
    }
}

pub fn require_manage_classroom(actor: &UserInfo, c: &Classroom) -> AppResult<()> {
    if can_manage_classroom(actor, c) {
        Ok(())
    } else {
        Err(AppError::Forbidden("Solo el docente asignado, un docente con cobertura activa o la dirección pueden modificar este grupo.".into()))
    }
}

fn parse_talleres_json(raw: &str) -> Vec<String> {
    serde_json::from_str(raw).unwrap_or_default()
}

fn map_classroom(r: &rusqlite::Row<'_>) -> rusqlite::Result<Classroom> {
    let talleres_json: String = r.get(11)?;
    Ok(Classroom {
        id: r.get(0)?,
        nombre: r.get(1)?,
        nivel: r.get(2)?,
        grado: r.get(3)?,
        fase: r.get(4)?,
        eval_mode: r.get(5)?,
        teacher_id: r.get(6)?,
        teacher_name: r.get(7)?,
        activo: r.get::<_, i64>(8)? != 0,
        capacidad: r.get(9)?,
        ciclo_escolar: r.get(10)?,
        talleres: parse_talleres_json(&talleres_json),
        created_at: r.get(12)?,
        students_count: r.get(13)?,
        coverage_id: r.get(14)?,
        coverage_substitute_id: r.get(15)?,
        coverage_substitute_name: r.get(16)?,
        coverage_start: r.get(17)?,
        coverage_end: r.get(18)?,
    })
}

const CLASSROOM_SELECT: &str = "SELECT c.id, c.nombre, c.nivel, c.grado, c.fase, c.eval_mode,
    c.teacher_id, u.nombre, c.activo, c.capacidad, c.ciclo_escolar, c.talleres_json, c.created_at,
    (SELECT COUNT(*) FROM enrollments e WHERE e.classroom_id = c.id AND e.activo = 1 AND e.ciclo_escolar = c.ciclo_escolar),
    cov.id, cov.substitute_user_id, cu.nombre, cov.start_date, cov.end_date
    FROM classrooms c
    LEFT JOIN users u ON u.id = c.teacher_id
    LEFT JOIN classroom_coverages cov ON cov.id = (
      SELECT cv.id FROM classroom_coverages cv
      WHERE cv.classroom_id = c.id AND cv.ended_at IS NULL
        AND cv.start_date <= date('now','localtime')
        AND (cv.end_date IS NULL OR cv.end_date >= date('now','localtime'))
      ORDER BY cv.id DESC LIMIT 1
    )
    LEFT JOIN users cu ON cu.id = cov.substitute_user_id";

pub fn list_classrooms(conn: &Connection, actor: &UserInfo) -> AppResult<Vec<Classroom>> {
    let mut out = Vec::new();
    let sql;
    let school = get_school(conn)?;
    let current_cycle = school.ciclo_escolar;
    let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    match actor.rol.as_str() {
        ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_SECRETARIA => {
            sql = format!("{CLASSROOM_SELECT} WHERE c.ciclo_escolar = ?1 ORDER BY c.activo DESC, CASE c.nivel WHEN 'inicial' THEN 0 WHEN 'preescolar' THEN 1 WHEN 'primaria' THEN 2 WHEN 'secundaria' THEN 3 ELSE 4 END, c.grado, c.nombre");
            params_vec.push(Box::new(current_cycle));
        }
        ROL_DOCENTE => {
            sql = format!("{CLASSROOM_SELECT} WHERE (c.teacher_id = ?1 OR cov.substitute_user_id = ?1) AND c.ciclo_escolar = ?2 ORDER BY c.activo DESC, c.grado, c.nombre");
            params_vec.push(Box::new(actor.id));
            params_vec.push(Box::new(current_cycle));
        }
        _ => return Ok(out),
    }
    let mut stmt = conn.prepare(&sql)?;
    let refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();
    let rows = stmt.query_map(refs.as_slice(), map_classroom)?;
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn get_classroom(conn: &Connection, id: i64) -> AppResult<Classroom> {
    conn.query_row(
        &format!("{CLASSROOM_SELECT} WHERE c.id = ?1"),
        params![id],
        map_classroom,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Grupo no encontrado.".into()))
}

pub fn get_items(conn: &Connection, classroom_id: i64) -> AppResult<Vec<Item>> {
    let mut stmt = conn.prepare(
        "SELECT id, classroom_id, clave, nombre, campo, tipo, orden, acreditable, activo
         FROM curriculum_items WHERE classroom_id = ?1 AND activo = 1 ORDER BY orden, id",
    )?;
    let rows = stmt.query_map(params![classroom_id], |r| {
        Ok(Item {
            id: r.get(0)?,
            classroom_id: r.get(1)?,
            clave: r.get(2)?,
            nombre: r.get(3)?,
            campo: r.get(4)?,
            tipo: r.get(5)?,
            orden: r.get(6)?,
            acreditable: r.get::<_, i64>(7)? != 0,
            activo: r.get::<_, i64>(8)? != 0,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn clean_talleres(talleres: &[String]) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for t in talleres {
        let name = t.trim();
        if name.is_empty() {
            continue;
        }
        if name.chars().count() > 70 || name.chars().any(|c| c.is_control()) {
            return Err(AppError::BadRequest(
                "El nombre de un taller no puede exceder 70 caracteres ni contener controles.".into(),
            ));
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    }
    if out.len() > 12 {
        return Err(AppError::BadRequest("Máximo 12 talleres por grupo.".into()));
    }
    Ok(out)
}

fn validate_teacher(conn: &Connection, teacher_id: Option<i64>) -> AppResult<()> {
    let Some(tid) = teacher_id else { return Ok(()) };
    let user = crate::users::get_user(conn, tid)?;
    if !user.activo {
        return Err(AppError::BadRequest("El docente seleccionado está inactivo.".into()));
    }
    if !matches!(user.rol.as_str(), ROL_DOCENTE | ROL_SUBDIRECTOR | ROL_DIRECTOR) {
        return Err(AppError::BadRequest(
            "Solo un docente, subdirector(a) o el director pueden ser responsables de un grupo.".into(),
        ));
    }
    Ok(())
}

fn classroom_name_taken(conn: &Connection, nombre: &str, ciclo: &str, except_id: Option<i64>) -> AppResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM classrooms WHERE ciclo_escolar = ?1 AND lower(nombre) = lower(?2) AND (?3 IS NULL OR id <> ?3)",
        params![ciclo, nombre.trim(), except_id],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

fn existing_defs(conn: &Connection, classroom_id: i64) -> AppResult<Vec<CurriculumItemDef>> {
    Ok(get_items(conn, classroom_id)?
        .into_iter()
        .map(|i| CurriculumItemDef {
            clave: i.clave,
            nombre: i.nombre,
            campo: i.campo,
            tipo: i.tipo,
            acreditable: i.acreditable,
        })
        .collect())
}

fn sync_items(conn: &Connection, classroom_id: i64, defs: &[CurriculumItemDef]) -> AppResult<()> {
    conn.execute("DELETE FROM curriculum_items WHERE classroom_id = ?1", params![classroom_id])?;
    let mut stmt = conn.prepare(
        "INSERT INTO curriculum_items(classroom_id, clave, nombre, campo, tipo, orden, acreditable, activo)
         VALUES (?1,?2,?3,?4,?5,?6,?7,1)",
    )?;
    for (ix, d) in defs.iter().enumerate() {
        stmt.execute(params![
            classroom_id,
            d.clave,
            d.nombre,
            d.campo,
            d.tipo,
            ix as i64,
            d.acreditable as i64
        ])?;
    }
    Ok(())
}

fn has_grades(conn: &Connection, classroom_id: i64) -> AppResult<bool> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM grades WHERE classroom_id = ?1",
        params![classroom_id],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn has_enrollments(conn: &Connection, classroom_id: i64) -> AppResult<bool> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM enrollments WHERE classroom_id = ?1",
        params![classroom_id],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

fn resolve_eval_mode(
    school: &crate::models::SchoolConfig,
    nivel: &str,
    input_mode: Option<&str>,
) -> AppResult<String> {
    let default_mode = default_eval_mode(&school.tipo_plantel, nivel, &school.primaria_eval_mode);
    let chosen = input_mode.map(str::trim).filter(|s| !s.is_empty()).unwrap_or(default_mode);
    if !eval_mode_permitido(&school.tipo_plantel, chosen) {
        return Err(AppError::BadRequest(format!(
            "El modo de evaluación '{chosen}' no es válido para un plantel de tipo '{}'. Modos permitidos: {}.",
            school.tipo_plantel,
            match school.tipo_plantel.as_str() {
                "cam" | "preescolar" => "cualitativa",
                "primaria" => "numerico_campos o numerico_asignaturas",
                "secundaria" => "numerico_asignaturas",
                _ => "ninguno",
            }
        )));
    }
    Ok(chosen.to_string())
}

pub fn create_classroom(conn: &Connection, actor: &UserInfo, input: &ClassroomInput) -> AppResult<Classroom> {
    require_academic_lead(actor)?;
    let school = get_school(conn)?;
    let nombre = input.nombre.trim();
    if nombre.is_empty() {
        return Err(AppError::BadRequest("El nombre del grupo es obligatorio (ej. 1° A).".into()));
    }
    if nombre.chars().count() > 40 || nombre.chars().any(|c| c.is_control()) {
        return Err(AppError::BadRequest("El nombre del grupo es demasiado largo o contiene caracteres no permitidos.".into()));
    }
    if !es_nivel_valido(&input.nivel) {
        return Err(AppError::BadRequest("Nivel educativo inválido.".into()));
    }
    if school.tipo_plantel != "cam" && input.nivel != school.tipo_plantel {
        return Err(AppError::BadRequest(format!(
            "Este plantel es de tipo {}; no puede crear grupos de nivel {}.",
            school.tipo_plantel, input.nivel
        )));
    }
    if school.tipo_plantel == "cam" && school.cam_tipo.as_deref() == Some("laboral") && input.nivel != "formacion_trabajo" {
        return Err(AppError::BadRequest("Un CAM Laboral solo ofrece Formación para la Vida y el Trabajo.".into()));
    }
    if !grados_de(&input.nivel).contains(&input.grado) {
        return Err(AppError::BadRequest("Grado inválido para el nivel seleccionado.".into()));
    }
    validate_teacher(conn, input.teacher_id)?;
    if classroom_name_taken(conn, nombre, &school.ciclo_escolar, None)? {
        return Err(AppError::Conflict("Ya existe un grupo con ese nombre en el ciclo escolar.".into()));
    }
    let eval_mode = resolve_eval_mode(&school, &input.nivel, input.eval_mode.as_deref())?;
    let talleres = clean_talleres(&input.talleres)?;
    if !talleres.is_empty() && school.tipo_plantel != "cam" {
        return Err(AppError::BadRequest("Los talleres solo aplican a grupos de CAM.".into()));
    }
    let capacidad = input.capacidad.unwrap_or(30).clamp(1, 100);
    let fase = fase_de(&input.nivel, input.grado);
    let defs = curriculum_for(&school.tipo_plantel, &input.nivel, input.grado, &eval_mode, &talleres);
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO classrooms(nombre, nivel, grado, fase, eval_mode, teacher_id, activo, capacidad, ciclo_escolar, talleres_json, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
        params![
            nombre,
            input.nivel,
            input.grado,
            fase,
            eval_mode,
            input.teacher_id,
            input.activo.unwrap_or(true) as i64,
            capacidad,
            school.ciclo_escolar,
            serde_json::to_string(&talleres)?,
            now_iso()
        ],
    )?;
    let id = tx.last_insert_rowid();
    sync_items(&tx, id, &defs)?;
    tx.commit()?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "grupo_creado",
        Some("grupo"),
        Some(&id.to_string()),
        &format!("nombre={nombre}; nivel={}; grado={}; eval_mode={eval_mode}; items={}", input.nivel, input.grado, defs.len()),
    )?;
    get_classroom(conn, id)
}

pub fn update_classroom(conn: &Connection, actor: &UserInfo, id: i64, input: &ClassroomInput) -> AppResult<Classroom> {
    require_academic_lead(actor)?;
    let existing = get_classroom(conn, id)?;
    let school = get_school(conn)?;
    if existing.ciclo_escolar != school.ciclo_escolar {
        return Err(AppError::BadRequest(
            "No se puede modificar un grupo de un ciclo escolar cerrado.".into(),
        ));
    }
    let nombre = input.nombre.trim();
    if nombre.is_empty() {
        return Err(AppError::BadRequest("El nombre del grupo es obligatorio.".into()));
    }
    if nombre.chars().count() > 40 || nombre.chars().any(|c| c.is_control()) {
        return Err(AppError::BadRequest("El nombre del grupo es demasiado largo o contiene caracteres no permitidos.".into()));
    }
    if classroom_name_taken(conn, nombre, &existing.ciclo_escolar, Some(id))? {
        return Err(AppError::Conflict("Ya existe otro grupo con ese nombre en el ciclo escolar.".into()));
    }
    validate_teacher(conn, input.teacher_id)?;
    let has_students = has_enrollments(conn, id)?;
    let grades = has_grades(conn, id)?;
    let talleres = clean_talleres(&input.talleres)?;
    if !talleres.is_empty() && school.tipo_plantel != "cam" {
        return Err(AppError::BadRequest("Los talleres solo aplican a grupos de CAM.".into()));
    }

    let changing_structure = input.nivel != existing.nivel || input.grado != existing.grado;
    if changing_structure && (has_students || grades) {
        return Err(AppError::BadRequest(
            "No se puede cambiar el nivel o grado de un grupo con alumnos o calificaciones. Crea un grupo nuevo.".into(),
        ));
    }
    if changing_structure && !grades_de_ok(&school, &input.nivel, input.grado) {
        return Err(AppError::BadRequest("Nivel o grado inválidos para este plantel.".into()));
    }
    let new_eval_mode = if changing_structure || input.eval_mode.is_some() {
        resolve_eval_mode(&school, &input.nivel, input.eval_mode.as_deref())?
    } else {
        existing.eval_mode.clone()
    };
    if new_eval_mode != existing.eval_mode && (has_students || grades) {
        return Err(AppError::BadRequest(
            "No se puede cambiar el modo de evaluación cuando el grupo ya tiene alumnos o calificaciones.".into(),
        ));
    }
    let new_defs = curriculum_for(&school.tipo_plantel, &input.nivel, input.grado, &new_eval_mode, &talleres);
    let old_defs = existing_defs(conn, id)?;
    if new_defs != old_defs && grades {
        return Err(AppError::BadRequest(
            "No se pueden cambiar los talleres o el esquema curricular cuando ya hay calificaciones capturadas.".into(),
        ));
    }
    let capacidad = input.capacidad.unwrap_or(existing.capacidad).clamp(1, 100);
    let activo = input.activo.unwrap_or(existing.activo);
    let teacher_changed = existing.teacher_id != input.teacher_id;
    let fase = fase_de(&input.nivel, input.grado);
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE classrooms SET nombre=?1, nivel=?2, grado=?3, fase=?4, eval_mode=?5, teacher_id=?6,
         activo=?7, capacidad=?8, talleres_json=?9 WHERE id=?10",
        params![
            nombre,
            input.nivel,
            input.grado,
            fase,
            new_eval_mode,
            input.teacher_id,
            activo as i64,
            capacidad,
            serde_json::to_string(&talleres)?,
            id
        ],
    )?;
    if new_defs != old_defs {
        sync_items(&tx, id, &new_defs)?;
    }
    let closed_reason = if teacher_changed {
        Some("Cambio de docente oficial")
    } else if !activo {
        Some("Grupo desactivado")
    } else {
        None
    };
    let coverages_closed = if let Some(reason) = closed_reason {
        tx.execute(
            "UPDATE classroom_coverages SET ended_at=?1, ended_by=?2, ended_by_username=?3, end_reason=?4
             WHERE classroom_id=?5 AND ended_at IS NULL",
            params![now_iso(), actor.id, actor.username, reason, id],
        )?
    } else {
        0
    };
    tx.commit()?;
    if coverages_closed > 0 {
        audit(
            conn,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            "cobertura_finalizada",
            Some("grupo"),
            Some(&id.to_string()),
            &format!("coberturas_cerradas={coverages_closed}; motivo={}", closed_reason.unwrap_or("")),
        )?;
    }
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "grupo_actualizado",
        Some("grupo"),
        Some(&id.to_string()),
        &format!(
            "nombre={nombre}; docente={:?}; activo={activo}; capacidad={capacidad}; items={}",
            input.teacher_id,
            new_defs.len()
        ),
    )?;
    get_classroom(conn, id)
}

fn grades_de_ok(school: &crate::models::SchoolConfig, nivel: &str, grado: i64) -> bool {
    if !es_nivel_valido(nivel) || !grados_de(nivel).contains(&grado) {
        return false;
    }
    if school.tipo_plantel == "cam" {
        if school.cam_tipo.as_deref() == Some("laboral") {
            return nivel == "formacion_trabajo";
        }
        return true;
    }
    nivel == school.tipo_plantel
}

/// Si el docente se elimina o cambia de rol, sus grupos quedan sin responsable.
pub fn unassign_teacher_classrooms(conn: &Connection, teacher_id: i64, actor: &UserInfo) -> AppResult<()> {
    let n = conn.execute("UPDATE classrooms SET teacher_id = NULL WHERE teacher_id = ?1", params![teacher_id])?;
    if n > 0 {
        audit(
            conn,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            "grupos_desasignados",
            Some("usuario"),
            Some(&teacher_id.to_string()),
            &format!("{n} grupo(s) quedaron sin docente"),
        )?;
    }
    Ok(())
}
