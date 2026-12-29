// SPDX-License-Identifier: GPL-3.0-or-later
//! Utilidades de archivos con permisos privados y escritura atómica.
//!
//! AulaMX guarda bases cifradas, llaves envueltas, respaldos e instantáneas
//! temporales en disco. Aunque el contenido sensible va cifrado, se restringe
//! el acceso del sistema operativo (`0700` en directorios propios y `0600` en
//! archivos sensibles) y se evita dejar archivos parciales o en texto claro.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::crypto::random_hex;
use crate::error::{AppError, AppResult};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

/// Crea el directorio (si falta) y lo deja accesible solo al propietario.
pub fn ensure_private_dir(path: &Path) -> AppResult<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Ajusta los permisos de un archivo existente a `0600` (solo Unix).
pub fn set_private_file(path: &Path) -> AppResult<()> {
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    let _ = path;
    Ok(())
}

/// Escribe un archivo nuevo con permisos `0600` desde su creación.
/// Falla si la ruta ya existe (útil con nombres temporales aleatorios).
pub fn write_private_new(path: &Path, bytes: &[u8]) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Escribe un archivo sobrescribiéndolo de manera atómica (archivo temporal
/// en el mismo directorio + rename) y con permisos `0600`.
pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&parent)?;
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("archivo");
    let tmp = parent.join(format!(".{name}.{}.tmp", random_hex(6)));
    let _ = fs::remove_file(&tmp);
    let result = (|| -> AppResult<()> {
        write_private_new(&tmp, bytes)?;
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        {
            if let Ok(dir) = File::open(&parent) {
                let _ = dir.sync_all();
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Valida un nombre de archivo simple (sin ruta, sin `..`, sin controles).
pub fn is_safe_component(name: &str, max_len: usize) -> bool {
    let len = name.len();
    if len == 0 || len > max_len || name.starts_with('.') || name.contains("..") {
        return false;
    }
    name.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Indica si la ruta es un enlace simbólico (sin seguirlo).
pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

/// Lee un archivo regular rechazando enlaces simbólicos y tamaños excesivos.
pub fn read_regular_limited(path: &Path, max_bytes: usize) -> AppResult<Vec<u8>> {
    if is_symlink(path) {
        return Err(AppError::BadRequest("No se permite leer un enlace simbólico en una ruta sensible.".into()));
    }
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(AppError::BadRequest("La ruta no es un archivo regular.".into()));
    }
    if meta.len() > max_bytes as u64 {
        return Err(AppError::BadRequest("El archivo excede el tamaño permitido.".into()));
    }
    let mut bytes = Vec::with_capacity(meta.len().min(max_bytes as u64) as usize);
    file.take((max_bytes as u64).saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(AppError::BadRequest("El archivo excede el tamaño permitido.".into()));
    }
    Ok(bytes)
}

/// Limpia el directorio temporal de la instalación al arrancar. Solo borra
/// archivos regulares o enlaces dentro de `data_dir/tmp`.
pub fn cleanup_tmp_dir(data_dir: &Path) -> usize {
    let tmp = data_dir.join("tmp");
    let Ok(rd) = fs::read_dir(&tmp) else { return 0 };
    let mut removed = 0;
    for entry in rd.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if meta.is_file() || meta.file_type().is_symlink() {
            if fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}
