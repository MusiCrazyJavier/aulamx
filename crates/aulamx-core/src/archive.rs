// SPDX-License-Identifier: GPL-3.0-or-later
//! Archivo escolar cifrado y visor bajo demanda.
//!
//! Cada cierre de ciclo con alumnos que egresan crea un archivo `.aulamxarch`
//! **fuera** de la base activa. El archivo es una base SQLite/SQLCipher con su
//! propia clave aleatoria de 256 bits; esa clave se envuelve con la DEK de la
//! instalación y se registra en la tabla `archives` de la base activa.
//!
//! La base activa solo conserva el registro (nombre, ciclo, conteos y llave
//! envuelta). El contenido se abre en modo solo lectura cuando el visor lo pide
//! y se cierra inmediatamente; nunca se adjunta a la base activa.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::backup::archive_dir;
use crate::crypto::{
    b64d, b64e, decrypt_xchacha, encrypt_xchacha, hkdf32, random_array, random_hex, sha256_hex, Dek, NONCE_LEN,
};
use crate::db::{configure_connection, get_school, now_iso};
use crate::error::{AppError, AppResult};
use crate::fsutil::{self, ensure_private_dir, is_safe_component, set_private_file};
use crate::models::{AttendanceSummary, Pca, Period, SchoolConfig};
use zeroize::Zeroizing;

