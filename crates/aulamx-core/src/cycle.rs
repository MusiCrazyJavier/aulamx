// SPDX-License-Identifier: GPL-3.0-or-later
//! Cierre de ciclo escolar, reinscripción asistida y limpieza de egresados.
//!
//! El director revisa grupo por grupo el destino de cada alumno:
//! - `promover`: cursa el siguiente grado o nivel (cuando existe dentro del plantel).
//! - `repetir`: continúa en el mismo grado/nivel (repetición o permanencia en CAM).
//! - `egresar`: se archiva en un `.aulamxarch` cifrado y se elimina de la base activa.
//!
//! Los alumnos que continúan conservan su expediente y su historial; se les crea
//! una nueva inscripción en aulas del ciclo nuevo. Las aulas del ciclo anterior
//! quedan inactivas.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::archive::{write_archive, ArchiveInfo};
use crate::attendance::active_students_basic;
use crate::backup::{archive_dir, create_backup, sync_archives_to_backup};
use crate::catalog::{curriculum_for, default_eval_mode, fase_de, nivel_nombre};
use crate::classrooms::get_classroom;
use crate::crypto::Dek;
use crate::db::{
    audit, get_periods, get_school, now_iso, read_vault, set_periods, set_school, today_local,
    validate_periods, validate_school, ROL_DIRECTOR,
};
use crate::error::{AppError, AppResult};
use crate::models::{Period, SchoolConfig, UserInfo};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NextStep {
    pub nivel: String,
    pub grado: i64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCycleInfo {
    pub ciclo_escolar: String,
    pub fecha_inicio: String,
    pub fecha_fin: String,
    pub periods: Vec<Period>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseStudentPreview {
    pub id: i64,
    pub nombre_completo: String,
    pub curp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseClassroomPreview {
    pub id: i64,
    pub nombre: String,
    pub nivel: String,
    pub grado: i64,
    pub eval_mode: String,
    pub teacher_id: Option<i64>,
    pub teacher_name: Option<String>,
    pub next: Option<NextStep>,
    pub default_destino: String,
    pub allowed_destinos: Vec<String>,
    pub students: Vec<CloseStudentPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosePreview {
    pub current_cycle: String,
    pub tipo_plantel: String,
    pub cam_tipo: Option<String>,
    pub next_cycle: NewCycleInfo,
    pub classrooms: Vec<CloseClassroomPreview>,
    pub total_students: i64,
    pub total_to_archive_by_default: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseStudentDecision {
    pub student_id: i64,
    pub classroom_id: i64,
    pub destino: String,
    #[serde(default)]
    pub motivo: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseCycleRequest {
    pub new_cycle: NewCycleInfo,
    pub decisiones: Vec<CloseStudentDecision>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloseCycleResponse {
    pub ok: bool,
    pub previous_cycle: String,
    pub new_cycle: String,
    pub promoted: i64,
    pub repeating: i64,
    pub archived: i64,
    pub new_classrooms: i64,
    pub archive: Option<ArchiveInfo>,
    pub backup_filename: String,
    pub mensaje: String,
}

fn label_for(nivel: &str, grado: i64) -> String {
    match nivel {
        "inicial" => "Educación Inicial".into(),
        "formacion_trabajo" => "Formación para la Vida y el Trabajo".into(),
        _ => format!("{}° de {}", grado, nivel_nombre(nivel).to_lowercase()),
    }
}

fn max_grado(nivel: &str) -> Option<i64> {
    match nivel {
        "preescolar" => Some(3),
        "primaria" => Some(6),
        "secundaria" => Some(3),
        _ => None,
    }
}

/// Calcula el siguiente paso dentro del mismo plantel. En escuelas regulares
/// solo existe mientras el grado no sea terminal; en CAM puede cruzar de nivel
/// (inicial → preescolar → primaria → secundaria → formación para el trabajo).
pub fn next_step_for(school: &SchoolConfig, nivel: &str, grado: i64) -> Option<NextStep> {
    if school.tipo_plantel == "cam" {
        let target = match nivel {
            "inicial" => Some(("preescolar".to_string(), 1)),
            "preescolar" => Some(("preescolar".to_string(), grado + 1)),
            "primaria" => Some(("primaria".to_string(), grado + 1)),
            "secundaria" => Some(("secundaria".to_string(), grado + 1)),
            _ => None,
        };
        let target = match target {
            Some((n, g)) if g <= max_grado(&n).unwrap_or(0) => Some((n, g)),
            _ => None,
        };
        let target = target.or_else(|| match (nivel, grado) {
            ("preescolar", g) if g >= 3 => Some(("primaria".to_string(), 1)),
            ("primaria", g) if g >= 6 => Some(("secundaria".to_string(), 1)),
            ("secundaria", g) if g >= 3 && matches!(school.cam_tipo.as_deref(), Some("basico_fpt") | Some("laboral")) => {
                Some(("formacion_trabajo".to_string(), 0))
            }
            _ => None,
        });
        return target.map(|(n, g)| NextStep { label: label_for(&n, g), nivel: n, grado: g });
    }
    if nivel != school.tipo_plantel {
        return None;
    }
    let max = max_grado(nivel)?;
    if grado < max {
        Some(NextStep { nivel: nivel.to_string(), grado: grado + 1, label: label_for(nivel, grado + 1) })
    } else {
        None
    }
}

fn default_destino(school: &SchoolConfig, next: &Option<NextStep>) -> &'static str {
    if next.is_some() {
        "promover"
    } else if school.tipo_plantel == "cam" {
        // En CAM la permanencia es una decisión pedagógica: no se egresa a nadie
        // automáticamente; el director marca explícitamente los egresos.
        "repetir"
    } else {
        "egresar"
    }
}

fn allowed_destinos(next: &Option<NextStep>) -> Vec<String> {
    let mut v = Vec::new();
    if next.is_some() {
        v.push("promover".to_string());
    }
    v.push("repetir".to_string());
    v.push("egresar".to_string());
    v
}

fn parse_start_year(cycle: &str) -> i32 {
    cycle
        .split('-')
        .next()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .unwrap_or_else(|| chrono::Local::now().format("%Y").to_string().parse().unwrap_or(2026))
}

fn next_cycle_info(current_cycle: &str) -> NewCycleInfo {
    let y = parse_start_year(current_cycle) + 1;
    let y2 = y + 1;
    NewCycleInfo {
        ciclo_escolar: format!("{y}-{y2}"),
        fecha_inicio: format!("{y}-08-31"),
        fecha_fin: format!("{y2}-07-09"),
        periods: vec![
            Period { numero: 1, nombre: "Periodo 1".into(), inicio: format!("{y}-08-31"), fin: format!("{y}-11-30") },
            Period { numero: 2, nombre: "Periodo 2".into(), inicio: format!("{y}-12-01"), fin: format!("{y2}-03-31") },
            Period { numero: 3, nombre: "Periodo 3".into(), inicio: format!("{y2}-04-01"), fin: format!("{y2}-07-09") },
        ],
    }
}

fn current_classroom_ids(conn: &Connection, cycle: &str) -> AppResult<Vec<i64>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM classrooms WHERE ciclo_escolar = ?1 AND activo = 1
         ORDER BY CASE nivel WHEN 'inicial' THEN 0 WHEN 'preescolar' THEN 1 WHEN 'primaria' THEN 2 WHEN 'secundaria' THEN 3 ELSE 4 END,
                  grado, nombre COLLATE NOCASE, id",
    )?;
    let rows = stmt.query_map(params![cycle], |r| r.get::<_, i64>(0))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Construye la vista previa para el asistente de cierre de ciclo.
pub fn close_preview(conn: &Connection, actor: &UserInfo) -> AppResult<ClosePreview> {
    if actor.rol != ROL_DIRECTOR {
        return Err(AppError::Forbidden("Solo el director puede cerrar el ciclo escolar.".into()));
    }
    let school = get_school(conn)?;
    let mut classrooms = Vec::new();
    let mut total_students = 0i64;
    let mut total_to_archive = 0i64;
    for cid in current_classroom_ids(conn, &school.ciclo_escolar)? {
        let c = get_classroom(conn, cid)?;
        let next = next_step_for(&school, &c.nivel, c.grado);
        let def = default_destino(&school, &next).to_string();
        let students = active_students_basic(conn, cid)?
            .into_iter()
            .map(|(id, nombres, apellidos)| CloseStudentPreview {
                id,
                nombre_completo: format!("{nombres} {apellidos}").trim().to_string(),
                curp: conn
                    .query_row("SELECT curp FROM students WHERE id = ?1", params![id], |r| r.get::<_, Option<String>>(0))
                    .ok()
                    .flatten(),
            })
            .collect::<Vec<_>>();
        total_students += students.len() as i64;
        if def == "egresar" {
            total_to_archive += students.len() as i64;
        }
        classrooms.push(CloseClassroomPreview {
            id: c.id,
            nombre: c.nombre,
            nivel: c.nivel,
            grado: c.grado,
            eval_mode: c.eval_mode,
            teacher_id: c.teacher_id,
            teacher_name: c.teacher_name,
            next: next.clone(),
            default_destino: def,
            allowed_destinos: allowed_destinos(&next),
            students,
        });
    }
    Ok(ClosePreview {
        next_cycle: next_cycle_info(&school.ciclo_escolar),
        current_cycle: school.ciclo_escolar,
        tipo_plantel: school.tipo_plantel.clone(),
        cam_tipo: school.cam_tipo.clone(),
        classrooms,
        total_students,
        total_to_archive_by_default: total_to_archive,
    })
}

/// Cambia el nombre conservando la letra/grupo cuando se promueve de grado o nivel.
fn promoted_name(origin_name: &str, origin_nivel: &str, origin_grado: i64, target_nivel: &str, target_grado: i64) -> String {
    let name = origin_name.trim();
    if target_grado == 0 {
        let suffix = name.split_whitespace().last().filter(|s| s.chars().count() <= 4 && s.chars().all(|c| c.is_alphabetic())).unwrap_or(name);
        return if target_nivel == "formacion_trabajo" { format!("FpT {suffix}") } else { format!("Inicial {suffix}") };
    }
    if target_nivel == origin_nivel {
        // Reemplaza la primera secuencia de dígitos (el grado) por el nuevo grado.
        let mut out = String::new();
        let chars: Vec<char> = name.chars().collect();
        let mut i = 0;
        let mut replaced = false;
        while i < chars.len() {
            if !replaced && chars[i].is_ascii_digit() {
                let mut j = i;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let num: String = chars[i..j].iter().collect();
                if num.parse::<i64>().ok() == Some(origin_grado) || i == 0 {
                    out.push_str(&target_grado.to_string());
                    i = j;
                    replaced = true;
                    continue;
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        if replaced {
            return out;
        }
    } else {
        // Cambio de nivel en CAM: conserva la letra final si existe (p. ej. "3° A" → "1° A").
        if let Some(last) = name.split_whitespace().last() {
            if last.chars().count() <= 4 && last.chars().all(|c| c.is_alphabetic()) && name.chars().any(|c| c.is_ascii_digit()) {
                return format!("{target_grado}° {last}");
            }
        }
    }
    format!("{target_grado}° {name}")
}

fn unique_name(desired: &str, used: &mut BTreeSet<String>) -> String {
    let truncate = |s: &str| -> String { s.chars().take(40).collect() };
    let base = truncate(desired.trim());
    let base = if base.is_empty() { "Grupo".to_string() } else { base };
    if used.insert(base.to_lowercase()) {
        return base;
    }
    for i in 2..1000 {
        let suffix = format!(" ({i})");
        let max_base = 40usize.saturating_sub(suffix.chars().count());
        let stem: String = base.chars().take(max_base).collect();
        let candidate = format!("{stem}{suffix}");
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
    }
    base
}

fn cycle_start_year(cycle: &str) -> Option<i32> {
    let parts: Vec<&str> = cycle.trim().split('-').collect();
    if parts.len() != 2
        || parts[0].len() != 4
        || parts[1].len() != 4
        || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    let a = parts[0].parse::<i32>().ok()?;
    let b = parts[1].parse::<i32>().ok()?;
    (b == a + 1).then_some(a)
}

fn validate_cycle_name(cycle: &str) -> AppResult<i32> {
    cycle_start_year(cycle).ok_or_else(|| {
        AppError::BadRequest("El ciclo escolar debe ser consecutivo y tener el formato 2027-2028.".into())
    })
}

/// Cierra el ciclo escolar: respalda, archiva egresados, genera aulas e
/// inscripciones del ciclo siguiente y limpia de la base activa a los egresados.
pub fn close_cycle(
    conn: &Connection,
    actor: &UserInfo,
    data_dir: &Path,
    dek: &Dek,
    req: &CloseCycleRequest,
) -> AppResult<CloseCycleResponse> {
    if actor.rol != ROL_DIRECTOR {
        return Err(AppError::Forbidden("Solo el director puede cerrar el ciclo escolar.".into()));
    }
    let school = get_school(conn)?;
    let current_cycle = school.ciclo_escolar.clone();
    let new_cycle = &req.new_cycle;
    let new_start = validate_cycle_name(&new_cycle.ciclo_escolar)?;
    let current_start = cycle_start_year(&current_cycle)
        .ok_or_else(|| AppError::BadRequest("El ciclo escolar actual no tiene un formato válido.".into()))?;
    if new_cycle.ciclo_escolar == current_cycle {
        return Err(AppError::BadRequest("El ciclo nuevo debe ser diferente del ciclo actual.".into()));
    }
    if new_start != current_start + 1 {
        return Err(AppError::BadRequest(format!(
            "El ciclo nuevo debe ser el siguiente ciclo escolar consecutivo ({}-{}).",
            current_start + 1,
            current_start + 2
        )));
    }
    let mut next_school: SchoolConfig = school.clone();
    next_school.ciclo_escolar = new_cycle.ciclo_escolar.clone();
    next_school.fecha_inicio = new_cycle.fecha_inicio.clone();
    next_school.fecha_fin = new_cycle.fecha_fin.clone();
    validate_school(&next_school)?;
    validate_periods(&new_cycle.periods, &new_cycle.fecha_inicio, &new_cycle.fecha_fin)?;
    let existing_new: i64 = conn.query_row(
        "SELECT COUNT(*) FROM classrooms WHERE ciclo_escolar = ?1",
        params![new_cycle.ciclo_escolar],
        |r| r.get(0),
    )?;
    if existing_new > 0 {
        return Err(AppError::Conflict(format!(
            "Ya existen grupos en el ciclo {}. El cierre solo puede generar un ciclo nuevo sin grupos.",
            new_cycle.ciclo_escolar
        )));
    }

    // Estado actual: aulas activas del ciclo y alumnos activos en cada una.
    let classrooms: Vec<crate::models::Classroom> = current_classroom_ids(conn, &current_cycle)?
        .into_iter()
        .map(|id| get_classroom(conn, id))
        .collect::<AppResult<Vec<_>>>()?;
    let mut expected: BTreeMap<i64, i64> = BTreeMap::new(); // student_id -> classroom_id
    let mut students_by_classroom: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for c in &classrooms {
        let ids: Vec<i64> = active_students_basic(conn, c.id)?.into_iter().map(|s| s.0).collect();
        for sid in &ids {
            expected.insert(*sid, c.id);
        }
        students_by_classroom.insert(c.id, ids);
    }
    if expected.is_empty() {
        return Err(AppError::BadRequest("No hay alumnos activos en el ciclo actual; no hay nada que cerrar o reinscribir.".into()));
    }
    if req.decisiones.len() != expected.len() {
        return Err(AppError::BadRequest(format!(
            "El cierre debe incluir una decisión para cada uno de los {} alumnos activos.",
            expected.len()
        )));
    }
    // destino por alumno, agrupado por aula destino
    let mut seen: BTreeSet<i64> = BTreeSet::new();
    let mut promoted = 0i64;
    let mut repeating = 0i64;
    let mut egresados: Vec<(i64, String)> = Vec::new();
    let mut groups: BTreeMap<(i64, String, i64), Vec<i64>> = BTreeMap::new();
    let classroom_map: BTreeMap<i64, &crate::models::Classroom> = classrooms.iter().map(|c| (c.id, c)).collect();
    for d in &req.decisiones {
        let Some(&cid) = expected.get(&d.student_id) else {
            return Err(AppError::BadRequest(format!("El alumno {} no está activo en el ciclo actual.", d.student_id)));
        };
        if cid != d.classroom_id {
            return Err(AppError::BadRequest(format!("El alumno {} no pertenece al grupo indicado.", d.student_id)));
        }
        if !seen.insert(d.student_id) {
            return Err(AppError::BadRequest(format!("El alumno {} aparece más de una vez en el cierre.", d.student_id)));
        }
        let c = classroom_map.get(&cid).copied().ok_or_else(|| AppError::Internal("aula no encontrada".into()))?;
        match d.destino.as_str() {
            "promover" => {
                let next = next_step_for(&school, &c.nivel, c.grado).ok_or_else(|| {
                    AppError::BadRequest(format!(
                        "El alumno {} no puede ser promovido desde {} (no hay siguiente grado o nivel en este plantel).",
                        d.student_id, c.nombre
                    ))
                })?;
                groups.entry((c.id, next.nivel, next.grado)).or_default().push(d.student_id);
                promoted += 1;
            }
            "repetir" => {
                groups.entry((c.id, c.nivel.clone(), c.grado)).or_default().push(d.student_id);
                repeating += 1;
            }
            "egresar" => {
                let motivo = d.motivo.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("Egreso / fin de estudios en el plantel").to_string();
                egresados.push((d.student_id, motivo));
            }
            other => {
                return Err(AppError::BadRequest(format!("Destino inválido para el alumno {}: {other}", d.student_id)));
            }
        }
    }
    // Orden estable de egresados por aula y nombre.
    let student_order: Vec<i64> = students_by_classroom.values().flatten().copied().collect();
    egresados.sort_by_key(|(sid, _)| student_order.iter().position(|x| x == sid).unwrap_or(usize::MAX));
    let archived = egresados.len() as i64;

    // 1. Respaldo previo al cierre (antes de cualquier cambio destructivo).
    let vault = read_vault(data_dir)?.ok_or_else(|| AppError::Internal("No se encontró vault.json para respaldar.".into()))?;
    let backup_dir: PathBuf = match school.backup_dir.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => data_dir.join("backups"),
    };
    let backup = create_backup(data_dir, &backup_dir, conn, dek, &vault, "previo_cierre")?;

    // 2. Archivo cifrado externo de egresados (aún sin tocar la base activa).
    let periods = get_periods(conn)?;
    let built_archive = if !egresados.is_empty() {
        Some(write_archive(data_dir, dek, &school, &periods, &actor.username, conn, &egresados)?)
    } else {
        None
    };

    // 3. Transacción atómica de cambios en la base activa.
    let result: AppResult<(Option<ArchiveInfo>, i64)> = (|| {
        let tx = conn.unchecked_transaction()?;
        let archive_info = if let Some(a) = &built_archive {
            tx.execute(
                "INSERT INTO archives(archive_uid, ciclo_escolar, label, filename, created_at, created_by, students_count,
                   classrooms_count, size_bytes, sha256, key_nonce_b64, wrapped_key_b64)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![
                    a.archive_uid, current_cycle, format!("Cierre de ciclo {current_cycle} → {}", new_cycle.ciclo_escolar),
                    a.filename, now_iso(), actor.id, a.students_count, a.classrooms_count, a.size_bytes, a.sha256,
                    a.key_nonce_b64, a.wrapped_key_b64
                ],
            )?;
            let id = tx.last_insert_rowid();
            Some(ArchiveInfo {
                id,
                archive_uid: a.archive_uid.clone(),
                ciclo_escolar: current_cycle.clone(),
                label: format!("Cierre de ciclo {current_cycle} → {}", new_cycle.ciclo_escolar),
                filename: a.filename.clone(),
                created_at: now_iso(),
                students_count: a.students_count,
                classrooms_count: a.classrooms_count,
                size_bytes: a.size_bytes,
                sha256: a.sha256.clone(),
                disponible: true,
            })
        } else {
            None
        };
        let archive_id = archive_info.as_ref().map(|a| a.id);

        // Aulas nuevas y reinscripciones.
        let mut used_names: BTreeSet<String> = BTreeSet::new();
        let mut new_classrooms = 0i64;
        let fecha_inscripcion = today_local();
        for ((origin_id, target_nivel, target_grado), student_ids) in &groups {
            let origin = classroom_map.get(origin_id).copied().ok_or_else(|| AppError::Internal("aula origen no encontrada".into()))?;
            let same_grade = *target_nivel == origin.nivel && *target_grado == origin.grado;
            let desired = if same_grade {
                origin.nombre.clone()
            } else {
                promoted_name(&origin.nombre, &origin.nivel, origin.grado, target_nivel, *target_grado)
            };
            let nombre = unique_name(&desired, &mut used_names);
            let talleres = origin.talleres.clone();
            let eval_mode = if origin.eval_mode.is_empty() {
                default_eval_mode(&school.tipo_plantel, target_nivel, &school.primaria_eval_mode).to_string()
            } else {
                origin.eval_mode.clone()
            };
            let fase = fase_de(target_nivel, *target_grado);
            tx.execute(
                "INSERT INTO classrooms(nombre, nivel, grado, fase, eval_mode, teacher_id, activo, capacidad,
                   ciclo_escolar, talleres_json, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,1,?7,?8,?9,?10)",
                params![
                    nombre, target_nivel, target_grado, fase, eval_mode, origin.teacher_id, origin.capacidad,
                    new_cycle.ciclo_escolar, serde_json::to_string(&talleres)?, now_iso()
                ],
            )?;
            let new_cid = tx.last_insert_rowid();
            let defs = curriculum_for(&school.tipo_plantel, target_nivel, *target_grado, &eval_mode, &talleres);
            {
                let mut stmt = tx.prepare(
                    "INSERT INTO curriculum_items(classroom_id, clave, nombre, campo, tipo, orden, acreditable, activo)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,1)",
                )?;
                for (ix, d) in defs.iter().enumerate() {
                    stmt.execute(params![new_cid, d.clave, d.nombre, d.campo, d.tipo, ix as i64, d.acreditable as i64])?;
                }
            }
            for sid in student_ids {
                tx.execute(
                    "INSERT INTO enrollments(student_id, classroom_id, ciclo_escolar, fecha_inscripcion, activo, created_by)
                     VALUES (?1,?2,?3,?4,1,?5)",
                    params![sid, new_cid, new_cycle.ciclo_escolar, fecha_inscripcion, actor.id],
                )?;
            }
            new_classrooms += 1;
        }

        // Limpieza: los egresados salen de la base activa (con sus calificaciones,
        // asistencias, PCA y plantillas por las llaves ON DELETE CASCADE).
        for (sid, _) in &egresados {
            tx.execute("DELETE FROM students WHERE id = ?1", params![sid])?;
        }

        // Aulas del ciclo anterior: inactivas, sin borrar su historial.
        tx.execute(
            "UPDATE classrooms SET activo = 0 WHERE ciclo_escolar = ?1 AND activo = 1",
            params![current_cycle],
        )?;
        tx.execute(
            "UPDATE classroom_coverages
             SET ended_at = ?1, ended_by = ?2, ended_by_username = ?3, end_reason = 'Cierre de ciclo'
             WHERE ended_at IS NULL
               AND classroom_id IN (SELECT id FROM classrooms WHERE ciclo_escolar = ?4)",
            params![now_iso(), actor.id, actor.username, current_cycle],
        )?;
        set_school(&tx, &next_school)?;
        set_periods(&tx, &new_cycle.periods)?;
        tx.execute(
            "INSERT INTO cycle_closures(from_cycle, to_cycle, closed_at, closed_by, closed_by_username, promoted_count,
               repeating_count, archived_count, new_classrooms_count, archive_id, backup_filename)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                current_cycle, new_cycle.ciclo_escolar, now_iso(), actor.id, actor.username, promoted, repeating,
                archived, new_classrooms, archive_id, backup.filename
            ],
        )?;
        audit(
            &tx,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            "cierre_ciclo",
            Some("ciclo"),
            Some(&new_cycle.ciclo_escolar),
            &format!(
                "cierre={current_cycle}; nuevo={}; promovidos={promoted}; repetidores={repeating}; archivados={archived}; aulas_nuevas={new_classrooms}; respaldo={}; archivo={}",
                new_cycle.ciclo_escolar,
                backup.filename,
                built_archive.as_ref().map(|a| a.filename.as_str()).unwrap_or("ninguno")
            ),
        )?;
        tx.commit()?;
        Ok((archive_info, new_classrooms))
    })();

    let (archive_info, new_classrooms) = match result {
        Ok(v) => v,
        Err(e) => {
            if let Some(a) = &built_archive {
                let _ = fs::remove_file(archive_dir(data_dir).join(&a.filename));
            }
            return Err(e);
        }
    };

    // 4. Compactar la base activa (secure_delete ya sobrescribe páginas liberadas)
    // y replicar el archivo nuevo a la carpeta de respaldos.
    let _ = conn.execute_batch("VACUUM;");
    let _ = sync_archives_to_backup(data_dir, &backup_dir);

    let archive_msg = match &archive_info {
        Some(a) => format!(" {} alumno(s) egresado(s) se guardaron en el archivo cifrado {}.", a.students_count, a.filename),
        None => " No hubo alumnos egresados que archivar.".to_string(),
    };
    Ok(CloseCycleResponse {
        ok: true,
        previous_cycle: current_cycle,
        new_cycle: new_cycle.ciclo_escolar.clone(),
        promoted,
        repeating,
        archived,
        new_classrooms,
        archive: archive_info,
        backup_filename: backup.filename.clone(),
        mensaje: format!(
            "Ciclo cerrado. Se generaron {new_classrooms} aula(s) para {}: {promoted} alumno(s) promovido(s), {repeating} en continuidad/repetición.{archive_msg} El respaldo previo quedó en {}.",
            new_cycle.ciclo_escolar, backup.filename
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn school(tipo: &str, cam_tipo: Option<&str>) -> SchoolConfig {
        SchoolConfig {
            nombre: "Escuela".into(),
            cct: "09DPR0000X".into(),
            turno: "matutino".into(),
            entidad: "CDMX".into(),
            municipio: "Benito Juárez".into(),
            direccion: String::new(),
            telefono: String::new(),
            responsable: String::new(),
            tipo_plantel: tipo.into(),
            cam_tipo: cam_tipo.map(|s| s.to_string()),
            modalidad: "escolarizado".into(),
            ciclo_escolar: "2026-2027".into(),
            fecha_inicio: "2026-08-31".into(),
            fecha_fin: "2027-07-09".into(),
            primaria_eval_mode: "campos".into(),
            face_enabled: true,
            face_threshold: 0.42,
            face_margin: 0.08,
            backup_auto: true,
            backup_dir: None,
            backup_keep: 30,
            alerta_asistencia: 80.0,
            auto_lock_minutes: 15,
        }
    }

    #[test]
    fn next_steps_regular_y_cam() {
        let prim = school("primaria", None);
        assert_eq!(next_step_for(&prim, "primaria", 5).unwrap().grado, 6);
        assert!(next_step_for(&prim, "primaria", 6).is_none());
        let cam = school("cam", Some("basico_fpt"));
        assert_eq!(next_step_for(&cam, "inicial", 0).unwrap().nivel, "preescolar");
        let step = next_step_for(&cam, "preescolar", 3).unwrap();
        assert_eq!((step.nivel.as_str(), step.grado), ("primaria", 1));
        let step = next_step_for(&cam, "primaria", 6).unwrap();
        assert_eq!((step.nivel.as_str(), step.grado), ("secundaria", 1));
        let step = next_step_for(&cam, "secundaria", 3).unwrap();
        assert_eq!((step.nivel.as_str(), step.grado), ("formacion_trabajo", 0));
        assert!(next_step_for(&cam, "formacion_trabajo", 0).is_none());
    }

    #[test]
    fn nombres_de_aulas_promovidas() {
        assert_eq!(promoted_name("1° A", "primaria", 1, "primaria", 2), "2° A");
        assert_eq!(promoted_name("3° A", "preescolar", 3, "primaria", 1), "1° A");
        assert_eq!(promoted_name("Grupo CAM", "primaria", 3, "primaria", 4), "4° Grupo CAM");
        let mut used = BTreeSet::new();
        assert_eq!(unique_name("2° A", &mut used), "2° A");
        assert_eq!(unique_name("2° A", &mut used), "2° A (2)");
    }
}
