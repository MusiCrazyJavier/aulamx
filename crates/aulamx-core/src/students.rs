// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{params, Connection, OptionalExtension};

use crate::classrooms::{get_classroom, require_academic_lead, require_manage_classroom, require_view_classroom};
use crate::db::{audit, get_school, now_iso, today_local, validate_date, ROL_DIRECTOR, ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR};
use crate::error::{AppError, AppResult};
use crate::models::{Pca, Student, StudentInput, UserInfo};

const STUDENT_COLS: &str = "s.id, s.nombres, s.apellidos, s.curp, s.fecha_nacimiento, s.sexo,
    s.tutor_nombre, s.tutor_telefono, s.tutor_email, s.direccion, s.notas, s.discapacidad,
    s.consentimiento_biometrico, s.activo, s.created_at";

fn map_student_base(r: &rusqlite::Row<'_>) -> rusqlite::Result<Student> {
    Ok(Student {
        id: r.get(0)?,
        nombres: r.get(1)?,
        apellidos: r.get(2)?,
        nombre_completo: format!("{} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?)
            .trim()
            .to_string(),
        curp: r.get(3)?,
        fecha_nacimiento: r.get(4)?,
        sexo: r.get(5)?,
        tutor_nombre: r.get(6)?,
        tutor_telefono: r.get(7)?,
        tutor_email: r.get(8)?,
        direccion: r.get(9)?,
        notas: r.get(10)?,
        discapacidad: r.get(11)?,
        consentimiento_biometrico: r.get::<_, i64>(12)? != 0,
        activo: r.get::<_, i64>(13)? != 0,
        classroom_id: None,
        enrollment_id: None,
        enrolled_at: None,
        face_count: 0,
        created_at: r.get(14)?,
        pca: None,
    })
}

fn face_count(conn: &Connection, student_id: i64) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM face_templates WHERE student_id = ?1",
        params![student_id],
        |r| r.get(0),
    )?)
}

