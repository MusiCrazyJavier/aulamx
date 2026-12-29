// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{params, Connection};

use crate::classrooms::{get_classroom, require_manage_classroom};
use crate::db::{audit, get_school, now_iso, ROL_DIRECTOR, ROL_DOCENTE, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::face::{decode_image_base64, FaceEngine};
use crate::models::{FaceEnrollResponse, FaceImageRequest, FaceRecognizeResponse, UserInfo};
use crate::students::get_student;

fn encode_template(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn decode_template(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.len() != 128 * 4 {
        return None;
    }
    Some(
        bytes
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    )
}

fn require_teacher_or_director(actor: &UserInfo) -> AppResult<()> {
    if matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        Ok(())
    } else {
        Err(AppError::Forbidden("Solo docentes, subdirección y dirección pueden usar el reconocimiento facial.".into()))
    }
}

pub fn enroll_face(
    conn: &Connection,
    actor: &UserInfo,
    engine: &mut FaceEngine,
    student_id: i64,
    req: &FaceImageRequest,
) -> AppResult<FaceEnrollResponse> {
    require_teacher_or_director(actor)?;
    let school = get_school(conn)?;
    if !school.face_enabled {
        return Err(AppError::BadRequest("El reconocimiento facial está desactivado en la configuración del plantel.".into()));
    }
    let student = get_student(conn, actor, student_id)?;
    if actor.rol == ROL_DOCENTE {
        let Some(cid) = student.classroom_id else {
            return Err(AppError::Forbidden("El alumno no está en tus grupos.".into()));
        };
        let c = get_classroom(conn, cid)?;
        if !c.activo {
            return Err(AppError::Forbidden("Solo puedes inscribir el rostro de alumnos de tus grupos activos.".into()));
        }
        require_manage_classroom(actor, &c)?;
    }
    if !student.activo {
        return Err(AppError::BadRequest("No se puede inscribir el rostro de un alumno dado de baja.".into()));
    }
    if !student.consentimiento_biometrico {
        return Err(AppError::BadRequest(
            "Primero registra el consentimiento informado del padre, madre o tutor para el tratamiento de datos biométricos.".into(),
        ));
    }
    let img = decode_image_base64(&req.imagen_base64)?;
    let (embedding, calidad) = engine.embed_for_enrollment(&img)?;
    let blob = encode_template(&embedding);
    let tx = conn.unchecked_transaction()?;
    let count: i64 = tx.query_row(
        "SELECT COUNT(*) FROM face_templates WHERE student_id = ?1",
        params![student_id],
        |r| r.get(0),
    )?;
    // Máximo 3 plantillas por alumno: se conservan las más recientes.
    if count >= 3 {
        let to_delete = count - 2;
        tx.execute(
            "DELETE FROM face_templates WHERE id IN (
               SELECT id FROM face_templates WHERE student_id = ?1 ORDER BY id ASC LIMIT ?2
             )",
            params![student_id, to_delete],
        )?;
    }
    tx.execute(
        "INSERT INTO face_templates(student_id, template, modelo, creado_por, creado_en) VALUES (?1,?2,?3,?4,?5)",
        params![student_id, blob, FaceEngine::model_id(), actor.id, now_iso()],
    )?;
    let templates: i64 = tx.query_row(
        "SELECT COUNT(*) FROM face_templates WHERE student_id = ?1",
        params![student_id],
        |r| r.get(0),
    )?;
    tx.commit()?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "rostro_inscrito",
        Some("alumno"),
        Some(&student_id.to_string()),
        &format!("plantillas={templates}; no se almacenan fotografías"),
    )?;
    Ok(FaceEnrollResponse {
        ok: true,
        mensaje: "Plantilla facial cifrada correctamente. No se guardó ninguna fotografía.".into(),
        templates,
        calidad: calidad as f64,
    })
}

pub fn delete_face(conn: &Connection, actor: &UserInfo, student_id: i64) -> AppResult<i64> {
    require_teacher_or_director(actor)?;
    let student = get_student(conn, actor, student_id)?;
    if actor.rol == ROL_DOCENTE {
        let Some(cid) = student.classroom_id else {
            return Err(AppError::Forbidden("El alumno no está en tus grupos.".into()));
        };
        let c = get_classroom(conn, cid)?;
        require_manage_classroom(actor, &c)?;
    }
    conn.execute("DELETE FROM face_templates WHERE student_id = ?1", params![student_id])?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "rostro_eliminado",
        Some("alumno"),
        Some(&student_id.to_string()),
        "Se eliminaron todas las plantillas faciales del alumno",
    )?;
    Ok(0)
}

pub fn recognize_classroom(
    conn: &Connection,
    actor: &UserInfo,
    engine: &mut FaceEngine,
    classroom_id: i64,
    req: &FaceImageRequest,
) -> AppResult<FaceRecognizeResponse> {
    require_teacher_or_director(actor)?;
    let school = get_school(conn)?;
    if !school.face_enabled {
        return Err(AppError::BadRequest("El reconocimiento facial está desactivado en la configuración del plantel.".into()));
    }
    let classroom = get_classroom(conn, classroom_id)?;
    require_manage_classroom(actor, &classroom)?;
    if !classroom.activo {
        return Err(AppError::BadRequest("El grupo está inactivo.".into()));
    }
    let umbral = req
        .umbral
        .unwrap_or(school.face_threshold)
        .clamp(0.30, 0.80) as f32;
    // Plantillas de alumnos activos con consentimiento vigente.
    let mut plantillas: Vec<(i64, String, Vec<f32>)> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT f.student_id, s.nombres, s.apellidos, f.template
             FROM face_templates f
             JOIN students s ON s.id = f.student_id
             JOIN enrollments e ON e.student_id = s.id AND e.classroom_id = ?1 AND e.activo = 1
             WHERE s.consentimiento_biometrico = 1 AND s.activo = 1
             ORDER BY f.student_id, f.id",
        )?;
        let rows = stmt.query_map(params![classroom_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                format!("{} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?)
                    .trim()
                    .to_string(),
                r.get::<_, Vec<u8>>(3)?,
            ))
        })?;
        for row in rows {
            let (sid, nombre, blob) = row?;
            if let Some(tpl) = decode_template(&blob) {
                plantillas.push((sid, nombre, tpl));
            }
        }
    }
    if plantillas.is_empty() {
        return Err(AppError::BadRequest(
            "Ningún alumno de este grupo tiene rostro inscrito con consentimiento. Usa el pase de lista manual o inscribe rostros primero.".into(),
        ));
    }
    let img = decode_image_base64(&req.imagen_base64)?;
    engine.recognize(&img, &plantillas, umbral, school.face_margin as f32)
}
