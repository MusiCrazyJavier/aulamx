// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::crypto::{
    generate_password, hash_password, unwrap_dek_with_password, verify_dummy_password, verify_password,
    validate_password_policy, Dek, Vault,
};
use crate::db::{
    audit, get_school, now_iso, read_vault, today_local, validate_date, write_vault, write_vault as persist_vault,
    row_to_user, ROL_AUTORIDAD, ROL_DIRECTOR, ROL_DOCENTE, ROL_SECRETARIA, ROL_SUBDIRECTOR,
};
use crate::error::{AppError, AppResult};
use crate::models::{
    CreateUserRequest, UpdateUserRequest, UserCreatedResponse, UserInfo,
};

fn user_validity_ok(user: &UserInfo) -> bool {
    if !user.activo {
        return false;
    }
    let today = today_local();
    if let Some(vf) = &user.valid_from {
        if !vf.is_empty() && today.as_str() < vf.as_str() {
            return false;
        }
    }
    if let Some(vu) = &user.valid_until {
        if !vu.is_empty() && today.as_str() > vu.as_str() {
            return false;
        }
    }
    true
}

pub fn ensure_account_usable(user: &UserInfo) -> AppResult<()> {
    if !user_validity_ok(user) {
        return Err(AppError::AccountDisabled);
    }
    Ok(())
}

pub fn get_user(conn: &Connection, id: i64) -> AppResult<UserInfo> {
    conn.query_row(
        "SELECT id, username, nombre, rol, activo, must_change_password, valid_from, valid_until, last_login, created_at
         FROM users WHERE id = ?1",
        params![id],
        row_to_user,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".into()))
}

pub fn get_user_by_username(conn: &Connection, username: &str) -> AppResult<Option<UserInfo>> {
    Ok(conn
        .query_row(
            "SELECT id, username, nombre, rol, activo, must_change_password, valid_from, valid_until, last_login, created_at
             FROM users WHERE username = ?1 COLLATE NOCASE",
            params![username.trim()],
            row_to_user,
        )
        .optional()?)
}

pub fn list_users(conn: &Connection) -> AppResult<Vec<UserInfo>> {
    let mut stmt = conn.prepare(
        "SELECT id, username, nombre, rol, activo, must_change_password, valid_from, valid_until, last_login, created_at
         FROM users ORDER BY CASE rol WHEN 'director' THEN 0 WHEN 'subdirector' THEN 1 WHEN 'autoridad' THEN 2 WHEN 'docente' THEN 3 ELSE 4 END, nombre",
    )?;
    let rows = stmt.query_map([], row_to_user)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Valida credenciales contra la base ya abierta. Registra intentos fallidos.
pub fn authenticate(conn: &Connection, username: &str, password: &str) -> AppResult<UserInfo> {
    let username = username.trim();
    if username.is_empty() || username.chars().count() > 64 || password.is_empty() || password.len() > 256 {
        verify_dummy_password(password);
        return Err(AppError::Unauthorized);
    }
    let row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, password_hash FROM users WHERE username = ?1 COLLATE NOCASE",
            params![username],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((id, hash)) = row else {
        // Tiempo comparable al de una cuenta existente para no filtrar usuarios.
        verify_dummy_password(password);
        let _ = audit(conn, None, username, "anonimo", "login_fallido", Some("usuario"), None, "Usuario inexistente");
        return Err(AppError::Unauthorized);
    };
    if !verify_password(password, &hash) {
        let _ = audit(conn, Some(id), username, "anonimo", "login_fallido", Some("usuario"), Some(&id.to_string()), "Contraseña incorrecta");
        return Err(AppError::Unauthorized);
    }
    let user = get_user(conn, id)?;
    if !user_validity_ok(&user) {
        let _ = audit(conn, Some(id), &user.username, &user.rol, "login_rechazado", Some("usuario"), Some(&id.to_string()), "Cuenta inactiva o fuera de vigencia");
        return Err(AppError::AccountDisabled);
    }
    conn.execute("UPDATE users SET last_login = ?1 WHERE id = ?2", params![now_iso(), id])?;
    let user = get_user(conn, id)?;
    let _ = audit(conn, Some(id), &user.username, &user.rol, "login", Some("usuario"), Some(&id.to_string()), "");
    Ok(user)
}

/// Cambia la contraseña, vuelve a envolver la DEK y persiste el vault.
pub fn change_password(
    conn: &Connection,
    data_dir: &Path,
    user: &UserInfo,
    current_password: &str,
    new_password: &str,
    dek: &Dek,
) -> AppResult<UserInfo> {
    if current_password.is_empty() || current_password.len() > 256 {
        return Err(AppError::BadRequest("La contraseña actual no es correcta.".into()));
    }
    let hash: String = conn.query_row(
        "SELECT password_hash FROM users WHERE id = ?1",
        params![user.id],
        |r| r.get(0),
    )?;
    if !verify_password(current_password, &hash) {
        return Err(AppError::BadRequest("La contraseña actual no es correcta.".into()));
    }
    validate_password_policy(new_password)?;
    if current_password == new_password {
        return Err(AppError::BadRequest("La contraseña nueva debe ser diferente de la actual.".into()));
    }
    if user.rol == ROL_AUTORIDAD {
        // Las cuentas de autoridad no tienen envoltura de DEK: solo cambian su hash.
        let new_hash = hash_password(new_password)?;
        let tx = conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE users SET password_hash = ?1, must_change_password = 0 WHERE id = ?2",
            params![new_hash, user.id],
        )?;
        tx.commit()?;
        let _ = audit(conn, Some(user.id), &user.username, &user.rol, "cambio_password", Some("usuario"), Some(&user.id.to_string()), "cuenta de autoridad");
        return get_user(conn, user.id);
    }
    let old_vault = read_vault(data_dir)?.ok_or_else(|| AppError::Internal("No existe vault.json".into()))?;
    let mut new_vault = old_vault.clone();
    let new_hash = hash_password(new_password)?;
    let wrap = new_vault.wrap_for(user.id, &user.username, dek, new_password)?;
    new_vault.upsert_wrap(wrap);
    // La actualización de la base y la nueva envoltura del vault se confirman
    // juntas; si el commit falla se restaura el vault anterior.
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 0 WHERE id = ?2",
        params![new_hash, user.id],
    )?;
    write_vault(data_dir, &new_vault)?;
    if let Err(e) = tx.commit() {
        let _ = write_vault(data_dir, &old_vault);
        return Err(e.into());
    }
    let _ = audit(conn, Some(user.id), &user.username, &user.rol, "cambio_password", Some("usuario"), Some(&user.id.to_string()), "");
    get_user(conn, user.id)
}

