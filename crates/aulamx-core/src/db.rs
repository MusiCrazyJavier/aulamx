// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
pub use rusqlite::Connection as DbConnection;
use zeroize::Zeroizing;

use crate::catalog::default_eval_mode;
use crate::crypto::{
    generate_password, hash_password, random_hex, CustodianBinding, CustodianBinding as Binding, Dek, KeyWrap, Vault,
};
use crate::custody::{bind_custodian, build_import_code, parse_enrollment_code};
use crate::error::{AppError, AppResult};
use crate::fsutil;
use crate::fsutil::{ensure_private_dir, read_regular_limited, set_private_file, write_private_atomic};
use crate::models::{
    AuthorityInitialCredential, InitialCredential, Period, SchoolConfig, SetupRequest, SetupResponse,
};

pub const DB_FILENAME: &str = "aulamx.db";
pub const VAULT_FILENAME: &str = "vault.json";
pub const SCHEMA_VERSION: i64 = 5;

pub const ROL_DIRECTOR: &str = "director";
pub const ROL_SUBDIRECTOR: &str = "subdirector";
pub const ROL_DOCENTE: &str = "docente";
pub const ROL_SECRETARIA: &str = "secretaria";
pub const ROL_AUTORIDAD: &str = "autoridad";
pub const MAX_AUTORIDADES_ACTIVAS: i64 = 3;

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn today_local() -> String {
    Local::now().date_naive().format("%Y-%m-%d").to_string()
}

pub fn validate_date(s: &str) -> AppResult<NaiveDate> {
    if s.len() > 32 {
        return Err(AppError::BadRequest("Fecha inválida (usa AAAA-MM-DD).".into()));
    }
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| AppError::BadRequest(format!("Fecha inválida (usa AAAA-MM-DD): {s}")))
}

pub fn data_paths(data_dir: &Path) -> (PathBuf, PathBuf) {
    (data_dir.join(DB_FILENAME), data_dir.join(VAULT_FILENAME))
}

pub fn read_vault(data_dir: &Path) -> AppResult<Option<Vault>> {
    let (_, vault_path) = data_paths(data_dir);
    if !vault_path.exists() && !fsutil::is_symlink(&vault_path) {
        return Ok(None);
    }
    let bytes = read_regular_limited(&vault_path, 8 * 1024 * 1024)?;
    let vault: Vault = serde_json::from_slice(&bytes)
        .map_err(|e| AppError::Internal(format!("vault.json ilegible: {e}")))?;
    // Endurece instalaciones existentes creadas con permisos más abiertos.
    let _ = set_private_file(&vault_path);
    Ok(Some(vault))
}

pub fn write_vault(data_dir: &Path, vault: &Vault) -> AppResult<()> {
    ensure_private_dir(data_dir)?;
    let (_, vault_path) = data_paths(data_dir);
    let bytes = serde_json::to_vec_pretty(vault)?;
    write_private_atomic(&vault_path, &bytes)
}

pub fn remove_db_files(data_dir: &Path) {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let p = data_dir.join(format!("{DB_FILENAME}{suffix}"));
        let _ = fs::remove_file(p);
    }
}

/// Configura una conexión SQLCipher con la DEK indicada. La PRAGMA key debe ser
/// la primera instrucción ejecutada sobre la conexión.
pub fn configure_connection(conn: &Connection, dek: &Dek) -> AppResult<()> {
    let hex_key = dek.to_hex();
    let pragmas = Zeroizing::new(format!(
        "PRAGMA key = \"x'{}'\";
         PRAGMA cipher_memory_security = ON;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;
         PRAGMA trusted_schema = OFF;
         PRAGMA busy_timeout = 8000;",
        hex_key.as_str()
    ));
    conn.execute_batch(pragmas.as_str())
        .map_err(|e| AppError::Internal(format!("no se pudo aplicar la clave SQLCipher: {e}")))?;
    // Fuerza la lectura del encabezado para detectar una clave incorrecta de inmediato.
    let _: String = conn
        .query_row("PRAGMA cipher_version", [], |r| r.get(0))
        .map_err(|e| AppError::Internal(format!("SQLCipher no disponible: {e}")))?;
    conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
        .map_err(|_| AppError::MasterInvalid)?;
    Ok(())
}

pub fn open_encrypted(path: &Path, dek: &Dek) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    configure_connection(&conn, dek)?;
    let _ = set_private_file(path);
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA secure_delete = ON;",
    )?;
    // Migración idempotente: las instalaciones existentes reciben las tablas
    // nuevas de archivo y cierre de ciclo al abrir la base.
    init_schema(&conn)?;
    Ok(conn)
}