fn get_pca(conn: &Connection, student_id: i64, ciclo: &str) -> AppResult<Option<Pca>> {
    Ok(conn
        .query_row(
            "SELECT student_id, ciclo_escolar, diagnostico, apoyos, ajustes, metas, updated_at
             FROM student_pca WHERE student_id = ?1 AND ciclo_escolar = ?2",
            params![student_id, ciclo],
            |r| {
                Ok(Pca {
                    student_id: r.get(0)?,
                    ciclo_escolar: r.get(1)?,
                    diagnostico: r.get(2)?,
                    apoyos: r.get(3)?,
                    ajustes: r.get(4)?,
                    metas: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            },
        )
        .optional()?)
}

pub fn get_student(conn: &Connection, actor: &UserInfo, student_id: i64) -> AppResult<Student> {
    let mut student = conn
        .query_row(
            &format!("SELECT {STUDENT_COLS} FROM students s WHERE s.id = ?1"),
            params![student_id],
            map_student_base,
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound("Alumno no encontrado.".into()))?;

    let enrollment: Option<(i64, i64, String, bool)> = conn
        .query_row(
            "SELECT id, classroom_id, fecha_inscripcion, activo FROM enrollments
             WHERE student_id = ?1 ORDER BY activo DESC, id DESC LIMIT 1",
            params![student_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0)),
        )
        .optional()?;
    if let Some((eid, cid, fecha, _activo)) = enrollment {
        student.enrollment_id = Some(eid);
        student.classroom_id = Some(cid);
        student.enrolled_at = Some(fecha);
        if actor.rol == ROL_DOCENTE {
            let c = get_classroom(conn, cid)?;
            require_view_classroom(actor, &c)?;
        }
    } else if actor.rol == ROL_DOCENTE {
        return Err(AppError::Forbidden("Este alumno no pertenece a tus grupos.".into()));
    }
    student.face_count = face_count(conn, student_id)?;
    let school = get_school(conn)?;
    student.pca = get_pca(conn, student_id, &school.ciclo_escolar)?;
    Ok(student)
}

pub fn list_students(
    conn: &Connection,
    actor: &UserInfo,
    classroom_id: i64,
    include_inactive: bool,
) -> AppResult<Vec<Student>> {
    let classroom = get_classroom(conn, classroom_id)?;
    require_view_classroom(actor, &classroom)?;
    if include_inactive && actor.rol == ROL_SECRETARIA {
        return Err(AppError::Forbidden("Secretaría solo puede consultar alumnos activos.".into()));
    }
    let sql = format!(
        "SELECT {STUDENT_COLS}, e.id, e.classroom_id, e.fecha_inscripcion,
                (SELECT COUNT(*) FROM face_templates f WHERE f.student_id = s.id)
         FROM students s JOIN enrollments e ON e.student_id = s.id
         WHERE e.classroom_id = ?1 AND (?2 = 1 OR (e.activo = 1 AND s.activo = 1))
         ORDER BY s.apellidos COLLATE NOCASE, s.nombres COLLATE NOCASE, s.id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![classroom_id, include_inactive as i64], |r| {
        let mut s = map_student_base(r)?;
        s.enrollment_id = Some(r.get(15)?);
        s.classroom_id = Some(r.get(16)?);
        s.enrolled_at = Some(r.get(17)?);
        s.face_count = r.get(18)?;
        Ok(s)
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn normalize_input(conn: &Connection, input: &StudentInput, exclude_id: Option<i64>) -> AppResult<StudentInput> {
    let nombres = input.nombres.trim().to_string();
    let apellidos = input.apellidos.trim().to_string();
    if nombres.is_empty() || apellidos.is_empty() {
        return Err(AppError::BadRequest("Nombres y apellidos son obligatorios.".into()));
    }
    if nombres.chars().count() > 80 || apellidos.chars().count() > 80 {
        return Err(AppError::BadRequest("Nombres o apellidos demasiado largos.".into()));
    }
    if nombres.chars().any(|c| c.is_control()) || apellidos.chars().any(|c| c.is_control()) {
        return Err(AppError::BadRequest("Nombres y apellidos no deben contener caracteres de control.".into()));
    }
    let curp = match input.curp.as_deref().map(|s| s.trim().to_uppercase()) {
        Some(c) if !c.is_empty() => {
            if c.chars().count() != 18 || !c.chars().all(|ch| ch.is_ascii_alphanumeric()) {
                return Err(AppError::BadRequest("La CURP debe tener 18 caracteres alfanuméricos.".into()));
            }
            let taken: i64 = conn.query_row(
                "SELECT COUNT(*) FROM students WHERE upper(curp) = ?1 AND (?2 IS NULL OR id <> ?2)",
                params![c, exclude_id],
                |r| r.get(0),
            )?;
            if taken > 0 {
                return Err(AppError::Conflict("Ya existe un alumno registrado con esa CURP.".into()));
            }
            Some(c)
        }
        _ => None,
    };
    let fecha_nacimiento = match input.fecha_nacimiento.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(f) => {
            let d = validate_date(f)?;
            if d > chrono::Local::now().date_naive() {
                return Err(AppError::BadRequest("La fecha de nacimiento no puede ser futura.".into()));
            }
            Some(f.to_string())
        }
    };
    let sexo = match input.sexo.as_deref().map(str::trim).unwrap_or("") {
        "" => None,
        "M" | "F" | "X" => input.sexo.as_ref().map(|s| s.trim().to_string()),
        _ => return Err(AppError::BadRequest("Sexo inválido (usa M, F o X).".into())),
    };
    let check_len = |label: &str, value: &str, max: usize| -> AppResult<()> {
        if value.chars().count() > max {
            Err(AppError::BadRequest(format!("{label} excede {max} caracteres.")))
        } else {
            Ok(())
        }
    };
    check_len("El nombre del tutor", input.tutor_nombre.trim(), 140)?;
    check_len("El teléfono", input.tutor_telefono.trim(), 40)?;
    check_len("El correo", input.tutor_email.trim(), 140)?;
    check_len("La dirección", input.direccion.trim(), 300)?;
    check_len("Las notas", input.notas.trim(), 2000)?;
    check_len("La condición o diagnóstico", input.discapacidad.trim(), 1000)?;
    let single_line_fields = [
        ("El nombre del tutor", input.tutor_nombre.trim()),
        ("El teléfono", input.tutor_telefono.trim()),
        ("El correo", input.tutor_email.trim()),
        ("La dirección", input.direccion.trim()),
    ];
    for (label, value) in single_line_fields {
        if value.chars().any(|c| c.is_control()) {
            return Err(AppError::BadRequest(format!("{label} contiene caracteres de control no permitidos.")));
        }
    }
    let multiline_fields = [
        ("Las notas", input.notas.trim()),
        ("La condición o diagnóstico", input.discapacidad.trim()),
    ];
    for (label, value) in multiline_fields {
        if value.chars().any(|c| c.is_control() && c != '\n' && c != '\t' && c != '\r') {
            return Err(AppError::BadRequest(format!("{label} contiene caracteres de control no permitidos.")));
        }
    }

    Ok(StudentInput {
        nombres,
        apellidos,
        curp,
        fecha_nacimiento,
        sexo,
        tutor_nombre: input.tutor_nombre.trim().to_string(),
        tutor_telefono: input.tutor_telefono.trim().to_string(),
        tutor_email: input.tutor_email.trim().to_string(),
        direccion: input.direccion.trim().to_string(),
        notas: input.notas.trim().to_string(),
        discapacidad: input.discapacidad.trim().to_string(),
        consentimiento_biometrico: input.consentimiento_biometrico,
    })
}

pub fn create_student(
    conn: &Connection,
    actor: &UserInfo,
    classroom_id: i64,
    input: &StudentInput,
) -> AppResult<Student> {
    let classroom = get_classroom(conn, classroom_id)?;
    match actor.rol.as_str() {
        ROL_DIRECTOR | ROL_SUBDIRECTOR => {}
        ROL_DOCENTE => require_manage_classroom(actor, &classroom)?,
        ROL_SECRETARIA => {
            if !classroom.activo {
                return Err(AppError::BadRequest("El grupo está inactivo; no admite inscripciones.".into()));
            }
        }
        _ => return Err(AppError::Forbidden("Sin permiso para inscribir alumnos.".into())),
    }
    if !classroom.activo {
        return Err(AppError::BadRequest("El grupo está inactivo; no admite inscripciones.".into()));
    }
    let school = get_school(conn)?;
    if classroom.ciclo_escolar != school.ciclo_escolar {
        return Err(AppError::BadRequest(
            "El grupo pertenece a un ciclo escolar cerrado; no admite inscripciones.".into(),
        ));
    }
    let data = normalize_input(conn, input, None)?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO students(nombres, apellidos, curp, fecha_nacimiento, sexo, tutor_nombre, tutor_telefono,
           tutor_email, direccion, notas, discapacidad, consentimiento_biometrico, activo, created_at, created_by)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,1,?13,?14)",
        params![
            data.nombres,
            data.apellidos,
            data.curp,
            data.fecha_nacimiento,
            data.sexo,
            data.tutor_nombre,
            data.tutor_telefono,
            data.tutor_email,
            data.direccion,
            data.notas,
            data.discapacidad,
            data.consentimiento_biometrico as i64,
            now_iso(),
            actor.id
        ],
    )?;
    let sid = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO enrollments(student_id, classroom_id, ciclo_escolar, fecha_inscripcion, activo, created_by)
         VALUES (?1,?2,?3,?4,1,?5)",
        params![sid, classroom_id, classroom.ciclo_escolar, today_local(), actor.id],
    )?;
    tx.commit()?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "alumno_inscrito",
        Some("alumno"),
        Some(&sid.to_string()),
        &format!("grupo={} ({})", classroom.nombre, classroom_id),
    )?;
    get_student(conn, actor, sid)
}