pub const ARCHIVE_FORMAT: &str = "aulamx-archive-v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveInfo {
    pub id: i64,
    pub archive_uid: String,
    pub ciclo_escolar: String,
    pub label: String,
    pub filename: String,
    pub created_at: String,
    pub students_count: i64,
    pub classrooms_count: i64,
    pub size_bytes: i64,
    pub sha256: String,
    /// `true` si el archivo se encuentra en `archives/` o en la carpeta de respaldos.
    pub disponible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveStudentSummary {
    pub id: i64,
    pub nombre_completo: String,
    pub curp: Option<String>,
    pub ciclo_escolar: String,
    pub nivel: String,
    pub grado: i64,
    pub classroom_nombre: String,
    pub motivo: String,
    pub fecha_egreso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveStudent {
    pub id: i64,
    pub nombres: String,
    pub apellidos: String,
    pub nombre_completo: String,
    pub curp: Option<String>,
    pub fecha_nacimiento: Option<String>,
    pub sexo: Option<String>,
    pub tutor_nombre: String,
    pub tutor_telefono: String,
    pub tutor_email: String,
    pub direccion: String,
    pub notas: String,
    pub discapacidad: String,
    pub classroom_nombre: String,
    pub nivel: String,
    pub grado: i64,
    pub teacher_name: Option<String>,
    pub ciclo_escolar: String,
    pub motivo: String,
    pub fecha_egreso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveGradeRow {
    pub item_id: i64,
    pub item_nombre: String,
    pub campo: String,
    pub tipo: String,
    pub acreditable: bool,
    pub periodo: i64,
    pub calificacion: Option<i64>,
    pub nivel: Option<String>,
    pub observacion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveAttendanceRow {
    pub fecha: String,
    pub estado: String,
    pub observacion: String,
    pub metodo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveStudentDetail {
    pub student: ArchiveStudent,
    pub school_name: String,
    pub cct: String,
    pub ciclo_escolar: String,
    pub periods: Vec<Period>,
    pub grades: Vec<ArchiveGradeRow>,
    pub attendance: Vec<ArchiveAttendanceRow>,
    pub attendance_summary: AttendanceSummary,
    pub pca: Option<Pca>,
}

#[derive(Debug, Clone)]
pub struct BuiltArchive {
    pub archive_uid: String,
    pub filename: String,
    pub students_count: i64,
    pub classrooms_count: i64,
    pub size_bytes: i64,
    pub sha256: String,
    pub key_nonce_b64: String,
    pub wrapped_key_b64: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
struct RegistryRow {
    id: i64,
    archive_uid: String,
    ciclo_escolar: String,
    label: String,
    filename: String,
    created_at: String,
    students_count: i64,
    classrooms_count: i64,
    size_bytes: i64,
    sha256: String,
    key_nonce_b64: String,
    wrapped_key_b64: String,
}

fn wrap_key(main_dek: &Dek, archive_uid: &str, archive_key: &Dek) -> AppResult<(String, String)> {
    let key = hkdf32(main_dek.as_bytes(), archive_uid.as_bytes(), b"aulamx-archive-key-v1");
    let nonce = random_array::<NONCE_LEN>();
    let mut aad = b"aulamx-archive-v1|".to_vec();
    aad.extend_from_slice(archive_uid.as_bytes());
    let ct = encrypt_xchacha(&key, &nonce, archive_key.as_bytes(), &aad)?;
    Ok((b64e(&nonce), b64e(&ct)))
}

fn unwrap_key(main_dek: &Dek, archive_uid: &str, nonce_b64: &str, wrapped_b64: &str) -> AppResult<Dek> {
    let nonce_vec = b64d(nonce_b64).map_err(|_| AppError::MasterInvalid)?;
    let nonce: [u8; NONCE_LEN] = nonce_vec.try_into().map_err(|_| AppError::MasterInvalid)?;
    let ct = b64d(wrapped_b64).map_err(|_| AppError::MasterInvalid)?;
    let key = hkdf32(main_dek.as_bytes(), archive_uid.as_bytes(), b"aulamx-archive-key-v1");
    let mut aad = b"aulamx-archive-v1|".to_vec();
    aad.extend_from_slice(archive_uid.as_bytes());
    let plain = Zeroizing::new(decrypt_xchacha(&key, &nonce, &ct, &aad)?);
    Dek::from_slice(&plain)
}

fn validate_archive_filename(filename: &str) -> AppResult<()> {
    if !is_safe_component(filename, 180) || !filename.ends_with(".aulamxarch") {
        return Err(AppError::BadRequest("El nombre del archivo escolar registrado no es válido.".into()));
    }
    Ok(())
}

fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn archive_meta(conn: &Connection, key: &str) -> AppResult<String> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| r.get(0))
        .optional()?
        .unwrap_or_default())
}

/// Crea un archivo `.aulamxarch` con los alumnos indicados. Se llama antes de
/// eliminarlos de la base activa, dentro del flujo de cierre de ciclo.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_archive(
    data_dir: &Path,
    main_dek: &Dek,
    school: &SchoolConfig,
    periods: &[Period],
    closed_by: &str,
    conn: &Connection,
    egresados: &[(i64, String)],
) -> AppResult<BuiltArchive> {
    let archive_uid = random_hex(8);
    let dir = archive_dir(data_dir);
    ensure_private_dir(&dir)?;
    let stamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let cycle_slug: String = school
        .ciclo_escolar
        .chars()
        .take(24)
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let filename = format!("archivo-{cycle_slug}-{stamp}-{archive_uid}.aulamxarch");
    validate_archive_filename(&filename)?;
    let tmp_path = dir.join(format!(".tmp-{archive_uid}.db"));
    let _ = fs::remove_file(&tmp_path);

    let archive_key = Dek::generate();
    let arc = Connection::open(&tmp_path)?;
    let _ = set_private_file(&tmp_path);
    configure_connection(&arc, &archive_key)?;
    arc.execute_batch(
        "PRAGMA journal_mode = DELETE;
         PRAGMA synchronous = FULL;
         PRAGMA secure_delete = ON;
         CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         CREATE TABLE students (
           id INTEGER PRIMARY KEY,
           nombres TEXT NOT NULL, apellidos TEXT NOT NULL, curp TEXT,
           fecha_nacimiento TEXT, sexo TEXT,
           tutor_nombre TEXT NOT NULL DEFAULT '', tutor_telefono TEXT NOT NULL DEFAULT '',
           tutor_email TEXT NOT NULL DEFAULT '', direccion TEXT NOT NULL DEFAULT '',
           notas TEXT NOT NULL DEFAULT '', discapacidad TEXT NOT NULL DEFAULT '',
           classroom_id INTEGER NOT NULL, classroom_nombre TEXT NOT NULL,
           nivel TEXT NOT NULL, grado INTEGER NOT NULL, teacher_name TEXT,
           ciclo_escolar TEXT NOT NULL, motivo TEXT NOT NULL, fecha_egreso TEXT NOT NULL,
           pca_json TEXT
         );
         CREATE TABLE grades (
           student_id INTEGER NOT NULL, item_id INTEGER NOT NULL, item_nombre TEXT NOT NULL,
           campo TEXT NOT NULL, tipo TEXT NOT NULL, acreditable INTEGER NOT NULL,
           periodo INTEGER NOT NULL, calificacion INTEGER, nivel TEXT,
           observacion TEXT NOT NULL DEFAULT '',
           PRIMARY KEY (student_id, item_id, periodo)
         );
         CREATE TABLE attendance (
           student_id INTEGER NOT NULL, fecha TEXT NOT NULL, estado TEXT NOT NULL,
           observacion TEXT NOT NULL DEFAULT '', metodo TEXT NOT NULL,
           PRIMARY KEY (student_id, fecha)
         );",
    )?;

    let closed_at = now_iso();
    let meta_rows = [
        ("format", ARCHIVE_FORMAT.to_string()),
        ("archive_uid", archive_uid.clone()),
        ("school_name", school.nombre.clone()),
        ("cct", school.cct.clone()),
        ("ciclo_escolar", school.ciclo_escolar.clone()),
        ("closed_at", closed_at.clone()),
        ("closed_by", closed_by.to_string()),
        ("periods_json", serde_json::to_string(periods)?),
        ("school_json", serde_json::to_string(school)?),
    ];
    {
        let mut stmt = arc.prepare("INSERT INTO meta(key, value) VALUES (?1, ?2)")?;
        for (k, v) in &meta_rows {
            stmt.execute(params![k, v])?;
        }
    }

    let mut classrooms = std::collections::BTreeSet::new();
    let fecha_egreso = chrono::Local::now().format("%Y-%m-%d").to_string();
    let tx = arc.unchecked_transaction()?;
    for (student_id, motivo) in egresados {
        let row = conn
            .query_row(
                "SELECT s.id, s.nombres, s.apellidos, s.curp, s.fecha_nacimiento, s.sexo,
                        s.tutor_nombre, s.tutor_telefono, s.tutor_email, s.direccion, s.notas, s.discapacidad,
                        e.classroom_id, c.nombre, c.nivel, c.grado, u.nombre, c.ciclo_escolar,
                        COALESCE(p.diagnostico,''), COALESCE(p.apoyos,''), COALESCE(p.ajustes,''),
                        COALESCE(p.metas,''), p.updated_at
                 FROM students s
                 JOIN enrollments e ON e.student_id = s.id AND e.activo = 1 AND e.ciclo_escolar = ?2
                 JOIN classrooms c ON c.id = e.classroom_id
                 LEFT JOIN users u ON u.id = c.teacher_id
                 LEFT JOIN student_pca p ON p.student_id = s.id AND p.ciclo_escolar = e.ciclo_escolar
                 WHERE s.id = ?1",
                params![student_id, school.ciclo_escolar],
                |r| {
                    let diag: String = r.get(18)?;
                    let apoyos: String = r.get(19)?;
                    let ajustes: String = r.get(20)?;
                    let metas: String = r.get(21)?;
                    let pca_updated: Option<String> = r.get(22)?;
                    let pca = if diag.trim().is_empty() && apoyos.trim().is_empty() && ajustes.trim().is_empty() && metas.trim().is_empty() {
                        None
                    } else {
                        Some(Pca {
                            student_id: r.get(0)?,
                            ciclo_escolar: r.get(17)?,
                            diagnostico: diag,
                            apoyos,
                            ajustes,
                            metas,
                            updated_at: pca_updated,
                        })
                    };
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, String>(8)?,
                        r.get::<_, String>(9)?,
                        r.get::<_, String>(10)?,
                        r.get::<_, String>(11)?,
                        r.get::<_, i64>(12)?,
                        r.get::<_, String>(13)?,
                        r.get::<_, String>(14)?,
                        r.get::<_, i64>(15)?,
                        r.get::<_, Option<String>>(16)?,
                        r.get::<_, String>(17)?,
                        pca,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| AppError::BadRequest(format!("El alumno {student_id} no tiene inscripción activa en el ciclo actual.")))?;
        let pca_json = row.18.as_ref().map(serde_json::to_string).transpose()?;
        tx.execute(
            "INSERT INTO students(id, nombres, apellidos, curp, fecha_nacimiento, sexo, tutor_nombre, tutor_telefono,
               tutor_email, direccion, notas, discapacidad, classroom_id, classroom_nombre, nivel, grado, teacher_name,
               ciclo_escolar, motivo, fecha_egreso, pca_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21)",
            params![
                row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8, row.9, row.10, row.11,
                row.12, row.13, row.14, row.15, row.16, row.17, motivo, fecha_egreso, pca_json
            ],
        )?;
        classrooms.insert(row.12);
        {
            let mut stmt = conn.prepare(
                "SELECT g.item_id, i.nombre, i.campo, i.tipo, i.acreditable, g.periodo, g.calificacion, g.nivel, g.observacion
                 FROM grades g JOIN curriculum_items i ON i.id = g.item_id
                 WHERE g.student_id = ?1 ORDER BY i.orden, g.periodo",
            )?;
            let rows = stmt.query_map(params![row.0], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, String>(8)?,
                ))
            })?;
            for g in rows {
                let (item_id, item_nombre, campo, tipo, acreditable, periodo, cal, nivel, obs) = g?;
                tx.execute(
                    "INSERT INTO grades(student_id, item_id, item_nombre, campo, tipo, acreditable, periodo, calificacion, nivel, observacion)
                     VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                    params![row.0, item_id, item_nombre, campo, tipo, acreditable, periodo, cal, nivel, obs],
                )?;
            }
        }
        {
            let mut stmt = conn.prepare(
                "SELECT s.fecha, r.estado, r.observacion, r.metodo
                 FROM attendance_records r JOIN attendance_sessions s ON s.id = r.session_id
                 WHERE r.student_id = ?1 ORDER BY s.fecha",
            )?;
            let rows = stmt.query_map(params![row.0], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?))
            })?;
            for a in rows {
                let (fecha, estado, obs, metodo) = a?;
                tx.execute(
                    "INSERT INTO attendance(student_id, fecha, estado, observacion, metodo) VALUES (?1,?2,?3,?4,?5)",
                    params![row.0, fecha, estado, obs, metodo],
                )?;
            }
        }
    }
    let students_count = egresados.len() as i64;
    let classrooms_count = classrooms.len() as i64;
    tx.execute("INSERT INTO meta(key, value) VALUES ('students_count', ?1)", params![students_count.to_string()])?;
    tx.execute("INSERT INTO meta(key, value) VALUES ('classrooms_count', ?1)", params![classrooms_count.to_string()])?;
    tx.commit()?;
    drop(arc);

    let final_path = dir.join(&filename);
    fs::rename(&tmp_path, &final_path)?;
    let _ = set_private_file(&final_path);

    // Verifica el archivo recién creado antes de que el cierre elimine a los
    // egresados de la base activa.
    let verify_result = (|| -> AppResult<()> {
        let check = Connection::open_with_flags(&final_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        configure_connection(&check, &archive_key)?;
        let _ = check.execute_batch("PRAGMA query_only = ON;");
        let integrity: String = check.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if !integrity.eq_ignore_ascii_case("ok") {
            return Err(AppError::Internal(format!("El archivo escolar no pasó la verificación de integridad: {integrity}")));
        }
        if archive_meta(&check, "format")? != ARCHIVE_FORMAT {
            return Err(AppError::Internal("El archivo escolar no tiene el formato esperado.".into()));
        }
        let n: i64 = check.query_row("SELECT COUNT(*) FROM students", [], |r| r.get(0))?;
        let groups: i64 = check.query_row("SELECT COUNT(DISTINCT classroom_id) FROM students", [], |r| r.get(0))?;
        if n != students_count || groups != classrooms_count {
            return Err(AppError::Internal("El archivo escolar no coincide con los alumnos que se van a archivar.".into()));
        }
        Ok(())
    })();
    if let Err(e) = verify_result {
        let _ = fs::remove_file(&final_path);
        return Err(e);
    }

    let bytes = fs::read(&final_path)?;
    if bytes.starts_with(b"SQLite format 3\0") {
        let _ = fs::remove_file(&final_path);
        return Err(AppError::Internal("El archivo escolar se escribió sin cifrar.".into()));
    }
    let size_bytes = bytes.len() as i64;
    let sha256 = sha256_hex(&bytes);
    let (key_nonce_b64, wrapped_key_b64) = wrap_key(main_dek, &archive_uid, &archive_key)?;

    Ok(BuiltArchive {
        archive_uid,
        filename,
        students_count,
        classrooms_count,
        size_bytes,
        sha256,
        key_nonce_b64,
        wrapped_key_b64,
    })
}

