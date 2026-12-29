// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};

use crate::classrooms::{get_classroom, require_manage_classroom, require_view_classroom};
use crate::db::{audit, now_iso, today_local, validate_date};
use crate::error::{AppError, AppResult};
use crate::models::{
    AttendanceHistoryRow, AttendanceRecord, AttendanceRecordInput, AttendanceSaveRequest,
    AttendanceSession, AttendanceSummary, UserInfo,
};

pub fn active_students_basic(conn: &Connection, classroom_id: i64) -> AppResult<Vec<(i64, String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT s.id, s.nombres, s.apellidos FROM students s
         JOIN enrollments e ON e.student_id = s.id
         WHERE e.classroom_id = ?1 AND e.activo = 1 AND s.activo = 1
         ORDER BY s.apellidos COLLATE NOCASE, s.nombres COLLATE NOCASE, s.id",
    )?;
    let rows = stmt.query_map(params![classroom_id], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn summarize(records: &[AttendanceRecord]) -> AttendanceSummary {
    let mut s = AttendanceSummary {
        total: records.len() as i64,
        ..Default::default()
    };
    for r in records {
        match r.estado.as_str() {
            "presente" => s.presentes += 1,
            "ausente" => s.ausentes += 1,
            "retardo" => s.retardos += 1,
            "justificado" => s.justificados += 1,
            _ => s.pendientes += 1,
        }
    }
    s
}

pub fn get_attendance(conn: &Connection, actor: &UserInfo, classroom_id: i64, fecha: &str) -> AppResult<AttendanceSession> {
    validate_date(fecha)?;
    let classroom = get_classroom(conn, classroom_id)?;
    require_view_classroom(actor, &classroom)?;
    let students = active_students_basic(conn, classroom_id)?;

    let session: Option<(i64, String, String, Option<String>)> = conn
        .query_row(
            "SELECT id, estado, metodo, cerrado_en FROM attendance_sessions WHERE classroom_id = ?1 AND fecha = ?2",
            params![classroom_id, fecha],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;

    #[derive(Clone)]
    struct RecRow {
        estado: String,
        observacion: String,
        metodo: String,
        registrado_en: Option<String>,
    }
    let mut existing: HashMap<i64, RecRow> = HashMap::new();
    if let Some((sid, _, _, _)) = &session {
        let mut stmt = conn.prepare(
            "SELECT student_id, estado, observacion, metodo, registrado_en FROM attendance_records WHERE session_id = ?1",
        )?;
        let rows = stmt.query_map(params![sid], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                RecRow {
                    estado: r.get(1)?,
                    observacion: r.get(2)?,
                    metodo: r.get(3)?,
                    registrado_en: r.get(4)?,
                },
            ))
        })?;
        for row in rows {
            let (student_id, rec) = row?;
            existing.insert(student_id, rec);
        }
    }

    let mut registros = Vec::with_capacity(students.len());
    for (sid, nombres, apellidos) in students {
        let nombre = format!("{nombres} {apellidos}").trim().to_string();
        if let Some(rec) = existing.get(&sid) {
            registros.push(AttendanceRecord {
                student_id: sid,
                nombre,
                estado: rec.estado.clone(),
                observacion: rec.observacion.clone(),
                metodo: rec.metodo.clone(),
                registrado_en: rec.registrado_en.clone(),
            });
        } else {
            registros.push(AttendanceRecord {
                student_id: sid,
                nombre,
                estado: "pendiente".into(),
                observacion: String::new(),
                metodo: "manual".into(),
                registrado_en: None,
            });
        }
    }
    let resumen = summarize(&registros);
    Ok(AttendanceSession {
        classroom_id,
        classroom_nombre: classroom.nombre,
        fecha: fecha.to_string(),
        existe: session.is_some(),
        estado: session.as_ref().map(|s| s.1.clone()).unwrap_or_else(|| "abierta".into()),
        metodo: session.as_ref().map(|s| s.2.clone()).unwrap_or_else(|| "manual".into()),
        cerrada_en: session.and_then(|s| s.3),
        registros,
        resumen,
    })
}

