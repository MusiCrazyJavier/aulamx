// SPDX-License-Identifier: GPL-3.0-or-later
//! App custodia de AulaMX. Vive en un dispositivo separado del servidor.
//!
//! Guarda la clave privada X25519 y las llaves de las instalaciones
//! importadas, cifradas con una contraseña maestra (Argon2id + XChaCha20).
//! Comandos:
//!   aulamx-custodian init
//!   aulamx-custodian import [CÓDIGO]
//!   aulamx-custodian respond [RETO]
//!   aulamx-custodian status

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use aulamx_core::crypto::{
    b64d, b64e, decrypt_xchacha, derive_key, encrypt_xchacha, random_array, Dek,
};
use aulamx_core::custody::{
    accept_import_code, enrollment_code, key_id_for, new_custodian_secret, parse_challenge_code,
    public_key_of, respond_to_challenge, ChallengeMode,
};
use aulamx_core::error::{AppError, AppResult};
use aulamx_core::fsutil::{ensure_private_dir, read_regular_limited, write_private_atomic};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use x25519_dalek::StaticSecret;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[derive(Serialize, Deserialize)]
struct CustodianFile {
    version: u32,
    public_key_b64: String,
    key_id: String,
    created_at: String,
    salt_b64: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

#[derive(Serialize, Deserialize, Default, Zeroize, ZeroizeOnDrop)]
struct SecretPayload {
    secret_key_b64: String,
    vaults: Vec<StoredVault>,
}

#[derive(Serialize, Deserialize, Clone, Zeroize, ZeroizeOnDrop)]
struct StoredVault {
    vault_id: String,
    label: String,
    dek_b64: String,
    imported_at: String,
}

fn aad_for(public_key_b64: &str) -> Vec<u8> {
    let mut aad = b"aulamx-custodian-file-v1|".to_vec();
    aad.extend_from_slice(public_key_b64.as_bytes());
    aad
}

fn default_state_path() -> PathBuf {
    if let Ok(p) = std::env::var("AULAMX_CUSTODIAN_STATE") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local/share"));
    base.join("aulamx-custodian").join("custodia.json")
}

fn ask_passphrase(confirm: bool) -> AppResult<Zeroizing<String>> {
    let mut from_env = false;
    let p = if let Ok(env_pass) = std::env::var("AULAMX_CUSTODIAN_PASSPHRASE") {
        from_env = true;
        Zeroizing::new(env_pass)
    } else {
        Zeroizing::new(
            rpassword::prompt_password("Contraseña maestra de custodia: ")
                .map_err(|e| AppError::Internal(format!("no se pudo leer la contraseña: {e}")))?,
        )
    };
    let len = p.chars().count();
    if len < 10 {
        return Err(AppError::BadRequest("La contraseña maestra debe tener al menos 10 caracteres.".into()));
    }
    if len > 256 {
        return Err(AppError::BadRequest("La contraseña maestra no puede exceder 256 caracteres.".into()));
    }
    if confirm && !from_env {
        let p2 = Zeroizing::new(
            rpassword::prompt_password("Repite la contraseña maestra: ")
                .map_err(|e| AppError::Internal(format!("no se pudo leer la contraseña: {e}")))?,
        );
        if p.as_str() != p2.as_str() {
            return Err(AppError::BadRequest("Las contraseñas no coinciden.".into()));
        }
    }
    Ok(p)
}

fn prompt_line(label: &str) -> AppResult<String> {
    print!("{label}");
    io::stdout().flush().ok();
    let mut line = String::new();
    io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok(line.trim().to_string())
}

fn read_state(path: &Path) -> AppResult<CustodianFile> {
    let bytes = read_regular_limited(path, 8 * 1024 * 1024).map_err(|_| {
        AppError::BadRequest(format!(
            "No se encontró el archivo de custodia en {}. Ejecuta primero «aulamx-custodian init».",
            path.display()
        ))
    })?;
    serde_json::from_slice(&bytes).map_err(|e| AppError::Internal(format!("archivo de custodia ilegible: {e}")))
}

fn write_state(path: &Path, file: &CustodianFile) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let dedicated = parent.file_name().and_then(|s| s.to_str()) == Some("aulamx-custodian");
            if dedicated {
                ensure_private_dir(parent)?;
            } else {
                fs::create_dir_all(parent)?;
            }
        }
    }
    let bytes = serde_json::to_vec_pretty(file)?;
    write_private_atomic(path, &bytes)
}