pub fn update_student(
    conn: &Connection,
    actor: &UserInfo,
    student_id: i64,
    input: &StudentInput,
) -> AppResult<Student> {
    let before = get_student(conn, actor, student_id)?;
    if actor.rol == ROL_SECRETARIA {
        return Err(AppError::Forbidden("Secretaría solo puede inscribir y consultar; no editar datos del alumno.".into()));
    }
    if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        return Err(AppError::Forbidden("Sin permiso para editar alumnos.".into()));
    }
    if actor.rol == ROL_DOCENTE {
        let Some(cid) = before.classroom_id else {
            return Err(AppError::Forbidden("El alumno no pertenece a tus grupos.".into()));
        };
        let c = get_classroom(conn, cid)?;
        if !c.activo {
            return Err(AppError::Forbidden("Solo puedes editar alumnos de tus grupos activos.".into()));
        }
        require_manage_classroom(actor, &c)?;
    }
    let data = normalize_input(conn, input, Some(student_id))?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE students SET nombres=?1, apellidos=?2, curp=?3, fecha_nacimiento=?4, sexo=?5,
         tutor_nombre=?6, tutor_telefono=?7, tutor_email=?8, direccion=?9, notas=?10,
         discapacidad=?11, consentimiento_biometrico=?12 WHERE id=?13",
        params![
            data.nombres,
            data.apellidos,
            data.curp,
            data.fecha_nacimiento,
            data.sexo,
            data.tutor_nombre,
            data.tutor_telefono,
            data.tutor_email,
            data.direccion,
            data.notas,
            data.discapacidad,
            data.consentimiento_biometrico as i64,
            student_id
        ],
    )?;
    let revoked_biometrics = before.consentimiento_biometrico && !data.consentimiento_biometrico;
    if revoked_biometrics {
        tx.execute("DELETE FROM face_templates WHERE student_id = ?1", params![student_id])?;
    }
    tx.commit()?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "alumno_actualizado",
        Some("alumno"),
        Some(&student_id.to_string()),
        if revoked_biometrics {
            "Se revocó el consentimiento biométrico y se eliminaron las plantillas faciales."
        } else {
            ""
        },
    )?;
    get_student(conn, actor, student_id)
}