fn registry_row(conn: &Connection, id: i64) -> AppResult<RegistryRow> {
    conn.query_row(
        "SELECT id, archive_uid, ciclo_escolar, label, filename, created_at, students_count, classrooms_count,
                size_bytes, sha256, key_nonce_b64, wrapped_key_b64
         FROM archives WHERE id = ?1",
        params![id],
        |r| {
            Ok(RegistryRow {
                id: r.get(0)?,
                archive_uid: r.get(1)?,
                ciclo_escolar: r.get(2)?,
                label: r.get(3)?,
                filename: r.get(4)?,
                created_at: r.get(5)?,
                students_count: r.get(6)?,
                classrooms_count: r.get(7)?,
                size_bytes: r.get(8)?,
                sha256: r.get(9)?,
                key_nonce_b64: r.get(10)?,
                wrapped_key_b64: r.get(11)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Archivo escolar no encontrado.".into()))
}

fn resolve_archive_path(data_dir: &Path, school: &SchoolConfig, filename: &str) -> Option<PathBuf> {
    if validate_archive_filename(filename).is_err() {
        return None;
    }
    let primary = archive_dir(data_dir).join(filename);
    if primary.is_file() && !fsutil::is_symlink(&primary) {
        return Some(primary);
    }
    let backup_dir = match school.backup_dir.as_deref().map(str::trim) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => data_dir.join("backups"),
    };
    let secondary = backup_dir.join("archives").join(filename);
    if secondary.is_file() && !fsutil::is_symlink(&secondary) {
        return Some(secondary);
    }
    None
}

/// Lista los archivos registrados en la base activa (solo metadatos; no los abre).
pub fn list_archives(conn: &Connection, data_dir: &Path, school: &SchoolConfig) -> AppResult<Vec<ArchiveInfo>> {
    let mut stmt = conn.prepare(
        "SELECT id, archive_uid, ciclo_escolar, label, filename, created_at, students_count, classrooms_count,
                size_bytes, sha256
         FROM archives ORDER BY created_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ArchiveInfo {
            id: r.get(0)?,
            archive_uid: r.get(1)?,
            ciclo_escolar: r.get(2)?,
            label: r.get(3)?,
            filename: r.get(4)?,
            created_at: r.get(5)?,
            students_count: r.get(6)?,
            classrooms_count: r.get(7)?,
            size_bytes: r.get(8)?,
            sha256: r.get(9)?,
            disponible: false,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        let mut info = row?;
        info.disponible = resolve_archive_path(data_dir, school, &info.filename).is_some();
        out.push(info);
    }
    Ok(out)
}

fn open_archive_by_id(
    conn: &Connection,
    data_dir: &Path,
    school: &SchoolConfig,
    dek: &Dek,
    id: i64,
) -> AppResult<(Connection, RegistryRow)> {
    let row = registry_row(conn, id)?;
    validate_archive_filename(&row.filename)?;
    let path = resolve_archive_path(data_dir, school, &row.filename).ok_or_else(|| {
        AppError::NotFound(format!(
            "El archivo físico {} no está en la carpeta de archivos ni en la de respaldos. Restaura la carpeta archives junto con el respaldo.",
            row.filename
        ))
    })?;
    // Comprueba que el archivo físico sea el registrado (tamaño y SHA-256)
    // antes de descifrarlo.
    if row.size_bytes <= 0 || row.sha256.len() != 64 || !row.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::BadRequest("El registro del archivo escolar está incompleto o es inválido.".into()));
    }
    let raw = fsutil::read_regular_limited(&path, 512 * 1024 * 1024)?;
    if raw.len() as i64 != row.size_bytes || !sha256_hex(&raw).eq_ignore_ascii_case(&row.sha256) {
        return Err(AppError::BadRequest(
            "El archivo escolar físico no coincide con la huella registrada; puede estar dañado o haber sido alterado.".into(),
        ));
    }
    drop(raw);
    let key = unwrap_key(dek, &row.archive_uid, &row.key_nonce_b64, &row.wrapped_key_b64)?;
    let arc = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| AppError::Internal(format!("no se pudo abrir el archivo escolar: {e}")))?;
    configure_connection(&arc, &key)?;
    let _ = arc.execute_batch("PRAGMA query_only = ON;");
    let format = archive_meta(&arc, "format")?;
    if format != ARCHIVE_FORMAT {
        return Err(AppError::BadRequest("El archivo escolar tiene un formato no reconocido.".into()));
    }
    Ok((arc, row))
}

/// Busca alumnos dentro de un archivo escolar. Abre el archivo solo durante la consulta.
pub fn archive_students(
    conn: &Connection,
    data_dir: &Path,
    school: &SchoolConfig,
    dek: &Dek,
    archive_id: i64,
    query: &str,
) -> AppResult<Vec<ArchiveStudentSummary>> {
    let (arc, row) = open_archive_by_id(conn, data_dir, school, dek, archive_id)?;
    let q = query.trim().to_lowercase();
    if q.chars().count() > 100 {
        return Err(AppError::BadRequest("La búsqueda en el archivo excede 100 caracteres.".into()));
    }
    let like = format!("%{}%", escape_like(&q));
    let mut stmt = arc.prepare(
        "SELECT id, nombres, apellidos, curp, ciclo_escolar, nivel, grado, classroom_nombre, motivo, fecha_egreso
         FROM students
         WHERE ?1 = '' OR lower(nombres || ' ' || apellidos) LIKE ?2 ESCAPE '\\' OR lower(COALESCE(curp,'')) LIKE ?2 ESCAPE '\\'
         ORDER BY apellidos COLLATE NOCASE, nombres COLLATE NOCASE, id",
    )?;
    let rows = stmt.query_map(params![q, like], |r| {
        let nombres: String = r.get(1)?;
        let apellidos: String = r.get(2)?;
        Ok(ArchiveStudentSummary {
            id: r.get(0)?,
            nombre_completo: format!("{nombres} {apellidos}").trim().to_string(),
            curp: r.get(3)?,
            ciclo_escolar: r.get(4)?,
            nivel: r.get(5)?,
            grado: r.get(6)?,
            classroom_nombre: r.get(7)?,
            motivo: r.get(8)?,
            fecha_egreso: r.get(9)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    drop(stmt);
    drop(arc);
    let _ = row;
    Ok(out)
}

/// Devuelve la ficha completa y de solo lectura de un alumno archivado.
pub fn archive_student_detail(
    conn: &Connection,
    data_dir: &Path,
    school: &SchoolConfig,
    dek: &Dek,
    archive_id: i64,
    student_id: i64,
) -> AppResult<ArchiveStudentDetail> {
    let (arc, _row) = open_archive_by_id(conn, data_dir, school, dek, archive_id)?;
    let school_name = archive_meta(&arc, "school_name")?;
    let cct = archive_meta(&arc, "cct")?;
    let ciclo_escolar = archive_meta(&arc, "ciclo_escolar")?;
    let periods: Vec<Period> = serde_json::from_str(&archive_meta(&arc, "periods_json")?).unwrap_or_default();

    let student = arc
        .query_row(
            "SELECT id, nombres, apellidos, curp, fecha_nacimiento, sexo, tutor_nombre, tutor_telefono,
                    tutor_email, direccion, notas, discapacidad, classroom_nombre, nivel, grado, teacher_name,
                    ciclo_escolar, motivo, fecha_egreso, pca_json
             FROM students WHERE id = ?1",
            params![student_id],
            |r| {
                let nombres: String = r.get(1)?;
                let apellidos: String = r.get(2)?;
                let pca_json: Option<String> = r.get(19)?;
                let pca = pca_json.and_then(|j| serde_json::from_str::<Pca>(&j).ok());
                Ok((
                    ArchiveStudent {
                        id: r.get(0)?,
                        nombres: nombres.clone(),
                        apellidos: apellidos.clone(),
                        nombre_completo: format!("{nombres} {apellidos}").trim().to_string(),
                        curp: r.get(3)?,
                        fecha_nacimiento: r.get(4)?,
                        sexo: r.get(5)?,
                        tutor_nombre: r.get(6)?,
                        tutor_telefono: r.get(7)?,
                        tutor_email: r.get(8)?,
                        direccion: r.get(9)?,
                        notas: r.get(10)?,
                        discapacidad: r.get(11)?,
                        classroom_nombre: r.get(12)?,
                        nivel: r.get(13)?,
                        grado: r.get(14)?,
                        teacher_name: r.get(15)?,
                        ciclo_escolar: r.get(16)?,
                        motivo: r.get(17)?,
                        fecha_egreso: r.get(18)?,
                    },
                    pca,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound("Alumno no encontrado en el archivo escolar.".into()))?;
    let (student, pca) = student;

    let grades = {
        let mut stmt = arc.prepare(
            "SELECT item_id, item_nombre, campo, tipo, acreditable, periodo, calificacion, nivel, observacion
             FROM grades WHERE student_id = ?1 ORDER BY item_id, periodo",
        )?;
        let rows = stmt.query_map(params![student_id], |r| {
            Ok(ArchiveGradeRow {
                item_id: r.get(0)?,
                item_nombre: r.get(1)?,
                campo: r.get(2)?,
                tipo: r.get(3)?,
                acreditable: r.get::<_, i64>(4)? != 0,
                periodo: r.get(5)?,
                calificacion: r.get(6)?,
                nivel: r.get(7)?,
                observacion: r.get(8)?,
            })
        })?;
        let mut v = Vec::new();
        for r in rows {
            v.push(r?);
        }
        v
    };
    let attendance = {
        let mut stmt = arc.prepare(
            "SELECT fecha, estado, observacion, metodo FROM attendance WHERE student_id = ?1 ORDER BY fecha",
        )?;
        let rows = stmt.query_map(params![student_id], |r| {
            Ok(ArchiveAttendanceRow {
                fecha: r.get(0)?,
                estado: r.get(1)?,
                observacion: r.get(2)?,
                metodo: r.get(3)?,
            })
        })?;
        let mut v = Vec::new();
        for r in rows {
            v.push(r?);
        }
        v
    };
    drop(arc);

    let mut summary = AttendanceSummary::default();
    for a in &attendance {
        match a.estado.as_str() {
            "presente" | "retardo" | "justificado" | "ausente" => summary.total += 1,
            _ => {}
        }
        match a.estado.as_str() {
            "presente" => summary.presentes += 1,
            "ausente" => summary.ausentes += 1,
            "retardo" => summary.retardos += 1,
            "justificado" => summary.justificados += 1,
            _ => summary.pendientes += 1,
        }
    }

    Ok(ArchiveStudentDetail {
        student,
        school_name,
        cct,
        ciclo_escolar,
        periods,
        grades,
        attendance,
        attendance_summary: summary,
        pca,
    })
}

/// Comprueba que el archivo físico de un registro exista en `archives/` o en la
/// carpeta de respaldos. No abre ni descifra el archivo.
pub fn archive_file_available(data_dir: &Path, school: &SchoolConfig, filename: &str) -> bool {
    resolve_archive_path(data_dir, school, filename).is_some()
}

/// Devuelve laSchool actual para usar en el visor.
pub fn archive_school(conn: &Connection) -> AppResult<SchoolConfig> {
    get_school(conn)
}
