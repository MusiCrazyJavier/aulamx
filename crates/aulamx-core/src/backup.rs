// SPDX-License-Identifier: GPL-3.0-or-later
//! Respaldos cifrados y restauración.
//!
//! Un respaldo `.aulamx` es un archivo binario:
//! `AULAMXBAK1` + longitud del encabezado (u32 LE) + encabezado JSON + base
//! SQLCipher cifrada con una clave aleatoria de respaldo.
//!
//! La clave de respaldo se envuelve con una clave derivada de la DEK. El
//! encabezado incluye el vault de la instalación (contraseñas ya envueltas) y el
//! bloque de recuperación de la custodia, para poder restaurar en un equipo
//! nuevo aun si se perdió la base y el vault locales.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{
    b64d, b64e, decrypt_xchacha, encrypt_xchacha, hkdf32, random_bytes, random_hex, sha256, sha256_hex,
    CustodianBinding, Dek, Vault,
};
use crate::db::{
    checkpoint, configure_connection, get_school, open_encrypted, open_plain_for_backup, sqlcipher_export,
    validate_restored_schema, write_vault,
};
use crate::error::{AppError, AppResult};
use crate::fsutil::{self, ensure_private_dir, is_safe_component, set_private_file, write_private_atomic, write_private_new};
use crate::models::{BackupInfo, SchoolConfig};
use crate::users::verify_vault_matches_db;

pub const BACKUP_MAGIC: &[u8; 10] = b"AULAMXBAK1";
pub const BACKUP_FORMAT: &str = "aulamx-backup-v1";
const MAX_HEADER_LEN: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupSchool {
    pub nombre: String,
    pub cct: String,
    pub ciclo_escolar: String,
    pub tipo_plantel: String,
    pub cam_tipo: Option<String>,
    pub modalidad: String,
}