fn unlock(path: &Path) -> AppResult<(CustodianFile, SecretPayload, StaticSecret, Zeroizing<String>)> {
    let file = read_state(path)?;
    if file.version != 1 {
        return Err(AppError::BadRequest("Versión de archivo de custodia no soportada.".into()));
    }
    let pass = ask_passphrase(false)?;
    let salt = b64d(&file.salt_b64)?;
    let nonce_vec = b64d(&file.nonce_b64)?;
    let nonce: [u8; 24] = nonce_vec
        .try_into()
        .map_err(|_| AppError::BadRequest("Archivo de custodia corrupto (nonce).".into()))?;
    let ct = b64d(&file.ciphertext_b64)?;
    let key = derive_key(&pass, &salt)?;
    let plain = Zeroizing::new(
        decrypt_xchacha(&key, &nonce, &ct, &aad_for(&file.public_key_b64))
            .map_err(|_| AppError::BadRequest("Contraseña maestra incorrecta o archivo de custodia alterado.".into()))?,
    );
    let payload: SecretPayload =
        serde_json::from_slice(&plain).map_err(|_| AppError::BadRequest("Contenido de custodia ilegible.".into()))?;
    let secret_bytes = Zeroizing::new(b64d(&payload.secret_key_b64)?);
    let arr: [u8; 32] = secret_bytes
        .as_slice()
        .try_into()
        .map_err(|_| AppError::BadRequest("Clave secreta de custodia inválida.".into()))?;
    let arr = Zeroizing::new(arr);
    let secret = StaticSecret::from(*arr);
    if b64e(&public_key_of(&secret)) != file.public_key_b64 {
        return Err(AppError::BadRequest("La clave pública del archivo no coincide con su secreto.".into()));
    }
    Ok((file, payload, secret, pass))
}

fn save_unlocked(path: &Path, file: &CustodianFile, payload: &SecretPayload, pass: &str) -> AppResult<()> {
    let salt = random_array::<16>();
    let nonce = random_array::<24>();
    let key = derive_key(pass, &salt)?;
    let plain = Zeroizing::new(serde_json::to_vec(payload)?);
    let ct = encrypt_xchacha(&key, &nonce, &plain, &aad_for(&file.public_key_b64))?;
    let updated = CustodianFile {
        version: 1,
        public_key_b64: file.public_key_b64.clone(),
        key_id: file.key_id.clone(),
        created_at: file.created_at.clone(),
        salt_b64: b64e(&salt),
        nonce_b64: b64e(&nonce),
        ciphertext_b64: b64e(&ct),
    };
    write_state(path, &updated)
}

fn cmd_init(path: &Path, force: bool) -> AppResult<()> {
    if aulamx_core::fsutil::is_symlink(path) {
        return Err(AppError::BadRequest("El archivo de custodia no puede ser un enlace simbólico.".into()));
    }
    if path.exists() && !force {
        return Err(AppError::Conflict(format!(
            "Ya existe un archivo de custodia en {}. No se sobrescribe para no perder las llaves. Usa otro --state.",
            path.display()
        )));
    }
    let pass = ask_passphrase(true)?;
    let secret = new_custodian_secret();
    let public = public_key_of(&secret);
    let file = CustodianFile {
        version: 1,
        public_key_b64: b64e(&public),
        key_id: key_id_for(&public),
        created_at: Utc::now().to_rfc3339(),
        salt_b64: String::new(),
        nonce_b64: String::new(),
        ciphertext_b64: String::new(),
    };
    let payload = SecretPayload {
        secret_key_b64: b64e(&secret.to_bytes()),
        vaults: Vec::new(),
    };
    save_unlocked(path, &file, &payload, &pass)?;
    println!();
    println!("Custodia creada en: {}", path.display());
    println!("Huella de la custodia: {}", file.key_id);
    println!();
    println!("CÓDIGO DE INSCRIPCIÓN (pégalo en AulaMX → configuración inicial o Custodia):");
    println!("{}", enrollment_code(&public));
    println!();
    println!("IMPORTANTE: guarda el archivo de custodia en un lugar seguro y separado del equipo de AulaMX.");
    println!("Sin este archivo y su contraseña no se puede recuperar la llave maestra.");
    Ok(())
}

fn cmd_import(path: &Path, code_arg: Option<String>) -> AppResult<()> {
    let code = match code_arg {
        Some(c) if !c.trim().is_empty() => c,
        _ => prompt_line("Pega el CÓDIGO DE IMPORTACIÓN de AulaMX: ")?,
    };
    let (file, mut payload, secret, pass) = unlock(path)?;
    let (vault_id, label, dek) = accept_import_code(&secret, &code)?;
    let now = Utc::now().to_rfc3339();
    if let Some(v) = payload.vaults.iter_mut().find(|v| v.vault_id == vault_id) {
        v.label = label.clone();
        v.dek_b64 = b64e(dek.as_bytes());
        v.imported_at = now;
        println!("Instalación actualizada en la custodia.");
    } else {
        payload.vaults.push(StoredVault {
            vault_id: vault_id.clone(),
            label: label.clone(),
            dek_b64: b64e(dek.as_bytes()),
            imported_at: now,
        });
        println!("Instalación importada a la custodia.");
    }
    save_unlocked(path, &file, &payload, &pass)?;
    println!("  Plantel / etiqueta: {}", if label.is_empty() { "(sin etiqueta)" } else { &label });
    println!("  ID de bóveda: {vault_id}");
    println!("  Instalaciones guardadas: {}", payload.vaults.len());
    Ok(())
}