pub(crate) fn validate_username(username: &str) -> AppResult<String> {
    let u = username.trim().to_lowercase();
    if u.len() < 3 || u.len() > 32 || !u.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-') {
        return Err(AppError::BadRequest(
            "El usuario debe tener de 3 a 32 caracteres: letras minúsculas, números, punto, guion o guion bajo.".into(),
        ));
    }
    Ok(u)
}

pub(crate) fn valid_person_name(raw: &str) -> bool {
    let n = raw.trim();
    !n.is_empty() && n.chars().count() <= 120 && !n.chars().any(|c| c.is_control())
}

pub(crate) fn validate_rol(rol: &str) -> AppResult<()> {
    if matches!(rol, ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE | ROL_SECRETARIA) {
        Ok(())
    } else {
        Err(AppError::BadRequest(
            "Rol inválido. Las cuentas de autoridad solo se gestionan desde la consola de autoridad o el levantamiento inicial.".into(),
        ))
    }
}

fn active_subdirectors(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM users WHERE rol = 'subdirector' AND activo = 1", [], |r| r.get(0),
    )?)
}

fn reject_authority_target(target: &UserInfo) -> AppResult<()> {
    if target.rol == ROL_AUTORIDAD {
        return Err(AppError::Forbidden(
            "Las cuentas de autoridad están protegidas: solo otra autoridad puede gestionarlas.".into(),
        ));
    }
    Ok(())
}