impl From<&SchoolConfig> for BackupSchool {
    fn from(s: &SchoolConfig) -> Self {
        BackupSchool {
            nombre: s.nombre.clone(),
            cct: s.cct.clone(),
            ciclo_escolar: s.ciclo_escolar.clone(),
            tipo_plantel: s.tipo_plantel.clone(),
            cam_tipo: s.cam_tipo.clone(),
            modalidad: s.modalidad.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupHeader {
    pub format: String,
    pub app_version: String,
    pub created_at: String,
    pub label: String,
    pub school: BackupSchool,
    pub vault_id: String,
    pub vault: Vault,
    pub db_size: u64,
    pub db_sha256: String,
    pub wrap_nonce_b64: String,
    pub wrapped_backup_key_b64: String,
}

fn header_core_json(h: &BackupHeader) -> AppResult<Vec<u8>> {
    let core = serde_json::json!({
        "format": h.format,
        "app_version": h.app_version,
        "created_at": h.created_at,
        "label": h.label,
        "school": h.school,
        "vault_id": h.vault_id,
        "vault": h.vault,
        "db_size": h.db_size,
        "db_sha256": h.db_sha256,
    });
    Ok(serde_json::to_vec(&core)?)
}

fn wrap_aad(h: &BackupHeader) -> AppResult<Vec<u8>> {
    let core = header_core_json(h)?;
    let mut aad = b"aulamx-backup-wrap-v1|".to_vec();
    aad.extend_from_slice(&sha256(&core));
    Ok(aad)
}

fn wrapping_key(dek: &Dek, vault_id: &str) -> [u8; 32] {
    hkdf32(dek.as_bytes(), vault_id.as_bytes(), b"aulamx-backup-wrap-v1")
}

fn seal_backup_key(dek: &Dek, header: &mut BackupHeader, backup_key: &Dek) -> AppResult<()> {
    let nonce: [u8; 24] = random_bytes(24).try_into().expect("24 bytes");
    let key = wrapping_key(dek, &header.vault_id);
    let aad = wrap_aad(header)?;
    let ct = encrypt_xchacha(&key, &nonce, backup_key.as_bytes(), &aad)?;
    header.wrap_nonce_b64 = b64e(&nonce);
    header.wrapped_backup_key_b64 = b64e(&ct);
    Ok(())
}

/// Desenvuelve la clave de respaldo usando la DEK de la instalación.
pub fn unwrap_backup_key(dek: &Dek, header: &BackupHeader) -> AppResult<Dek> {
    if header.format != BACKUP_FORMAT || header.vault_id != header.vault.vault_id {
        return Err(AppError::BadRequest("El encabezado del respaldo no es válido.".into()));
    }
    let nonce_vec = b64d(&header.wrap_nonce_b64).map_err(|_| AppError::MasterInvalid)?;
    let nonce: [u8; 24] = nonce_vec.try_into().map_err(|_| AppError::MasterInvalid)?;
    let ct = b64d(&header.wrapped_backup_key_b64).map_err(|_| AppError::MasterInvalid)?;
    let key = wrapping_key(dek, &header.vault_id);
    let aad = wrap_aad(header)?;
    let plain = Zeroizing::new(decrypt_xchacha(&key, &nonce, &ct, &aad).map_err(|_| AppError::MasterInvalid)?);
    Dek::from_slice(&plain).map_err(|_| AppError::MasterInvalid)
}

fn parse_envelope(bytes: &[u8]) -> AppResult<(BackupHeader, &[u8])> {
    if bytes.len() < 14 || &bytes[..10] != BACKUP_MAGIC {
        return Err(AppError::BadRequest("El archivo no es un respaldo AulaMX válido.".into()));
    }
    let len = u32::from_le_bytes(bytes[10..14].try_into().expect("4 bytes")) as usize;
    if len == 0 || len > MAX_HEADER_LEN || bytes.len() < 14 + len {
        return Err(AppError::BadRequest("Encabezado de respaldo corrupto.".into()));
    }
    // El encabezado es entrada no confiable hasta que se valida y autentica:
    // se limita su tamaño, se rechazan campos desconocidos y se acotan todos
    // los textos antes de usarlo.
    let header: BackupHeader = serde_json::from_slice(&bytes[14..14 + len])
        .map_err(|_| AppError::BadRequest("Encabezado de respaldo ilegible.".into()))?;
    validate_backup_header(&header)?;
    Ok((header, &bytes[14 + len..]))
}

fn validate_backup_header(h: &BackupHeader) -> AppResult<()> {
    if h.format != BACKUP_FORMAT {
        return Err(AppError::BadRequest("Formato de respaldo no soportado.".into()));
    }
    let text_ok = |s: &str, max: usize| s.chars().count() <= max && !s.chars().any(|c| c.is_control());
    if !text_ok(&h.app_version, 32)
        || !text_ok(&h.created_at, 64)
        || !text_ok(&h.label, 200)
        || !text_ok(&h.school.nombre, 200)
        || !text_ok(&h.school.cct, 32)
        || !text_ok(&h.school.ciclo_escolar, 32)
        || !text_ok(&h.school.tipo_plantel, 32)
        || !text_ok(&h.school.modalidad, 64)
        || h.school.cam_tipo.as_deref().map(|s| !text_ok(s, 64)).unwrap_or(false)
        || !text_ok(&h.vault_id, 64)
        || h.vault_id.is_empty()
        || !text_ok(&h.vault.created_at, 64)
        || h.vault.wraps.len() > 64
        || h.vault.custodian.as_ref().map(|c| {
            !text_ok(&c.key_id, 64)
                || !text_ok(&c.public_key_b64, 256)
                || !text_ok(&c.recovery_blob_b64, 8192)
                || !text_ok(&c.enrolled_at, 64)
        }).unwrap_or(false)
    {
        return Err(AppError::BadRequest("Encabezado de respaldo fuera de límites.".into()));
    }
    for w in &h.vault.wraps {
        if !text_ok(&w.username, 64)
            || !text_ok(&w.salt_b64, 64)
            || !text_ok(&w.nonce_b64, 128)
            || !text_ok(&w.ciphertext_b64, 512)
        {
            return Err(AppError::BadRequest("Encabezado de respaldo fuera de límites.".into()));
        }
    }
    if h.db_sha256.len() != 64
        || !h.db_sha256.chars().all(|c| c.is_ascii_hexdigit())
        || h.wrap_nonce_b64.len() > 128
        || h.wrapped_backup_key_b64.len() > 512
    {
        return Err(AppError::BadRequest("Encabezado de respaldo inválido.".into()));
    }
    Ok(())
}

fn backup_info_from(header: &BackupHeader, envelope: &[u8]) -> BackupInfo {
    BackupInfo {
        filename: String::new(),
        created_at: header.created_at.clone(),
        label: header.label.clone(),
        size_bytes: envelope.len() as u64,
        school: header.school.nombre.clone(),
        ciclo_escolar: header.school.ciclo_escolar.clone(),
        db_size: header.db_size,
        sha256: sha256_hex(envelope),
    }
}

pub fn inspect_backup(bytes: &[u8]) -> AppResult<BackupInfo> {
    let (header, db) = parse_envelope(bytes)?;
    if db.len() as u64 != header.db_size {
        return Err(AppError::BadRequest("El tamaño de la base dentro del respaldo no coincide.".into()));
    }
    if sha256_hex(db) != header.db_sha256 {
        return Err(AppError::BadRequest("La huella de la base del respaldo no coincide; el archivo está dañado.".into()));
    }
    Ok(backup_info_from(&header, bytes))
}

fn backup_file_path(backup_dir: &Path, label: &str) -> PathBuf {
    let stamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
    let mut name = format!("aulamx-{stamp}-{label}.aulamx");
    let mut p = backup_dir.join(&name);
    if p.exists() {
        name = format!("aulamx-{stamp}-{label}-{}.aulamx", random_hex(2));
        p = backup_dir.join(&name);
    }
    p
}

/// Crea un respaldo cifrado completo en `backup_dir`.
pub fn create_backup(
    data_dir: &Path,
    backup_dir: &Path,
    conn: &Connection,
    dek: &Dek,
    vault: &Vault,
    label: &str,
) -> AppResult<BackupInfo> {
    let school = get_school(conn)?;
    let label = match label {
        "automatico" | "manual" | "previo_restauracion" | "previo_cierre" => label,
        _ => "manual",
    };
    fs::create_dir_all(backup_dir)?;
    ensure_private_dir(&data_dir.join("tmp"))?;
    let backup_key = Dek::generate();
    let tmp_path = data_dir.join("tmp").join(format!("backup-{}.db", random_hex(8)));
    let _ = fs::remove_file(&tmp_path);

    checkpoint(conn);
    let export_result = (|| -> AppResult<Vec<u8>> {
        sqlcipher_export(conn, &tmp_path, Some(&backup_key))?;
        let bytes = fs::read(&tmp_path)?;
        let _ = set_private_file(&tmp_path);
        Ok(bytes)
    })();
    let _ = fs::remove_file(&tmp_path);
    let db_bytes = export_result?;
    if db_bytes.is_empty() {
        return Err(AppError::Internal("El respaldo generado está vacío.".into()));
    }

    let mut header = BackupHeader {
        format: BACKUP_FORMAT.into(),
        app_version: env!("CARGO_PKG_VERSION").into(),
        created_at: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        label: label.into(),
        school: BackupSchool::from(&school),
        vault_id: vault.vault_id.clone(),
        vault: vault.clone(),
        db_size: db_bytes.len() as u64,
        db_sha256: sha256_hex(&db_bytes),
        wrap_nonce_b64: String::new(),
        wrapped_backup_key_b64: String::new(),
    };
    seal_backup_key(dek, &mut header, &backup_key)?;
    let header_bytes = serde_json::to_vec(&header)?;
    if header_bytes.len() > MAX_HEADER_LEN {
        return Err(AppError::Internal("Encabezado de respaldo demasiado grande.".into()));
    }
    let mut envelope = Vec::with_capacity(14 + header_bytes.len() + db_bytes.len());
    envelope.extend_from_slice(BACKUP_MAGIC);
    envelope.extend_from_slice(&(header_bytes.len() as u32).to_le_bytes());
    envelope.extend_from_slice(&header_bytes);
    envelope.extend_from_slice(&db_bytes);

    let path = backup_file_path(backup_dir, label);
    write_private_atomic(&path, &envelope)?;
    // Los archivos de ciclo cerrado son independientes de la base activa, pero se
    // replican junto a los respaldos para que una copia completa de la carpeta
    // permita abrirlos en un equipo restaurado.
    let _ = sync_archives_to_backup(data_dir, backup_dir);
    let filename = path.file_name().and_then(|s| s.to_str()).unwrap_or("respaldo.aulamx").to_string();
    let mut info = backup_info_from(&header, &envelope);
    info.filename = filename;
    Ok(info)
}

pub fn list_backups(backup_dir: &Path) -> Vec<BackupInfo> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(backup_dir) else { return out };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("aulamx") || fsutil::is_symlink(&path) {
            continue;
        }
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else { continue };
        if !meta.is_file() || meta.len() > 512 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else { continue };
        let Ok((header, db)) = parse_envelope(&bytes) else { continue };
        let mut info = backup_info_from(&header, &bytes);
        info.filename = path.file_name().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        if db.len() as u64 != header.db_size {
            // Se conserva en la lista con una marca de daño en el label.
            info.label = format!("{} (dañado)", info.label);
        }
        out.push(info);
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

pub fn archive_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("archives")
}

/// Copia los archivos `.aulamxarch` a `<backup_dir>/archives/` sin sobrescribir
/// los existentes. Así los respaldos y los archivos de ciclos cerrados viajan
/// juntos cuando el director copia la carpeta de respaldos a una USB o NAS.
pub fn sync_archives_to_backup(data_dir: &Path, backup_dir: &Path) -> AppResult<usize> {
    let src_dir = archive_dir(data_dir);
    if !src_dir.exists() {
        return Ok(0);
    }
    let dest_dir = backup_dir.join("archives");
    let mut copied = 0usize;
    for entry in fs::read_dir(&src_dir)?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("aulamxarch") {
            continue;
        }
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) || fsutil::is_symlink(&path) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !is_safe_component(name, 180) {
            continue;
        }
        let dest = dest_dir.join(name);
        if dest.exists() {
            continue;
        }
        let bytes = fs::read(&path)?;
        ensure_private_dir(&dest_dir)?;
        write_private_atomic(&dest, &bytes)?;
        copied += 1;
    }
    Ok(copied)
}