pub fn baja_student(conn: &Connection, actor: &UserInfo, student_id: i64, motivo: &str) -> AppResult<Student> {
    require_academic_lead(actor)?;
    let motivo = motivo.trim();
    if motivo.chars().count() < 3 {
        return Err(AppError::BadRequest("Indica el motivo de la baja (mínimo 3 caracteres).".into()));
    }
    let student = get_student(conn, actor, student_id)?;
    if !student.activo {
        return Err(AppError::BadRequest("El alumno ya está dado de baja.".into()));
    }
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE enrollments SET activo = 0, fecha_baja = ?1, motivo_baja = ?2 WHERE student_id = ?3 AND activo = 1",
        params![today_local(), motivo, student_id],
    )?;
    tx.execute("UPDATE students SET activo = 0 WHERE id = ?1", params![student_id])?;
    // Privacidad: al causar baja se eliminan las plantillas biométricas.
    tx.execute("DELETE FROM face_templates WHERE student_id = ?1", params![student_id])?;
    tx.commit()?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "alumno_baja",
        Some("alumno"),
        Some(&student_id.to_string()),
        &format!("motivo={motivo}; baja lógica, registro conservado"),
    )?;
    get_student(conn, actor, student_id)
}

pub fn get_pca_for(conn: &Connection, actor: &UserInfo, student_id: i64) -> AppResult<Pca> {
    let student = get_student(conn, actor, student_id)?;
    let school = get_school(conn)?;
    Ok(student.pca.unwrap_or(Pca {
        student_id,
        ciclo_escolar: school.ciclo_escolar,
        ..Default::default()
    }))
}

pub fn set_pca(conn: &Connection, actor: &UserInfo, student_id: i64, mut pca: Pca) -> AppResult<Pca> {
    let student = get_student(conn, actor, student_id)?;
    if actor.rol == ROL_SECRETARIA {
        return Err(AppError::Forbidden("Secretaría no puede editar la PCA.".into()));
    }
    if !student.activo {
        return Err(AppError::BadRequest("No se puede editar la PCA de un alumno dado de baja.".into()));
    }
    let Some(cid) = student.classroom_id else {
        return Err(AppError::BadRequest("El alumno no tiene un grupo activo.".into()));
    };
    let classroom = get_classroom(conn, cid)?;
    let school = get_school(conn)?;
    if classroom.ciclo_escolar != school.ciclo_escolar || !classroom.activo {
        return Err(AppError::BadRequest(
            "El alumno no pertenece a un grupo activo del ciclo escolar vigente.".into(),
        ));
    }
    if actor.rol == ROL_DOCENTE {
        require_manage_classroom(actor, &classroom)?;
    }
    for (label, value) in [
        ("diagnóstico", &pca.diagnostico),
        ("apoyos", &pca.apoyos),
        ("ajustes", &pca.ajustes),
        ("metas", &pca.metas),
    ] {
        if value.chars().count() > 4000 {
            return Err(AppError::BadRequest(format!("El campo {label} excede 4000 caracteres.")));
        }
    }
    let ciclo = school.ciclo_escolar;
    conn.execute(
        "INSERT INTO student_pca(student_id, ciclo_escolar, diagnostico, apoyos, ajustes, metas, updated_at, updated_by)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(student_id, ciclo_escolar) DO UPDATE SET
           diagnostico=excluded.diagnostico, apoyos=excluded.apoyos, ajustes=excluded.ajustes,
           metas=excluded.metas, updated_at=excluded.updated_at, updated_by=excluded.updated_by",
        params![
            student_id,
            ciclo,
            pca.diagnostico.trim(),
            pca.apoyos.trim(),
            pca.ajustes.trim(),
            pca.metas.trim(),
            now_iso(),
            actor.id
        ],
    )?;
    audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "pca_actualizada",
        Some("alumno"),
        Some(&student_id.to_string()),
        &format!("ciclo={ciclo}"),
    )?;
    pca.student_id = student_id;
    pca.ciclo_escolar = ciclo;
    pca.updated_at = Some(now_iso());
    Ok(pca)
}