pub fn save_attendance(
    conn: &Connection,
    actor: &UserInfo,
    classroom_id: i64,
    req: &AttendanceSaveRequest,
) -> AppResult<AttendanceSession> {
    validate_date(&req.fecha)?;
    let today = today_local();
    if req.fecha > today {
        return Err(AppError::BadRequest("No se puede registrar asistencia de una fecha futura.".into()));
    }
    let classroom = get_classroom(conn, classroom_id)?;
    require_manage_classroom(actor, &classroom)?;
    if !classroom.activo {
        return Err(AppError::BadRequest("El grupo está inactivo.".into()));
    }
    let students = active_students_basic(conn, classroom_id)?;
    if students.is_empty() {
        return Err(AppError::BadRequest("El grupo no tiene alumnos activos. Da de alta alumnos antes de tomar asistencia.".into()));
    }
    let active_ids: Vec<i64> = students.iter().map(|s| s.0).collect();
    let mut incoming: HashMap<i64, &AttendanceRecordInput> = HashMap::new();
    for r in &req.registros {
        if incoming.insert(r.student_id, r).is_some() {
            return Err(AppError::BadRequest("Hay un alumno repetido en el pase de lista.".into()));
        }
    }
    if incoming.len() != active_ids.len() || !active_ids.iter().all(|id| incoming.contains_key(id)) {
        return Err(AppError::BadRequest(
            "El pase de lista debe incluir exactamente a los alumnos activos del grupo.".into(),
        ));
    }

    struct Normalized {
        student_id: i64,
        estado: String,
        observacion: String,
        metodo: String,
    }
    let mut normalized = Vec::with_capacity(active_ids.len());
    let mut facial_count = 0usize;
    let mut recorded_count = 0usize;
    for sid in &active_ids {
        let r = incoming[sid];
        let estado = r.estado.trim();
        if !matches!(estado, "pendiente" | "presente" | "ausente" | "retardo" | "justificado") {
            return Err(AppError::BadRequest(format!("Estado de asistencia inválido: {estado}")));
        }
        if req.cerrar && estado == "pendiente" {
            return Err(AppError::BadRequest(
                "No se puede cerrar el pase de lista mientras haya alumnos pendientes.".into(),
            ));
        }
        let obs = r.observacion.trim();
        if obs.chars().count() > 300 {
            return Err(AppError::BadRequest("La observación de asistencia excede 300 caracteres.".into()));
        }
        let mut metodo = match r.metodo.as_deref().unwrap_or("manual") {
            "facial" => "facial",
            _ => "manual",
        };
        if estado != "presente" {
            metodo = "manual";
        }
        if estado != "pendiente" {
            recorded_count += 1;
            if metodo == "facial" {
                facial_count += 1;
            }
        }
        normalized.push(Normalized {
            student_id: *sid,
            estado: estado.to_string(),
            observacion: obs.to_string(),
            metodo: metodo.to_string(),
        });
    }
    let metodo_sesion = if recorded_count > 0 && facial_count == recorded_count {
        "facial"
    } else if facial_count > 0 {
        "mixto"
    } else {
        "manual"
    };

    let existing: Option<(i64, String, Option<String>, Option<i64>)> = conn
        .query_row(
            "SELECT id, estado, cerrado_en, cerrado_por FROM attendance_sessions WHERE classroom_id = ?1 AND fecha = ?2",
            params![classroom_id, req.fecha],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?;
    let (final_estado, cerrado_por, cerrado_en): (&str, Option<i64>, Option<String>) = if req.cerrar {
        ("cerrada", Some(actor.id), Some(now_iso()))
    } else if let Some((_, estado, ce, cp)) = &existing {
        (estado.as_str(), *cp, ce.clone())
    } else {
        ("abierta", None, None)
    };

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO attendance_sessions(classroom_id, fecha, estado, metodo, creado_por, creado_en, cerrado_por, cerrado_en)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(classroom_id, fecha) DO UPDATE SET
           estado = excluded.estado, metodo = excluded.metodo,
           creado_por = COALESCE(attendance_sessions.creado_por, excluded.creado_por),
           cerrado_por = excluded.cerrado_por, cerrado_en = excluded.cerrado_en",
        params![
            classroom_id,
            req.fecha,
            final_estado,
            metodo_sesion,
            actor.id,
            now_iso(),
            cerrado_por,
            cerrado_en
        ],
    )?;
    let session_id: i64 = tx.query_row(
        "SELECT id FROM attendance_sessions WHERE classroom_id = ?1 AND fecha = ?2",
        params![classroom_id, req.fecha],
        |r| r.get(0),
    )?;
    for n in &normalized {
        tx.execute(
            "INSERT INTO attendance_records(session_id, student_id, estado, observacion, metodo, registrado_por, registrado_en)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(session_id, student_id) DO UPDATE SET
               estado = excluded.estado, observacion = excluded.observacion, metodo = excluded.metodo,
               registrado_por = excluded.registrado_por, registrado_en = excluded.registrado_en",
            params![session_id, n.student_id, n.estado, n.observacion, n.metodo, actor.id, now_iso()],
        )?;
    }
    tx.commit()?;

    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        if req.cerrar { "asistencia_cerrada" } else { "asistencia_guardada" },
        Some("grupo"),
        Some(&classroom_id.to_string()),
        &format!("fecha={}; metodo={metodo_sesion}; registros={recorded_count}", req.fecha),
    )?;
    get_attendance(conn, actor, classroom_id, &req.fecha)
}