/// Conserva solo los respaldos automáticos más recientes.
pub fn prune_auto_backups(backup_dir: &Path, keep: i64) -> AppResult<()> {
    let keep = keep.max(1) as usize;
    let mut autos: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(rd) = fs::read_dir(backup_dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) || fsutil::is_symlink(&path) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else { continue };
            if name.ends_with(".aulamx") && name.contains("-automatico") {
                if let Ok(meta) = fs::metadata(&path) {
                    if !meta.is_file() || meta.len() > 512 * 1024 * 1024 {
                        continue;
                    }
                }
                if let Ok(bytes) = fs::read(&path) {
                    if let Ok((h, _)) = parse_envelope(&bytes) {
                        autos.push((h.created_at, path));
                    }
                }
            }
        }
    }
    autos.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in autos.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreSummary {
    pub school: String,
    pub cct: String,
    pub ciclo_escolar: String,
    pub created_at: String,
    pub label: String,
    pub users: i64,
    pub students: i64,
    pub classrooms: i64,
    pub grades: i64,
    pub schema_version: i64,
}

/// Verifica la base de un respaldo (integridad, esquema, vault y conteos).
/// Devuelve la información y deja una copia re-cifrada con `target_dek` lista
/// para instalarse. `backup_key` se obtiene con `unwrap_backup_key(source_dek, header)`.
pub fn prepare_restore(
    data_dir: &Path,
    header: &BackupHeader,
    db_bytes: &[u8],
    backup_key: &Dek,
    target_dek: &Dek,
) -> AppResult<(PathBuf, RestoreSummary)> {
    if db_bytes.len() as u64 != header.db_size || sha256_hex(db_bytes) != header.db_sha256 {
        return Err(AppError::BadRequest("La base del respaldo está dañada (huella distinta).".into()));
    }
    let tmp_dir = data_dir.join("tmp");
    ensure_private_dir(&data_dir.join("backups"))?;
    ensure_private_dir(&tmp_dir)?;
    let src_path = tmp_dir.join(format!("restore-src-{}.db", random_hex(8)));
    let dst_path = tmp_dir.join(format!("restore-dst-{}.db", random_hex(8)));
    let _ = fs::remove_file(&src_path);
    let _ = fs::remove_file(&dst_path);
    write_private_new(&src_path, db_bytes)?;

    let result = (|| -> AppResult<RestoreSummary> {
        let src = open_encrypted(&src_path, backup_key)?;
        let integrity: String = src.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if integrity.to_lowercase() != "ok" {
            return Err(AppError::BadRequest(format!("La base del respaldo no pasó la verificación de integridad: {integrity}")));
        }
        validate_restored_schema(&src)?;
        verify_vault_matches_db(&src, &header.vault)?;
        let summary = RestoreSummary {
            school: header.school.nombre.clone(),
            cct: header.school.cct.clone(),
            ciclo_escolar: header.school.ciclo_escolar.clone(),
            created_at: header.created_at.clone(),
            label: header.label.clone(),
            users: src.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?,
            students: src.query_row("SELECT COUNT(*) FROM students", [], |r| r.get(0))?,
            classrooms: src.query_row("SELECT COUNT(*) FROM classrooms", [], |r| r.get(0))?,
            grades: src.query_row("SELECT COUNT(*) FROM grades", [], |r| r.get(0))?,
            schema_version: crate::db::schema_version(&src)?,
        };
        // Copia re-cifrada con la DEK destino (la del vault que se instalará).
        sqlcipher_export(&src, &dst_path, Some(target_dek))?;
        drop(src);
        // Verifica que la copia re-cifrada se abra con la DEK destino antes de
        // darla por lista para instalarse.
        let check = Connection::open_with_flags(&dst_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        configure_connection(&check, target_dek)?;
        let integrity2: String = check.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if !integrity2.eq_ignore_ascii_case("ok") {
            return Err(AppError::Internal("La copia re-cifrada del respaldo no pasó la verificación.".into()));
        }
        crate::db::validate_restored_schema(&check)?;
        Ok(summary)
    })();

    let _ = fs::remove_file(&src_path);
    let _ = set_private_file(&dst_path);
    match result {
        Ok(summary) => Ok((dst_path, summary)),
        Err(e) => {
            let _ = fs::remove_file(&dst_path);
            Err(e)
        }
    }
}

fn rollback_install(data_dir: &Path, moved_old: &[(PathBuf, PathBuf)], old_vault: Option<&[u8]>) {
    let db_path = data_dir.join(crate::db::DB_FILENAME);
    let _ = fs::remove_file(&db_path);
    for suffix in ["-wal", "-shm", "-journal"] {
        let _ = fs::remove_file(data_dir.join(format!("{}{}", crate::db::DB_FILENAME, suffix)));
    }
    for (orig, old) in moved_old {
        let _ = fs::rename(old, orig);
    }
    if let Some(bytes) = old_vault {
        let (_, vault_path) = crate::db::data_paths(data_dir);
        let _ = write_private_atomic(&vault_path, bytes);
    }
}

/// Instala de forma atómica una base preparada y el vault del respaldo.
/// Quien llama debe cerrar la conexión activa antes y reabrir después.
pub fn install_restored_db(data_dir: &Path, prepared_db: &Path, header: &BackupHeader) -> AppResult<()> {
    let db_path = data_dir.join(crate::db::DB_FILENAME);
    let (_, vault_path) = crate::db::data_paths(data_dir);
    let old_vault = fs::read(&vault_path).ok();
    let token = random_hex(6);

    // Aparta los archivos de la base actual en lugar de borrarlos, para poder
    // revertir si falla la instalación de la base o del vault.
    let mut moved_old: Vec<(PathBuf, PathBuf)> = Vec::new();
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let src = data_dir.join(format!("{}{}", crate::db::DB_FILENAME, suffix));
        if src.exists() {
            let dst = data_dir.join(format!(".restore-old-{token}-{}{}", crate::db::DB_FILENAME, suffix));
            if let Err(e) = fs::rename(&src, &dst) {
                for (orig, old) in &moved_old {
                    let _ = fs::rename(old, orig);
                }
                return Err(e.into());
            }
            moved_old.push((src, dst));
        }
    }

    let result = (|| -> AppResult<()> {
        fs::rename(prepared_db, &db_path)?;
        let _ = set_private_file(&db_path);
        write_vault(data_dir, &header.vault)?;
        Ok(())
    })();

    match result {
        Ok(()) => {
            for (_, old) in moved_old {
                let _ = fs::remove_file(old);
            }
            Ok(())
        }
        Err(e) => {
            rollback_install(data_dir, &moved_old, old_vault.as_deref());
            Err(e)
        }
    }
}