fn validate_validity(rol: &str, from: &Option<String>, until: &Option<String>) -> AppResult<(Option<String>, Option<String>)> {
    let clean = |v: &Option<String>| -> AppResult<Option<String>> {
        match v.as_deref().map(str::trim) {
            None | Some("") => Ok(None),
            Some(s) => {
                validate_date(s)?;
                Ok(Some(s.to_string()))
            }
        }
    };
    let f = clean(from)?;
    let u = clean(until)?;
    if let (Some(a), Some(b)) = (&f, &u) {
        if a > b {
            return Err(AppError::BadRequest("La vigencia de la cuenta termina antes de iniciar.".into()));
        }
    }
    if rol != ROL_SECRETARIA && (f.is_some() || u.is_some()) {
        return Err(AppError::BadRequest("Solo las cuentas de secretaría usan vigencia temporal.".into()));
    }
    Ok((f, u))
}

pub fn create_user(
    conn: &Connection,
    data_dir: &Path,
    actor: &UserInfo,
    req: &CreateUserRequest,
    dek: &Dek,
) -> AppResult<UserCreatedResponse> {
    let username = validate_username(&req.username)?;
    validate_rol(&req.rol)?;
    if req.rol == ROL_DIRECTOR {
        return Err(AppError::Forbidden(
            "La asignación de un nuevo director(a) se realiza mediante la entrega de dirección o la consola de autoridad.".into(),
        ));
    }
    if req.rol == ROL_SUBDIRECTOR && active_subdirectors(conn)? >= 1 {
        return Err(AppError::Conflict("Ya existe un subdirector activo. Inhabilítalo antes de asignar otro.".into()));
    }
    if !valid_person_name(&req.nombre) {
        return Err(AppError::BadRequest(
            "El nombre es obligatorio, máximo 120 caracteres y sin caracteres de control.".into(),
        ));
    }
    if get_user_by_username(conn, &username)?.is_some() {
        return Err(AppError::Conflict("Ese nombre de usuario ya existe.".into()));
    }
    let (valid_from, valid_until) = validate_validity(&req.rol, &req.valid_from, &req.valid_until)?;
    let password = generate_password();
    let hash = hash_password(&password)?;
    let old_vault = read_vault(data_dir)?.ok_or_else(|| AppError::Internal("No existe vault.json".into()))?;
    let mut new_vault = old_vault.clone();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO users(username, nombre, rol, password_hash, activo, must_change_password, valid_from, valid_until, created_at)
         VALUES (?1,?2,?3,?4,1,1,?5,?6,?7)",
        params![username, req.nombre.trim(), req.rol, hash, valid_from, valid_until, now_iso()],
    )?;
    let id = tx.last_insert_rowid();
    let wrap = new_vault.wrap_for(id, &username, dek, &password)?;
    new_vault.upsert_wrap(wrap);
    persist_vault(data_dir, &new_vault)?;
    if let Err(e) = tx.commit() {
        let _ = persist_vault(data_dir, &old_vault);
        return Err(e.into());
    }
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "usuario_creado",
        Some("usuario"),
        Some(&id.to_string()),
        &format!("usuario={username}; rol={}", req.rol),
    );
    let user = get_user(conn, id)?;
    Ok(UserCreatedResponse {
        user,
        temporary_password: password,
    })
}

pub fn active_directors(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT count(*) FROM users WHERE rol = 'director' AND activo = 1",
        [],
        |r| r.get(0),
    )?)
}