fn cmd_respond(path: &Path, code_arg: Option<String>) -> AppResult<()> {
    let code = match code_arg {
        Some(c) if !c.trim().is_empty() => c,
        _ => prompt_line("Pega el RETO de AulaMX: ")?,
    };
    let parsed = parse_challenge_code(&code)?;
    let (_, payload, secret, _pass) = unlock(path)?;
    let Some(v) = payload.vaults.iter().find(|v| v.vault_id == parsed.vault_id) else {
        return Err(AppError::BadRequest(format!(
            "Esta custodia no tiene la llave de la bóveda {}. Importa primero el código de importación de esa instalación.",
            parsed.vault_id
        )));
    };
    let dek_bytes = Zeroizing::new(b64d(&v.dek_b64)?);
    let dek = Dek::from_slice(&dek_bytes)?;
    let recovery_pin: Option<Zeroizing<String>> = match parsed.mode {
        ChallengeMode::Dek => {
            println!("Reto de llave maestra verificable con la DEK de la instalación (modo D).");
            None
        }
        ChallengeMode::RecoveryPin => {
            println!("Reto de recuperación de respaldo (modo P).");
            println!("Se requiere la clave de autorización de recuperación capturada en AulaMX.");
            let p = if let Ok(p) = std::env::var("AULAMX_CUSTODIAN_RECOVERY_PIN") {
                Zeroizing::new(p)
            } else {
                Zeroizing::new(
                    rpassword::prompt_password("Clave de autorización de recuperación: ")
                        .map_err(|e| AppError::Internal(format!("no se pudo leer la clave de autorización: {e}")))?,
                )
            };
            Some(p)
        }
    };
    let now = Utc::now().timestamp();
    let response = respond_to_challenge(
        &secret,
        &parsed.vault_id,
        &dek,
        &code,
        now,
        recovery_pin.as_ref().map(|p| p.as_str()),
    )?;
    println!();
    println!("RESPUESTA DE LLAVE MAESTRA (válida para el día UTC actual, un solo reto):");
    println!("{response}");
    println!();
    println!("Pégala en AulaMX. El reto expira a los 10 minutos y la autorización resultante dura 24 horas.");
    Ok(())
}

fn cmd_status(path: &Path) -> AppResult<()> {
    let (file, payload, _, _) = unlock(path)?;
    println!("Archivo: {}", path.display());
    println!("Huella de custodia: {}", file.key_id);
    println!("Creada: {}", file.created_at);
    println!("Instalaciones importadas: {}", payload.vaults.len());
    for v in &payload.vaults {
        println!("  - {} · bóveda {} · importada {}", v.label, v.vault_id, v.imported_at);
    }
    Ok(())
}

fn usage() {
    println!(
        "AulaMX Custodia\n\nUso:\n  aulamx-custodian init [--state ARCHIVO] [--force]\n  aulamx-custodian import [CÓDIGO] [--state ARCHIVO]\n  aulamx-custodian respond [RETO AMXQ2] [--state ARCHIVO]\n  aulamx-custodian status [--state ARCHIVO]\n\nVariables (automatización/pruebas): AULAMX_CUSTODIAN_STATE, AULAMX_CUSTODIAN_PASSPHRASE, AULAMX_CUSTODIAN_RECOVERY_PIN"
    );
}

fn interactive(path: &Path) {
    loop {
        println!();
        println!("=== AulaMX Custodia ===");
        println!("1) Inicializar custodia (solo la primera vez)");
        println!("2) Importar una instalación de AulaMX");
        println!("3) Responder un reto (obtener llave maestra)");
        println!("4) Ver estado");
        println!("5) Salir");
        let Ok(op) = prompt_line("Elige una opción: ") else { return };
        let res = match op.as_str() {
            "1" => cmd_init(path, false),
            "2" => cmd_import(path, None),
            "3" => cmd_respond(path, None),
            "4" => cmd_status(path),
            "5" | "q" | "" => return,
            _ => {
                println!("Opción no válida.");
                continue;
            }
        };
        if let Err(e) = res {
            eprintln!("Error: {e}");
        }
    }
}

fn run() -> AppResult<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        interactive(&default_state_path());
        return Ok(());
    }
    let mut cmd: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut state_path = default_state_path();
    let mut force = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--state" => {
                i += 1;
                if let Some(p) = args.get(i) {
                    state_path = PathBuf::from(p);
                }
            }
            "--force" => force = true,
            "--help" | "-h" | "help" => {
                usage();
                return Ok(());
            }
            other => {
                if cmd.is_none() {
                    cmd = Some(other.to_string());
                } else {
                    positional.push(other.to_string());
                }
            }
        }
        i += 1;
    }
    match cmd.as_deref() {
        Some("init") => cmd_init(&state_path, force),
        Some("import") => cmd_import(&state_path, positional.first().cloned()),
        Some("respond") => cmd_respond(&state_path, positional.first().cloned()),
        Some("status") | Some("list") => cmd_status(&state_path),
        _ => {
            usage();
            Ok(())
        }
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

#[allow(dead_code)]
fn _base64_std(s: &str) -> Option<Vec<u8>> {
    STANDARD.decode(s).ok()
}
