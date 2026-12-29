// SPDX-License-Identifier: GPL-3.0-or-later
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("No has iniciado sesión.")]
    Unauthorized,
    #[error("No tienes permiso para realizar esta acción: {0}")]
    Forbidden(String),
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("La base de datos está bloqueada. Un docente o el director debe iniciar sesión en el equipo anfitrión.")]
    Locked,
    #[error("Se requiere la llave maestra vigente de 24 horas.")]
    MasterRequired,
    #[error("La llave maestra expiró o no es válida. Genera un reto nuevo.")]
    MasterInvalid,
    #[error("La cuenta está desactivada o fuera de vigencia.")]
    AccountDisabled,
    #[error("Debes cambiar tu contraseña inicial antes de continuar.")]
    PasswordChangeRequired,
    #[error("Demasiados intentos fallidos. Espera unos minutos antes de volver a intentar.")]
    TooManyAttempts,
    #[error("Error interno: {0}")]
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Internal(format!("base de datos: {e}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Internal(format!("json: {e}"))
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::Internal(format!("entrada/salida: {e}"))
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(format!("{e:#}"))
    }
}