/// Exporta una copia abierta (SQLite sin cifrar) de la base actual. Solo debe
/// llamarse tras exigir la llave maestra y con rol director en el anfitrión.
pub fn export_decrypted(conn: &Connection, data_dir: &Path) -> AppResult<Vec<u8>> {
    let tmp_dir = data_dir.join("tmp");
    ensure_private_dir(&tmp_dir)?;
    let tmp_path = tmp_dir.join(format!("export-{}.sqlite", random_hex(8)));
    let _ = fs::remove_file(&tmp_path);
    checkpoint(conn);
    let result = (|| -> AppResult<Vec<u8>> {
        sqlcipher_export(conn, &tmp_path, None)?;
        let _ = set_private_file(&tmp_path);
        // La exportación abierta es una copia de auditoría/migración: no debe
        // filtrar plantillas biométricas, evidencia fotográfica de actos ni
        // códigos de activación en texto claro.
        {
            let plain_conn = open_plain_for_backup(&tmp_path)?;
            plain_conn.execute_batch(
                "PRAGMA secure_delete = ON;
                 DELETE FROM face_templates;
                 DELETE FROM authority_act_documents;
                 UPDATE authority_acts SET evidence_sha256 = '';
                 DELETE FROM authority_activations;
                 DELETE FROM authority_recovery_codes;
                 DELETE FROM authority_sign_signatures;
                 DELETE FROM authority_sign_requests;
                 VACUUM;",
            )?;
        }
        let _ = set_private_file(&tmp_path);
        let bytes = fs::read(&tmp_path)?;
        if bytes.len() < 16 || &bytes[..16] != b"SQLite format 3\0" {
            return Err(AppError::Internal("La exportación abierta no produjo un archivo SQLite válido.".into()));
        }
        Ok(bytes)
    })();
    let _ = fs::remove_file(&tmp_path);
    result
}

/// Utilidad para validar que la DEK de la sesión abre el respaldo.
pub fn backup_key_from_dek(dek: &Dek, bytes: &[u8]) -> AppResult<(BackupHeader, Dek)> {
    let (header, _) = parse_envelope(bytes)?;
    let key = unwrap_backup_key(dek, &header)?;
    Ok((header, key))
}

/// Codifica un respaldo para transportarlo por JSON (solo si es pequeño); no se usa
/// en el flujo principal, que sube el archivo por la API de restauración.
pub fn parse_header_from_upload(bytes: &[u8]) -> AppResult<BackupHeader> {
    let (h, _) = parse_envelope(bytes)?;
    Ok(h)
}

/// Calcula el identificador de custodia del respaldo (si tiene).
pub fn header_custodian(header: &BackupHeader) -> Option<&CustodianBinding> {
    header.vault.custodian.as_ref()
}

// (Las funciones de este módulo no usan la API de exportación SQLCipher directa;
//  la copia abierta se obtiene con la API de respaldo de SQLite.)