pub fn attendance_history(
    conn: &Connection,
    actor: &UserInfo,
    classroom_id: i64,
    desde: &str,
    hasta: &str,
) -> AppResult<Vec<AttendanceHistoryRow>> {
    validate_date(desde)?;
    validate_date(hasta)?;
    if desde > hasta {
        return Err(AppError::BadRequest("El rango de fechas está invertido.".into()));
    }
    let classroom = get_classroom(conn, classroom_id)?;
    require_view_classroom(actor, &classroom)?;
    let mut stmt = conn.prepare(
        "SELECT s.fecha, s.estado, s.metodo,
           COALESCE(SUM(CASE WHEN r.estado='presente' THEN 1 ELSE 0 END),0),
           COALESCE(SUM(CASE WHEN r.estado='ausente' THEN 1 ELSE 0 END),0),
           COALESCE(SUM(CASE WHEN r.estado='retardo' THEN 1 ELSE 0 END),0),
           COALESCE(SUM(CASE WHEN r.estado='justificado' THEN 1 ELSE 0 END),0),
           COALESCE(SUM(CASE WHEN r.estado='pendiente' OR r.estado IS NULL THEN 1 ELSE 0 END),0)
         FROM attendance_sessions s LEFT JOIN attendance_records r ON r.session_id = s.id
         WHERE s.classroom_id = ?1 AND s.fecha BETWEEN ?2 AND ?3
         GROUP BY s.id ORDER BY s.fecha DESC LIMIT 120",
    )?;
    let rows = stmt.query_map(params![classroom_id, desde, hasta], |r| {
        let presentes: i64 = r.get(3)?;
        let ausentes: i64 = r.get(4)?;
        let retardos: i64 = r.get(5)?;
        let justificados: i64 = r.get(6)?;
        let pendientes: i64 = r.get(7)?;
        Ok(AttendanceHistoryRow {
            fecha: r.get(0)?,
            estado: r.get(1)?,
            metodo: r.get(2)?,
            resumen: AttendanceSummary {
                presentes,
                ausentes,
                retardos,
                justificados,
                pendientes,
                total: presentes + ausentes + retardos + justificados + pendientes,
            },
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