pub fn update_user(
    conn: &Connection,
    actor: &UserInfo,
    user_id: i64,
    req: &UpdateUserRequest,
) -> AppResult<UserInfo> {
    let target = get_user(conn, user_id)?;
    reject_authority_target(&target)?;
    validate_rol(&req.rol)?;
    if target.rol == ROL_DIRECTOR && target.id != actor.id {
        return Err(AppError::Forbidden(
            "La cuenta de otro director(a) solo puede reemplazarse o restituirse mediante la consola de autoridad.".into(),
        ));
    }
    if req.rol == ROL_DIRECTOR && target.rol != ROL_DIRECTOR {
        return Err(AppError::Forbidden(
            "No se puede promover directamente a director(a); usa la entrega de dirección o la consola de autoridad.".into(),
        ));
    }
    if !valid_person_name(&req.nombre) {
        return Err(AppError::BadRequest(
            "El nombre es obligatorio, máximo 120 caracteres y sin caracteres de control.".into(),
        ));
    }
    let (valid_from, valid_until) = validate_validity(&req.rol, &req.valid_from, &req.valid_until)?;
    if req.rol == ROL_SUBDIRECTOR && req.activo {
        let other: i64 = conn.query_row(
            "SELECT count(*) FROM users WHERE rol = 'subdirector' AND activo = 1 AND id <> ?1",
            params![user_id], |r| r.get(0),
        )?;
        if other > 0 {
            return Err(AppError::Conflict("Ya existe otro subdirector activo.".into()));
        }
    }
    if target.id == actor.id {
        if req.rol != target.rol || !req.activo {
            return Err(AppError::BadRequest("No puedes quitarte tu propio rol ni desactivar tu propia cuenta.".into()));
        }
    }
    if target.rol == ROL_DIRECTOR && target.activo && (req.rol != ROL_DIRECTOR || !req.activo) && active_directors(conn)? <= 1 {
        return Err(AppError::BadRequest("Debe existir al menos un director activo.".into()));
    }
    conn.execute(
        "UPDATE users SET nombre = ?1, rol = ?2, activo = ?3, valid_from = ?4, valid_until = ?5 WHERE id = ?6",
        params![req.nombre.trim(), req.rol, req.activo as i64, valid_from, valid_until, user_id],
    )?;
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "usuario_actualizado",
        Some("usuario"),
        Some(&user_id.to_string()),
        &format!("rol={}; activo={}; vigencia={:?}..{:?}", req.rol, req.activo, valid_from, valid_until),
    );
    get_user(conn, user_id)
}

pub fn reset_password(
    conn: &Connection,
    data_dir: &Path,
    actor: &UserInfo,
    user_id: i64,
    dek: &Dek,
) -> AppResult<String> {
    let target = get_user(conn, user_id)?;
    reject_authority_target(&target)?;
    if target.rol == ROL_DIRECTOR && target.id != actor.id {
        return Err(AppError::Forbidden(
            "La contraseña de otro director(a) solo puede restablecerse mediante la consola de autoridad.".into(),
        ));
    }
    let password = generate_password();
    let hash = hash_password(&password)?;
    let old_vault = read_vault(data_dir)?.ok_or_else(|| AppError::Internal("No existe vault.json".into()))?;
    let mut new_vault = old_vault.clone();
    let wrap = new_vault.wrap_for(target.id, &target.username, dek, &password)?;
    new_vault.upsert_wrap(wrap);
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE users SET password_hash = ?1, must_change_password = 1 WHERE id = ?2",
        params![hash, user_id],
    )?;
    persist_vault(data_dir, &new_vault)?;
    if let Err(e) = tx.commit() {
        let _ = persist_vault(data_dir, &old_vault);
        return Err(e.into());
    }
    let _ = audit(
        conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "password_reseteado",
        Some("usuario"),
        Some(&user_id.to_string()),
        &format!("usuario={}", target.username),
    );
    Ok(password)
}

/// Verifica que las contraseñas de los usuarios del vault sigan correspondiendo
/// a usuarios de la base (se usa tras restaurar un respaldo).
pub fn verify_vault_matches_db(conn: &Connection, vault: &Vault) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "SELECT id, username FROM users
         WHERE rol <> 'autoridad' AND (activo = 1 OR rol IN ('director','docente'))",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    let mut count = 0;
    for r in rows {
        let (id, username) = r?;
        count += 1;
        if !vault.wraps.iter().any(|w| w.user_id == id && w.username.eq_ignore_ascii_case(&username)) {
            return Err(AppError::BadRequest(format!(
                "El respaldo no contiene la llave de acceso del usuario {username}."
            )));
        }
    }
    if count == 0 {
        return Err(AppError::BadRequest("El respaldo no contiene usuarios.".into()));
    }
    Ok(())
}

/// Prueba de helper de desbloqueo usando solo el vault (sin base abierta).
pub fn unlock_dek_from_vault(vault: &Vault, username: &str, password: &str) -> AppResult<Dek> {
    let wrap = vault
        .find_wrap(username)
        .ok_or(AppError::Unauthorized)?;
    unwrap_dek_with_password(&vault.vault_id, wrap, password).map_err(|_| AppError::Unauthorized)
}

#[allow(dead_code)]
pub fn school_name(conn: &Connection) -> String {
    get_school(conn).map(|s| s.nombre).unwrap_or_default()
}