pub fn open_plain_for_backup(path: &Path) -> AppResult<Connection> {
    let conn = Connection::open(path)?;
    conn.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA synchronous = FULL;")?;
    Ok(conn)
}

pub fn init_schema(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(
        r#"
CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  username TEXT NOT NULL UNIQUE COLLATE NOCASE,
  nombre TEXT NOT NULL,
  rol TEXT NOT NULL CHECK (rol IN ('director','subdirector','docente','secretaria','autoridad')),
  password_hash TEXT NOT NULL,
  activo INTEGER NOT NULL DEFAULT 1,
  must_change_password INTEGER NOT NULL DEFAULT 1,
  valid_from TEXT,
  valid_until TEXT,
  last_login TEXT,
  created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS periods (
  numero INTEGER PRIMARY KEY,
  nombre TEXT NOT NULL,
  inicio TEXT NOT NULL,
  fin TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS classrooms (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  nombre TEXT NOT NULL,
  nivel TEXT NOT NULL,
  grado INTEGER NOT NULL,
  fase INTEGER NOT NULL,
  eval_mode TEXT NOT NULL,
  teacher_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  activo INTEGER NOT NULL DEFAULT 1,
  capacidad INTEGER NOT NULL DEFAULT 30,
  ciclo_escolar TEXT NOT NULL,
  talleres_json TEXT NOT NULL DEFAULT '[]',
  created_at TEXT NOT NULL,
  UNIQUE (nombre, ciclo_escolar)
);
CREATE TABLE IF NOT EXISTS curriculum_items (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  classroom_id INTEGER NOT NULL REFERENCES classrooms(id) ON DELETE CASCADE,
  clave TEXT NOT NULL,
  nombre TEXT NOT NULL,
  campo TEXT NOT NULL,
  tipo TEXT NOT NULL,
  orden INTEGER NOT NULL DEFAULT 0,
  acreditable INTEGER NOT NULL DEFAULT 1,
  activo INTEGER NOT NULL DEFAULT 1,
  UNIQUE (classroom_id, clave)
);
CREATE TABLE IF NOT EXISTS students (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  nombres TEXT NOT NULL,
  apellidos TEXT NOT NULL,
  curp TEXT,
  fecha_nacimiento TEXT,
  sexo TEXT,
  tutor_nombre TEXT NOT NULL DEFAULT '',
  tutor_telefono TEXT NOT NULL DEFAULT '',
  tutor_email TEXT NOT NULL DEFAULT '',
  direccion TEXT NOT NULL DEFAULT '',
  notas TEXT NOT NULL DEFAULT '',
  discapacidad TEXT NOT NULL DEFAULT '',
  consentimiento_biometrico INTEGER NOT NULL DEFAULT 0,
  activo INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_students_curp ON students(curp) WHERE curp IS NOT NULL AND curp <> '';
CREATE TABLE IF NOT EXISTS enrollments (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  classroom_id INTEGER NOT NULL REFERENCES classrooms(id) ON DELETE CASCADE,
  ciclo_escolar TEXT NOT NULL,
  fecha_inscripcion TEXT NOT NULL,
  fecha_baja TEXT,
  motivo_baja TEXT,
  activo INTEGER NOT NULL DEFAULT 1,
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_enroll_active ON enrollments(student_id, ciclo_escolar) WHERE activo = 1;
CREATE INDEX IF NOT EXISTS idx_enroll_classroom ON enrollments(classroom_id, activo);
CREATE TABLE IF NOT EXISTS student_pca (
  student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  ciclo_escolar TEXT NOT NULL,
  diagnostico TEXT NOT NULL DEFAULT '',
  apoyos TEXT NOT NULL DEFAULT '',
  ajustes TEXT NOT NULL DEFAULT '',
  metas TEXT NOT NULL DEFAULT '',
  updated_at TEXT,
  updated_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  PRIMARY KEY (student_id, ciclo_escolar)
);
CREATE TABLE IF NOT EXISTS attendance_sessions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  classroom_id INTEGER NOT NULL REFERENCES classrooms(id) ON DELETE CASCADE,
  fecha TEXT NOT NULL,
  estado TEXT NOT NULL DEFAULT 'abierta' CHECK (estado IN ('abierta','cerrada')),
  metodo TEXT NOT NULL DEFAULT 'manual' CHECK (metodo IN ('manual','facial','mixto')),
  creado_por INTEGER REFERENCES users(id) ON DELETE SET NULL,
  creado_en TEXT NOT NULL,
  cerrado_por INTEGER REFERENCES users(id) ON DELETE SET NULL,
  cerrado_en TEXT,
  UNIQUE (classroom_id, fecha)
);
CREATE TABLE IF NOT EXISTS attendance_records (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  session_id INTEGER NOT NULL REFERENCES attendance_sessions(id) ON DELETE CASCADE,
  student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  estado TEXT NOT NULL DEFAULT 'pendiente' CHECK (estado IN ('pendiente','presente','ausente','retardo','justificado')),
  observacion TEXT NOT NULL DEFAULT '',
  metodo TEXT NOT NULL DEFAULT 'manual' CHECK (metodo IN ('manual','facial')),
  registrado_por INTEGER REFERENCES users(id) ON DELETE SET NULL,
  registrado_en TEXT NOT NULL,
  UNIQUE (session_id, student_id)
);
CREATE TABLE IF NOT EXISTS grades (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  classroom_id INTEGER NOT NULL REFERENCES classrooms(id) ON DELETE CASCADE,
  item_id INTEGER NOT NULL REFERENCES curriculum_items(id) ON DELETE CASCADE,
  periodo INTEGER NOT NULL CHECK (periodo BETWEEN 1 AND 3),
  calificacion INTEGER,
  nivel TEXT,
  observacion TEXT NOT NULL DEFAULT '',
  actualizado_por INTEGER REFERENCES users(id) ON DELETE SET NULL,
  actualizado_en TEXT NOT NULL,
  UNIQUE (student_id, item_id, periodo)
);
CREATE INDEX IF NOT EXISTS idx_grades_classroom ON grades(classroom_id, periodo);
CREATE TABLE IF NOT EXISTS face_templates (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  student_id INTEGER NOT NULL REFERENCES students(id) ON DELETE CASCADE,
  template BLOB NOT NULL,
  modelo TEXT NOT NULL,
  creado_por INTEGER REFERENCES users(id) ON DELETE SET NULL,
  creado_en TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_face_student ON face_templates(student_id);
CREATE TABLE IF NOT EXISTS audit_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ts TEXT NOT NULL,
  user_id INTEGER,
  username TEXT NOT NULL,
  rol TEXT NOT NULL,
  accion TEXT NOT NULL,
  entidad TEXT,
  entidad_id TEXT,
  detalle TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_audit_ts ON audit_log(ts);
CREATE TABLE IF NOT EXISTS archives (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  archive_uid TEXT NOT NULL UNIQUE,
  ciclo_escolar TEXT NOT NULL,
  label TEXT NOT NULL,
  filename TEXT NOT NULL,
  created_at TEXT NOT NULL,
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  students_count INTEGER NOT NULL DEFAULT 0,
  classrooms_count INTEGER NOT NULL DEFAULT 0,
  size_bytes INTEGER NOT NULL DEFAULT 0,
  sha256 TEXT NOT NULL DEFAULT '',
  key_nonce_b64 TEXT NOT NULL,
  wrapped_key_b64 TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS cycle_closures (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  from_cycle TEXT NOT NULL,
  to_cycle TEXT NOT NULL,
  closed_at TEXT NOT NULL,
  closed_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  closed_by_username TEXT NOT NULL,
  promoted_count INTEGER NOT NULL DEFAULT 0,
  repeating_count INTEGER NOT NULL DEFAULT 0,
  archived_count INTEGER NOT NULL DEFAULT 0,
  new_classrooms_count INTEGER NOT NULL DEFAULT 0,
  archive_id INTEGER REFERENCES archives(id) ON DELETE SET NULL,
  backup_filename TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS authority_activations (
  user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  code_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL
);
CREATE TABLE IF NOT EXISTS authority_profiles (
  user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  cargo TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS authority_acts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  tipo TEXT NOT NULL,
  created_at TEXT NOT NULL,
  executed_at TEXT NOT NULL,
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  created_by_username TEXT NOT NULL,
  created_by_rol TEXT NOT NULL,
  target_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  target_username TEXT,
  target_nombre TEXT NOT NULL DEFAULT '',
  detalle_json TEXT NOT NULL DEFAULT '{}',
  motivo TEXT NOT NULL DEFAULT '',
  doc_ref TEXT NOT NULL DEFAULT '',
  doc_resguardo TEXT NOT NULL DEFAULT '',
  witness1_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  witness1_username TEXT,
  witness1_rol TEXT,
  witness1_signed_at TEXT,
  witness2_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  witness2_username TEXT,
  witness2_rol TEXT,
  witness2_signed_at TEXT,
  result_json TEXT NOT NULL DEFAULT '{}',
  evidence_sha256 TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_authority_acts_created ON authority_acts(created_at);
CREATE TABLE IF NOT EXISTS authority_act_documents (
  act_id INTEGER PRIMARY KEY REFERENCES authority_acts(id) ON DELETE CASCADE,
  mime TEXT NOT NULL,
  blob BLOB NOT NULL,
  sha256 TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS authority_recovery_codes (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  code_hash TEXT NOT NULL,
  created_at TEXT NOT NULL,
  used_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_authority_recovery_user ON authority_recovery_codes(user_id);
CREATE TABLE IF NOT EXISTS authority_sign_requests (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  action TEXT NOT NULL,
  status TEXT NOT NULL DEFAULT 'pendiente',
  local_origin INTEGER NOT NULL DEFAULT 0,
  actor_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  actor_username TEXT NOT NULL,
  actor_rol TEXT NOT NULL,
  target_user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  target_username TEXT,
  target_nombre TEXT NOT NULL DEFAULT '',
  payload_json TEXT NOT NULL,
  common_json TEXT NOT NULL,
  evidence_mime TEXT,
  evidence_blob BLOB,
  evidence_sha256 TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  expires_at TEXT NOT NULL,
  resolved_at TEXT,
  result_json TEXT NOT NULL DEFAULT '{}',
  error_message TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_authority_sign_status ON authority_sign_requests(status, expires_at);
CREATE INDEX IF NOT EXISTS idx_authority_sign_actor ON authority_sign_requests(actor_user_id, status);
CREATE TABLE IF NOT EXISTS authority_sign_signatures (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  request_id INTEGER NOT NULL REFERENCES authority_sign_requests(id) ON DELETE CASCADE,
  user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  username TEXT NOT NULL,
  rol TEXT NOT NULL,
  decision TEXT NOT NULL CHECK (decision IN ('firmada','rechazada')),
  reason TEXT NOT NULL DEFAULT '',
  signed_at TEXT NOT NULL,
  UNIQUE (request_id, user_id)
);
CREATE INDEX IF NOT EXISTS idx_authority_sign_signatures ON authority_sign_signatures(request_id, decision);
CREATE TABLE IF NOT EXISTS classroom_coverages (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  classroom_id INTEGER NOT NULL REFERENCES classrooms(id) ON DELETE CASCADE,
  official_teacher_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
  substitute_user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  start_date TEXT NOT NULL,
  end_date TEXT,
  motivo TEXT NOT NULL DEFAULT '',
  created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  created_by_username TEXT NOT NULL,
  created_at TEXT NOT NULL,
  ended_at TEXT,
  ended_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
  ended_by_username TEXT,
  end_reason TEXT NOT NULL DEFAULT '',
  converted_permanent INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_classroom_coverages_classroom ON classroom_coverages(classroom_id);
CREATE INDEX IF NOT EXISTS idx_classroom_coverages_substitute ON classroom_coverages(substitute_user_id);
"#,
    )?;
    migrate_users_roles(conn)?;
    set_meta(conn, "schema_version", &SCHEMA_VERSION.to_string())?;
    Ok(())
}

/// Migra instalaciones v2 cuyo CHECK de `users.rol` aún no admite los roles
/// `subdirector` y `autoridad`. Es idempotente.
fn migrate_users_roles(conn: &Connection) -> AppResult<()> {
    let table_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'users'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let Some(sql) = table_sql else { return Ok(()) };
    if sql.contains("'autoridad'") && sql.contains("'subdirector'") {
        return Ok(());
    }
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let result = (|| -> AppResult<()> {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE users_new (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               username TEXT NOT NULL UNIQUE COLLATE NOCASE,
               nombre TEXT NOT NULL,
               rol TEXT NOT NULL CHECK (rol IN ('director','subdirector','docente','secretaria','autoridad')),
               password_hash TEXT NOT NULL,
               activo INTEGER NOT NULL DEFAULT 1,
               must_change_password INTEGER NOT NULL DEFAULT 1,
               valid_from TEXT,
               valid_until TEXT,
               last_login TEXT,
               created_at TEXT NOT NULL
             );
             INSERT INTO users_new(id, username, nombre, rol, password_hash, activo, must_change_password,
               valid_from, valid_until, last_login, created_at)
             SELECT id, username, nombre, rol, password_hash, activo, must_change_password,
               valid_from, valid_until, last_login, created_at FROM users;
             DROP TABLE users;
             ALTER TABLE users_new RENAME TO users;",
        )?;
        tx.commit()?;
        Ok(())
    })();
    let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
    result
}

pub fn schema_version(conn: &Connection) -> AppResult<i64> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = 'schema_version'", [], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .and_then(|s| s.parse().ok())
        .unwrap_or(0))
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO meta(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |r| r.get(0))
        .optional()?)
}

pub fn get_school(conn: &Connection) -> AppResult<SchoolConfig> {
    let raw = get_setting(conn, "school")?
        .ok_or_else(|| AppError::Internal("La configuración del plantel no existe.".into()))?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn set_school(conn: &Connection, school: &SchoolConfig) -> AppResult<()> {
    set_setting(conn, "school", &serde_json::to_string(school)?)
}

pub fn get_periods(conn: &Connection) -> AppResult<Vec<Period>> {
    let mut stmt = conn.prepare("SELECT numero, nombre, inicio, fin FROM periods ORDER BY numero")?;
    let rows = stmt.query_map([], |r| {
        Ok(Period {
            numero: r.get(0)?,
            nombre: r.get(1)?,
            inicio: r.get(2)?,
            fin: r.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn set_periods(conn: &Connection, periods: &[Period]) -> AppResult<()> {
    conn.execute("DELETE FROM periods", [])?;
    let mut stmt = conn.prepare("INSERT INTO periods(numero, nombre, inicio, fin) VALUES (?1,?2,?3,?4)")?;
    for p in periods {
        stmt.execute(params![p.numero, p.nombre, p.inicio, p.fin])?;
    }
    Ok(())
}

pub fn validate_periods(periods: &[Period], fecha_inicio: &str, fecha_fin: &str) -> AppResult<()> {
    if periods.len() != 3 {
        return Err(AppError::BadRequest(
            "El Acuerdo 10/09/23 establece tres periodos de evaluación.".into(),
        ));
    }
    let ini = validate_date(fecha_inicio)?;
    let fin = validate_date(fecha_fin)?;
    if ini >= fin {
        return Err(AppError::BadRequest(
            "La fecha de inicio del ciclo debe ser anterior a la de fin.".into(),
        ));
    }
    let mut ordenados: Vec<&Period> = periods.iter().collect();
    ordenados.sort_by_key(|p| p.numero);
    for (i, p) in ordenados.iter().enumerate() {
        if p.numero != (i + 1) as i64 {
            return Err(AppError::BadRequest("Los periodos deben numerarse 1, 2 y 3.".into()));
        }
        if p.nombre.trim().is_empty() {
            return Err(AppError::BadRequest("Cada periodo necesita un nombre.".into()));
        }
        if p.nombre.chars().count() > 80 || p.nombre.chars().any(|c| c.is_control()) {
            return Err(AppError::BadRequest(
                "El nombre de cada periodo puede tener máximo 80 caracteres sin caracteres de control.".into(),
            ));
        }
        let a = validate_date(&p.inicio)?;
        let b = validate_date(&p.fin)?;
        if a > b {
            return Err(AppError::BadRequest(format!(
                "El periodo {} termina antes de iniciar.",
                p.numero
            )));
        }
        if a < ini || b > fin {
            return Err(AppError::BadRequest(format!(
                "El periodo {} debe estar dentro del ciclo escolar.",
                p.numero
            )));
        }
        if i > 0 {
            let prev = validate_date(&ordenados[i - 1].fin)?;
            if a <= prev {
                return Err(AppError::BadRequest(
                    "Los periodos no deben traslaparse y deben ir en orden.".into(),
                ));
            }
        }
    }
    Ok(())
}

pub fn validate_school(school: &SchoolConfig) -> AppResult<()> {
    let max_len = |label: &str, value: &str, max: usize| -> AppResult<()> {
        if value.chars().count() > max {
            Err(AppError::BadRequest(format!("{label} excede {max} caracteres.")))
        } else if value.chars().any(|c| c.is_control()) {
            Err(AppError::BadRequest(format!("{label} contiene caracteres de control no permitidos.")))
        } else {
            Ok(())
        }
    };
    max_len("El nombre del plantel", school.nombre.trim(), 160)?;
    max_len("La CCT", school.cct.trim(), 20)?;
    max_len("El turno", school.turno.trim(), 40)?;
    max_len("La entidad", school.entidad.trim(), 80)?;
    max_len("El municipio", school.municipio.trim(), 80)?;
    max_len("El domicilio", school.direccion.trim(), 300)?;
    max_len("El teléfono", school.telefono.trim(), 40)?;
    max_len("El responsable", school.responsable.trim(), 120)?;
    if let Some(dir) = school.backup_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if dir.chars().count() > 400 || dir.chars().any(|c| c.is_control()) {
            return Err(AppError::BadRequest(
                "El directorio de respaldos no puede exceder 400 caracteres ni contener caracteres de control.".into(),
            ));
        }
    }
    if school.nombre.trim().is_empty() {
        return Err(AppError::BadRequest("El nombre del plantel es obligatorio.".into()));
    }
    if school.cct.trim().is_empty() {
        return Err(AppError::BadRequest("La CCT es obligatoria.".into()));
    }
    let ciclo = school.ciclo_escolar.trim();
    let parts: Vec<&str> = ciclo.split('-').collect();
    if parts.len() != 2
        || parts[0].len() != 4
        || parts[1].len() != 4
        || !parts.iter().all(|p| p.chars().all(|c| c.is_ascii_digit()))
        || parts[1].parse::<i32>().ok() != parts[0].parse::<i32>().ok().map(|y| y + 1)
    {
        return Err(AppError::BadRequest("El ciclo escolar debe tener el formato 2026-2027.".into()));
    }
    if !matches!(school.tipo_plantel.as_str(), "preescolar" | "primaria" | "secundaria" | "cam") {
        return Err(AppError::BadRequest("Tipo de plantel inválido.".into()));
    }
    if school.tipo_plantel == "cam" {
        if !matches!(school.cam_tipo.as_deref(), Some("basico" | "basico_fpt" | "laboral")) {
            return Err(AppError::BadRequest("Selecciona el tipo de CAM.".into()));
        }
    } else if school.cam_tipo.is_some() {
        return Err(AppError::BadRequest("Solo un CAM puede tener tipo de CAM.".into()));
    }
    if !matches!(school.modalidad.as_str(), "escolarizado" | "no_escolarizado" | "mixto") {
        return Err(AppError::BadRequest("Modalidad educativa inválida.".into()));
    }
    if !matches!(school.primaria_eval_mode.as_str(), "campos" | "asignaturas") {
        return Err(AppError::BadRequest("Modo de evaluación de primaria inválido.".into()));
    }
    if !(0.30..=0.80).contains(&school.face_threshold) {
        return Err(AppError::BadRequest("El umbral facial debe estar entre 0.30 y 0.80.".into()));
    }
    if !(0.0..=0.30).contains(&school.face_margin) || !school.face_margin.is_finite() {
        return Err(AppError::BadRequest("El margen facial debe estar entre 0.00 y 0.30.".into()));
    }
    if !school.face_threshold.is_finite() || !school.alerta_asistencia.is_finite() {
        return Err(AppError::BadRequest("Los umbrales deben ser números válidos.".into()));
    }
    if school.auto_lock_minutes != 0 && !(5..=240).contains(&school.auto_lock_minutes) {
        return Err(AppError::BadRequest(
            "El bloqueo automático debe estar entre 5 y 240 minutos (o 0 para desactivarlo).".into(),
        ));
    }
    if school.backup_keep < 3 || school.backup_keep > 365 {
        return Err(AppError::BadRequest("La retención de respaldos debe estar entre 3 y 365.".into()));
    }
    if !(50.0..=100.0).contains(&school.alerta_asistencia) {
        return Err(AppError::BadRequest("El umbral de alerta de asistencia debe estar entre 50 y 100.".into()));
    }
    validate_date(&school.fecha_inicio)?;
    validate_date(&school.fecha_fin)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn audit(
    conn: &Connection,
    user_id: Option<i64>,
    username: &str,
    rol: &str,
    accion: &str,
    entidad: Option<&str>,
    entidad_id: Option<&str>,
    detalle: &str,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO audit_log(ts, user_id, username, rol, accion, entidad, entidad_id, detalle)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![now_iso(), user_id, username, rol, accion, entidad, entidad_id, detalle],
    )?;
    Ok(())
}

/// Resultado de una instalación nueva.
pub struct SetupOutcome {
    pub conn: Connection,
    pub vault: Vault,
    pub dek: Dek,
    pub response: SetupResponse,
}

/// Crea la instalación completa: base cifrada, vault, cuentas iniciales y,
/// opcionalmente, la inscripción de la custodia.
pub fn setup_installation(data_dir: &Path, req: &SetupRequest) -> AppResult<SetupOutcome> {
    let (db_path, vault_path) = data_paths(data_dir);
    if vault_path.exists() || db_path.exists() {
        return Err(AppError::Conflict("La instalación ya fue configurada.".into()));
    }
    let result = setup_installation_inner(data_dir, req);
    if result.is_err() {
        // No dejar una base o vault a medias que impidan reintentar la configuración.
        remove_db_files(data_dir);
        let _ = fs::remove_file(&vault_path);
    }
    result
}

fn setup_installation_inner(data_dir: &Path, req: &SetupRequest) -> AppResult<SetupOutcome> {
    let (db_path, _) = data_paths(data_dir);
    validate_school(&req.school)?;
    validate_periods(&req.periods, &req.school.fecha_inicio, &req.school.fecha_fin)?;
    if req.authorities.is_empty() || req.authorities.len() as i64 > MAX_AUTORIDADES_ACTIVAS {
        return Err(AppError::BadRequest(format!(
            "Debes registrar de 1 a {MAX_AUTORIDADES_ACTIVAS} cuentas de autoridad escolar en la instalación inicial."
        )));
    }

    let enrollment = match req.custodian_enrollment_code.as_deref().map(str::trim) {
        Some(code) if !code.is_empty() => Some(parse_enrollment_code(code)?),
        _ => None,
    };

    ensure_private_dir(data_dir)?;
    ensure_private_dir(&data_dir.join("backups"))?;
    ensure_private_dir(&data_dir.join("tmp"))?;
    ensure_private_dir(&data_dir.join("tls"))?;

    let dek = Dek::generate();
    let vault_id = random_hex(8);
    let created_at = now_iso();

    // Base de datos cifrada.
    let conn = Connection::open(&db_path)?;
    configure_connection(&conn, &dek)?;
    let _ = set_private_file(&db_path);
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON;")?;
    init_schema(&conn)?;
    set_school(&conn, &req.school)?;
    set_periods(&conn, &req.periods)?;

    // Cuentas iniciales con contraseñas aleatorias de un solo uso.
    let mut creds = Vec::new();
    let mut authorities_created = Vec::new();
    let mut wraps: Vec<KeyWrap> = Vec::new();
    let cuentas = [
        ("director", "Director(a) del plantel", ROL_DIRECTOR, true, "Administra el plantel, usuarios, bajas y respaldos."),
        ("docente", "Docente", ROL_DOCENTE, true, "Da de alta a sus alumnos, toma asistencia y captura calificaciones."),
        ("secretaria", "Secretaría", ROL_SECRETARIA, false, "Inactiva. El director la activa con vigencia cuando se autorice formalmente."),
    ];
    {
        let tx = conn.unchecked_transaction()?;
        for (username, nombre, rol, activo, nota) in cuentas {
            let password = generate_password();
            let hash = hash_password(&password)?;
            tx.execute(
                "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, created_at)
                 VALUES (?1,?2,?3,?4,?5,1,?6)",
                params![username, nombre, rol, hash, activo as i64, created_at],
            )?;
            let user_id = tx.last_insert_rowid();
            let wrap = crate::crypto::wrap_dek_for_user(&vault_id, user_id, username, &dek, &password)?;
            wraps.push(wrap);
            creds.push(InitialCredential {
                username: username.into(),
                nombre: nombre.into(),
                rol: rol.into(),
                password,
                nota: nota.into(),
            });
        }
        // Autoridades escolares iniciales: sin envoltura de DEK, activación con
        // código de un solo uso que no caduca.
        for a in &req.authorities {
            let (aid, code) = crate::authority::insert_authority_account(
                &tx,
                &a.username,
                &a.nombre,
                &a.cargo,
                None,
            )?;
            let u = crate::users::get_user(&tx, aid)?;
            authorities_created.push(AuthorityInitialCredential {
                username: u.username,
                nombre: u.nombre,
                cargo: a.cargo.trim().to_string(),
                activation_code: code,
            });
        }
        // Primera escuela y periodos ya escritos; auditoría inicial.
        tx.execute(
            "INSERT INTO audit_log(ts, user_id, username, rol, accion, entidad, entidad_id, detalle)
             VALUES (?1,1,'director','director','instalacion','plantel','1',?2)",
            params![created_at, format!("Instalación inicial: {} ({})", req.school.nombre, req.school.cct)],
        )?;
        tx.commit()?;
    }

    let mut vault = Vault {
        version: 1,
        vault_id: vault_id.clone(),
        created_at: created_at.clone(),
        wraps,
        custodian: None,
    };
    let mut import_code = None;
    let mut instructions = Vec::new();
    if let Some(enr) = enrollment {
        let binding: CustodianBinding = bind_custodian(&enr, &vault_id, &dek)?;
        import_code = Some(build_import_code(&vault_id, &req.school.nombre, &binding)?);
        vault.custodian = Some(Binding {
            key_id: binding.key_id,
            public_key_b64: binding.public_key_b64,
            recovery_blob_b64: binding.recovery_blob_b64,
            enrolled_at: binding.enrolled_at,
        });
        instructions = custody_import_instructions();
    }
    write_vault(data_dir, &vault)?;

    let response = SetupResponse {
        school: req.school.clone(),
        periods: req.periods.clone(),
        credentials: creds,
        authorities_created,
        custody_import_code: import_code,
        custody_instructions: instructions,
        vault_id,
    };
    Ok(SetupOutcome {
        conn,
        vault,
        dek,
        response,
    })
}

pub fn custody_import_instructions() -> Vec<String> {
    vec![
        "En el dispositivo de custodia ejecuta: aulamx-custodian import".into(),
        "Pega ahí el CÓDIGO DE IMPORTACIÓN que se muestra abajo.".into(),
        "La custodia guardará la llave de esta instalación cifrada con su contraseña maestra.".into(),
        "Guarda el archivo de custodia en un lugar seguro y separado de este equipo.".into(),
    ]
}

/// Respalda el estado del aula (prueba rápida): devuelve el número de usuarios.
pub fn count_users(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("SELECT count(*) FROM users", [], |r| r.get(0))?)
}

/// Lista docentes/directores activos para asignar aulas.
pub fn list_teachers(conn: &Connection) -> AppResult<Vec<crate::models::UserInfo>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, nombre, rol, activo, must_change_password, valid_from, valid_until, last_login, created_at
         FROM users ORDER BY rol, nombre",
    )?;
    let rows = stmt.query_map([], row_to_user)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn row_to_user(r: &rusqlite::Row<'_>) -> rusqlite::Result<crate::models::UserInfo> {
    Ok(crate::models::UserInfo {
        id: r.get(0)?,
        username: r.get(1)?,
        nombre: r.get(2)?,
        rol: r.get(3)?,
        activo: r.get::<_, i64>(4)? != 0,
        must_change_password: r.get::<_, i64>(5)? != 0,
        valid_from: r.get(6)?,
        valid_until: r.get(7)?,
        last_login: r.get(8)?,
        created_at: r.get(9)?,
    })
}

/// Comprueba que el esquema de una base restaurada sea válido.
pub fn validate_restored_schema(conn: &Connection) -> AppResult<()> {
    let v = schema_version(conn)?;
    if v < 1 || v > SCHEMA_VERSION {
        return Err(AppError::BadRequest(format!(
            "El respaldo tiene una versión de esquema no compatible ({v})."
        )));
    }
    let school = get_school(conn)?;
    validate_school(&school)?;
    Ok(())
}

/// Lee el aula y su docente para usos auxiliares.
pub fn classroom_default_eval(school: &SchoolConfig, nivel: &str) -> &'static str {
    default_eval_mode(&school.tipo_plantel, nivel, &school.primaria_eval_mode)
}

/// Actualiza el snapshot WAL antes de operaciones de respaldo.
pub fn checkpoint(conn: &Connection) {
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
}

/// Exporta la base abierta a un archivo SQLCipher nuevo usando `sqlcipher_export`.
/// `dest_key = None` produce una copia SQLite en texto claro (solo para
/// exportación autorizada con llave maestra).
pub fn sqlcipher_export(src: &Connection, dest: &Path, dest_key: Option<&Dek>) -> AppResult<()> {
    if fsutil::is_symlink(dest) {
        return Err(AppError::BadRequest("No se puede exportar sobre un enlace simbólico.".into()));
    }
    if dest.exists() {
        let _ = fs::remove_file(dest);
    }
    let path = dest
        .to_str()
        .ok_or_else(|| AppError::Internal("ruta de exportación no UTF-8".into()))?;
    let key_text = Zeroizing::new(match dest_key {
        Some(k) => format!("x'{}'", k.to_hex().as_str()),
        None => String::new(),
    });
    // ATTACH ... KEY ? permite pasar la clave sin interpolarla en SQL.
    if let Err(e) = src.execute("ATTACH DATABASE ?1 AS aulamx_export KEY ?2", params![path, key_text.as_str()]) {
        let _ = fs::remove_file(dest);
        return Err(AppError::Internal(format!("no se pudo adjuntar el destino de exportación: {e}")));
    }
    let export_result = src.query_row("SELECT sqlcipher_export('aulamx_export')", [], |_| Ok(()));
    let detach_result = src.execute_batch("DETACH DATABASE aulamx_export;");
    if let Err(e) = export_result {
        let _ = fs::remove_file(dest);
        return Err(AppError::Internal(format!("sqlcipher_export: {e}")));
    }
    if let Err(e) = detach_result {
        let _ = fs::remove_file(dest);
        return Err(AppError::Internal(format!("no se pudo separar la exportación: {e}")));
    }
    let _ = set_private_file(dest);
    Ok(())
}

/// Pruebas de integración del núcleo se encuentran en `tests/`.

#[allow(dead_code)]
fn _assert_tx_type(_tx: &Transaction<'_>) {}

/// Pruebas de integración del núcleo se encuentran en `tests/`.
pub fn _unused_binding_import(_: &CustodianBinding) {}
