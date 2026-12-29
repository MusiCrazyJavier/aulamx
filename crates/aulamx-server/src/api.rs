// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;
use std::path::PathBuf;

use aulamx_core::analytics::{classroom_analytics, dashboard, student_card};
use aulamx_core::archive::{archive_student_detail, archive_students, list_archives};
use aulamx_core::attendance::{attendance_history, get_attendance, save_attendance};
use aulamx_core::authority::{
    activate_authority_with_recovery, count_active_authorities, count_activated_authorities,
    count_all_authorities, count_eligible_witnesses, count_pending_authorities,
    get_authority_act_evidence, list_authority_acts, list_authority_staff, recover_authority_with_code,
    regenerate_recovery_codes, AssignDirectorRequest, ManageAuthorityRequest,
};
use aulamx_core::authority_requests::{
    cancel_request, create_authority_request, create_director_request, create_rescue_request,
    execute_request, get_request_evidence, list_my_requests, list_pending_for_witness, sign_request,
    SignRequestExecution,
};
use aulamx_core::backup::{create_backup, export_decrypted, inspect_backup, install_restored_db, list_backups, parse_header_from_upload, prepare_restore, unwrap_backup_key, RestoreSummary};
use aulamx_core::catalog::{
    catalog_json, curriculum_for, default_eval_mode, eval_mode_permitido, limites_numericos,
};
use aulamx_core::classrooms::{
    create_classroom, get_classroom, get_items, list_classrooms, require_view_classroom,
    unassign_teacher_classrooms, update_classroom,
};
use aulamx_core::coverages::{
    create_coverage, end_coverage, list_classroom_coverages, make_coverage_permanent,
    CoverageRow, CreateCoverageRequest, EndCoverageRequest,
};
use aulamx_core::crypto::{b64d, verify_dummy_password};
use aulamx_core::custody::{
    bind_custodian, build_import_code, challenge_auth_key_from_dek, challenge_auth_key_from_recovery_pin,
    create_master_challenge, parse_enrollment_code, utc_rfc3339, verify_master_response, ChallengeMode,
};
use aulamx_core::cycle::{close_cycle, close_preview, CloseCycleRequest};
use aulamx_core::db::{
    audit, get_periods, get_school, open_encrypted, read_vault, set_periods, set_school, today_local,
    validate_periods, validate_school, write_vault, MAX_AUTORIDADES_ACTIVAS, ROL_AUTORIDAD,
    ROL_DIRECTOR, ROL_DOCENTE, ROL_SUBDIRECTOR,
};
use aulamx_core::error::{AppError, AppResult};
use aulamx_core::face::FaceEngine;
use aulamx_core::face_service::{delete_face, enroll_face, recognize_classroom};
use aulamx_core::fsutil::{ensure_private_dir, write_private_new};
use aulamx_core::grades::{get_grades, save_grades};
use aulamx_core::models::*;
use aulamx_core::reports::{
    attendance_pdf, attendance_xlsx, boletas_pdf, grades_xlsx, group_summary_pdf, report_history,
};
use aulamx_core::students::{baja_student, create_student, get_pca_for, get_student, list_students, set_pca, update_student};
use aulamx_core::users::{
    authenticate, change_password, create_user, list_users, reset_password, unlock_dek_from_vault, update_user,
};
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Extension, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{TimeZone, Utc};
use serde::Deserialize;
use serde_json::json;
use zeroize::Zeroizing;

use crate::{
    clear_session_cookie, cookie_value, now_epoch, resolve_backup_dir, session_cookie, token_hash, AppState, MasterGrant,
    OpenDb, PendingRestore, Runtime, Transport, SESSION_COOKIE,
};

pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        ApiError(e)
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        ApiError(AppError::from(e))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code) = match &self.0 {
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized"),
            AppError::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden"),
            AppError::BadRequest(_) => (StatusCode::BAD_REQUEST, "bad_request"),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            AppError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            AppError::Locked => (StatusCode::LOCKED, "locked"),
            AppError::MasterRequired => (StatusCode::FORBIDDEN, "master_required"),
            AppError::MasterInvalid => (StatusCode::FORBIDDEN, "master_invalid"),
            AppError::AccountDisabled => (StatusCode::FORBIDDEN, "account_disabled"),
            AppError::PasswordChangeRequired => (StatusCode::FORBIDDEN, "password_change_required"),
            AppError::TooManyAttempts => (StatusCode::TOO_MANY_REQUESTS, "too_many_attempts"),
            AppError::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        let message = match &self.0 {
            AppError::Internal(detail) => {
                // El detalle técnico queda solo en el registro local.
                tracing::error!("Error interno de AulaMX: {detail}");
                "Error interno del servidor. Revisa el registro de AulaMX.".to_string()
            }
            other => other.to_string(),
        };
        let body = Json(json!({ "error": message, "code": code }));
        (status, body).into_response()
    }
}

async fn api_no_store(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    res.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, max-age=0"),
    );
    res.headers_mut().insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    res
}

type ApiResult<T> = Result<T, ApiError>;

fn app_err<T>(r: AppResult<T>) -> ApiResult<T> {
    r.map_err(ApiError)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/setup/status", get(setup_status))
        .route("/setup", post(setup).layer(DefaultBodyLimit::max(64 * 1024)))
        .route("/catalog", get(catalog))
        .route("/catalog/curriculum", get(catalog_curriculum))
        .route("/tls/ca.pem", get(tls_ca))
        .route("/auth/login", post(login).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/auth/logout", post(logout).layer(DefaultBodyLimit::max(4 * 1024)))
        .route("/auth/lock", post(lock_base_handler).layer(DefaultBodyLimit::max(4 * 1024)))
        .route("/auth/me", get(me))
        .route("/auth/change-password", post(change_password_handler).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/classrooms", get(list_classrooms_handler).post(create_classroom_handler))
        .route("/classrooms/{id}", get(get_classroom_handler).put(update_classroom_handler))
        .route("/classrooms/{id}/coverages", get(list_coverages_handler).post(create_coverage_handler))
        .route("/coverages/{id}/end", post(end_coverage_handler))
        .route("/coverages/{id}/permanent", post(make_coverage_permanent_handler))
        .route("/classrooms/{id}/items", get(classroom_items))
        .route("/classrooms/{id}/students", get(list_students_handler).post(create_student_handler))
        .route("/students/{id}", get(get_student_handler).put(update_student_handler))
        .route("/students/{id}/baja", post(baja_student_handler))
        .route("/students/{id}/pca", get(get_pca_handler).put(set_pca_handler))
        .route("/students/{id}/card", get(student_card_handler))
        .route("/classrooms/{id}/attendance", get(get_attendance_handler).post(save_attendance_handler))
        .route("/classrooms/{id}/attendance/history", get(attendance_history_handler))
        .route("/classrooms/{id}/grades", get(get_grades_handler).put(save_grades_handler))
        .route("/classrooms/{id}/analytics", get(classroom_analytics_handler))
        .route("/classrooms/{id}/reconocer", post(recognize_handler))
        .route("/dashboard", get(dashboard_handler))
        .route("/students/{id}/face", post(enroll_face_handler).delete(delete_face_handler))
        .route("/face/status", get(face_status))
        .route("/reports/history", get(reports_history_handler))
        .route("/reports/boletas", post(report_boletas))
        .route("/reports/calificaciones.xlsx", post(report_grades_xlsx))
        .route("/reports/asistencia.pdf", post(report_attendance_pdf))
        .route("/reports/asistencia.xlsx", post(report_attendance_xlsx))
        .route("/reports/resumen.pdf", post(report_group_summary))
        .route("/teachers", get(list_teachers_handler))
        .route("/users", get(list_users_handler).post(create_user_handler))
        .route("/users/{id}", put(update_user_handler))
        .route("/users/{id}/reset-password", post(reset_password_handler))
        .route("/authority/activate", post(authority_activate_handler).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/authority/recover", post(authority_recover_handler).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/authority/recovery-codes", post(authority_regenerate_recovery_handler).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/authority/status", get(authority_status_handler))
        .route("/authority/staff", get(authority_staff_handler))
        .route("/authority/rescue/candidates", get(authority_rescue_candidates_handler))
        .route("/authority/sign-requests/director", post(authority_create_director_request_handler).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/authority/sign-requests/authority", post(authority_create_authority_request_handler).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/authority/sign-requests/rescue", post(authority_create_rescue_request_handler).layer(DefaultBodyLimit::max(16 * 1024 * 1024)))
        .route("/authority/sign-requests/mine", get(authority_sign_requests_mine_handler))
        .route("/authority/sign-requests/pending", get(authority_sign_requests_pending_handler))
        .route("/authority/sign-requests/{id}/sign", post(authority_sign_request_sign_handler).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/authority/sign-requests/{id}/execute", post(authority_sign_request_execute_handler).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/authority/sign-requests/{id}/cancel", post(authority_sign_request_cancel_handler).layer(DefaultBodyLimit::max(4 * 1024)))
        .route("/authority/sign-requests/{id}/evidence", get(authority_sign_request_evidence_handler))
        .route("/authority/acts", get(authority_acts_handler))
        .route("/authority/acts/{id}/evidence", get(authority_evidence_handler))
        .route("/audit", get(audit_handler))
        .route("/config", get(get_config_handler).put(update_config_handler))
        .route("/custody", get(custody_status_handler).post(enroll_custody_handler))
        .route("/backups", get(list_backups_handler).post(create_backup_handler))
        .route("/export/database", post(export_database_handler))
        .route("/master/status", get(master_status_handler))
        .route("/master/challenge", post(master_challenge_handler))
        .route("/master/respond", post(master_respond_handler))
        .route("/recovery/upload", post(recovery_upload).layer(DefaultBodyLimit::max(512 * 1024 * 1024)))
        .route("/recovery/challenge", post(recovery_challenge))
        .route("/recovery/respond", post(recovery_respond))
        .route("/recovery/apply", post(recovery_apply))
        .route("/cycle/close/preview", get(cycle_close_preview_handler))
        .route("/cycle/close", post(cycle_close_handler))
        .route("/archives", get(list_archives_handler))
        .route("/archives/{id}/students", get(archive_students_handler))
        .route("/archives/{id}/students/{student_id}", get(archive_student_detail_handler))
        .layer(middleware::from_fn(api_no_store))
        .fallback(api_not_found)
}

async fn api_not_found() -> ApiError {
    ApiError(AppError::NotFound("Ruta de API no encontrada.".into()))
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

fn json_response<T: serde::Serialize>(status: StatusCode, body: &T) -> ApiResult<Response> {
    let bytes = serde_json::to_vec(body).map_err(|e| ApiError(AppError::Internal(e.to_string())))?;
    Ok(Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(Body::from(bytes))
        .map_err(|e| ApiError(AppError::Internal(e.to_string())))?)
}

fn with_cookie(mut res: Response, cookie: &str) -> Response {
    if let Ok(v) = HeaderValue::from_str(cookie) {
        res.headers_mut().append(header::SET_COOKIE, v);
    }
    res
}

fn file_response(rep: ReportFile) -> ApiResult<Response> {
    let cd = format!("attachment; filename=\"{}\"", rep.filename.replace('"', ""));
    let mut res = Response::new(Body::from(rep.bytes));
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&rep.content_type).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&cd).unwrap_or(HeaderValue::from_static("attachment")),
    );
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

fn custody_status_of(vault: &aulamx_core::crypto::Vault) -> CustodyStatus {
    CustodyStatus {
        configurada: vault.custodian.is_some(),
        key_id: vault.custodian.as_ref().map(|c| c.key_id.clone()),
        enrolled_at: vault.custodian.as_ref().map(|c| c.enrolled_at.clone()),
        vault_id: vault.vault_id.clone(),
    }
}

fn now_date_utc_from_bucket(bucket: i64) -> String {
    Utc.timestamp_opt(bucket.saturating_mul(86_400), 0)
        .single()
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| bucket.to_string())
}

fn session_info(st: &AppState, rt: &Runtime, session_hash: &str, user: UserInfo, transport: Transport) -> AppResult<SessionInfo> {
    let db = rt.db_ref()?;
    let school = get_school(&db.conn)?;
    let periods = get_periods(&db.conn)?;
    let master_expires_at = rt.master_grant_active(session_hash, user.id).map(|g| utc_rfc3339(g.expires_at));
    Ok(SessionInfo {
        user,
        school,
        periods,
        es_anfitrion: transport == Transport::Local,
        lan_url: st.inner.lan_url.clone(),
        version: st.inner.opts.app_version.clone(),
        master_expires_at,
    })
}

// ---------------------------------------------------------------------------
// Salud, catálogo y configuración inicial
// ---------------------------------------------------------------------------

async fn health(State(st): State<AppState>, Extension(transport): Extension<Transport>) -> Json<serde_json::Value> {
    let rt = st.inner.runtime.lock();
    Json(json!({
        "ok": true,
        "needs_setup": rt.needs_setup(),
        "locked": rt.locked(),
        "local": transport == Transport::Local,
        "version": st.inner.opts.app_version,
        "lan_url": st.inner.lan_url,
        "tls_fingerprint": st.inner.tls_fingerprint
    }))
}

async fn setup_status(State(st): State<AppState>, Extension(transport): Extension<Transport>) -> Json<serde_json::Value> {
    let rt = st.inner.runtime.lock();
    Json(json!({
        "needs_setup": rt.needs_setup(),
        "locked": rt.locked(),
        "local": transport == Transport::Local,
        "can_setup": transport == Transport::Local && rt.needs_setup(),
        "lan_url": st.inner.lan_url,
        "version": st.inner.opts.app_version
    }))
}

async fn catalog() -> Json<serde_json::Value> {
    Json(catalog_json())
}

#[derive(Deserialize, Default)]
struct CatalogQuery {
    tipo_plantel: Option<String>,
    #[allow(dead_code)]
    cam_tipo: Option<String>,
    nivel: Option<String>,
    grado: Option<i64>,
    eval_mode: Option<String>,
    primaria_eval_mode: Option<String>,
    talleres: Option<String>,
}

async fn catalog_curriculum(Query(q): Query<CatalogQuery>) -> ApiResult<Json<serde_json::Value>> {
    let tipo = q.tipo_plantel.unwrap_or_else(|| "primaria".into());
    if !matches!(tipo.as_str(), "preescolar" | "primaria" | "secundaria" | "cam") {
        return Err(ApiError(AppError::BadRequest("Tipo de plantel inválido.".into())));
    }
    let nivel = q.nivel.unwrap_or_else(|| if tipo == "cam" { "primaria".into() } else { tipo.clone() });
    let grado = q.grado.unwrap_or(1);
    let primaria_mode = q.primaria_eval_mode.unwrap_or_else(|| "campos".into());
    let default_mode = default_eval_mode(&tipo, &nivel, &primaria_mode);
    let allowed: Vec<&str> = match tipo.as_str() {
        "cam" | "preescolar" => vec!["cualitativa"],
        "primaria" => vec!["numerico_campos", "numerico_asignaturas"],
        _ => vec!["numerico_asignaturas"],
    };
    let mode = q.eval_mode.unwrap_or_else(|| default_mode.to_string());
    if !allowed.contains(&mode.as_str()) || !eval_mode_permitido(&tipo, &mode) {
        return Err(ApiError(AppError::BadRequest(format!(
            "Modo de evaluación no permitido para este plantel. Permitidos: {}.",
            allowed.join(", ")
        ))));
    }
    if let Some(raw) = q.talleres.as_deref() {
        if raw.len() > 2000 {
            return Err(ApiError(AppError::BadRequest("La lista de talleres excede el tamaño permitido.".into())));
        }
    }
    let talleres: Vec<String> = q
        .talleres
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if talleres.len() > 12 || talleres.iter().any(|t| t.chars().count() > 70) {
        return Err(ApiError(AppError::BadRequest(
            "Máximo 12 talleres de hasta 70 caracteres cada uno.".into(),
        )));
    }
    let items = curriculum_for(&tipo, &nivel, grado, &mode, &talleres);
    let limites = limites_numericos(&nivel, grado, &mode);
    Ok(Json(json!({
        "eval_mode": mode,
        "modos_permitidos": allowed,
        "items": items,
        "limites": limites.map(|(min,max)| json!({"min":min,"max":max})),
    })))
}

async fn setup(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    Json(req): Json<SetupRequest>,
) -> ApiResult<Response> {
    if transport != Transport::Local {
        return Err(ApiError(AppError::Forbidden("La configuración inicial solo puede hacerse en el equipo anfitrión.".into())));
    }
    let data_dir = st.data_dir().to_path_buf();
    let mut rt = st.inner.runtime.lock();
    if !rt.needs_setup() {
        return Err(ApiError(AppError::Conflict("La instalación ya fue configurada.".into())));
    }
    let outcome = app_err(aulamx_core::db::setup_installation(&data_dir, &req))?;
    rt.vault = Some(outcome.vault);
    rt.db = Some(OpenDb { conn: outcome.conn, dek: outcome.dek });
    rt.touch_activity();
    let response = outcome.response;
    json_response(StatusCode::CREATED, &response)
}

async fn tls_ca(State(st): State<AppState>) -> ApiResult<Response> {
    let Some(pem) = st.inner.ca_pem.clone() else {
        return Err(ApiError(AppError::NotFound("TLS local no está disponible.".into())));
    };
    let mut res = Response::new(Body::from(pem));
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/x-pem-file"));
    res.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"aulamx-ca.pem\""),
    );
    if let Some(fp) = &st.inner.tls_fingerprint {
        if let Ok(v) = HeaderValue::from_str(fp) {
            res.headers_mut().insert(header::HeaderName::from_static("x-cert-sha256"), v);
        }
    }
    Ok(res)
}

// ---------------------------------------------------------------------------
// Autenticación
// ---------------------------------------------------------------------------

fn ensure_unlocked(rt: &mut Runtime, data_dir: &std::path::Path, username: &str, password: &str) -> AppResult<()> {
    if rt.db.is_some() {
        return Ok(());
    }
    let vault = rt.vault.clone().ok_or_else(|| AppError::Conflict("La instalación aún no está configurada.".into()))?;
    let dek = unlock_dek_from_vault(&vault, username, password).map_err(|_| AppError::Unauthorized)?;
    let db_path = data_dir.join(aulamx_core::db::DB_FILENAME);
    if !db_path.exists() {
        return Err(AppError::Locked);
    }
    let conn = open_encrypted(&db_path, &dek)?;
    let Some(user) = aulamx_core::users::get_user_by_username(&conn, username)? else {
        return Err(AppError::Unauthorized);
    };
    // Solo docentes, subdirección y dirección pueden desbloquear la base al
    // iniciar sesión, ya sea desde el equipo anfitrión o desde la red local.
    // Secretaría y autoridad nunca conservan la DEK.
    if !matches!(user.rol.as_str(), ROL_DIRECTOR | ROL_DOCENTE | ROL_SUBDIRECTOR) {
        return Err(AppError::Locked);
    }
    rt.vault = Some(vault);
    rt.db = Some(OpenDb { conn, dek });
    Ok(())
}

fn login_blocked(rt: &Runtime, key: &str, now: i64) -> bool {
    rt.login_attempts.get(key).map(|a| a.locked_until > now).unwrap_or(false)
}

fn login_record_failure(rt: &mut Runtime, key: &str, now: i64) {
    let a = rt.login_attempts.entry(key.to_string()).or_default();
    if now - a.last_fail > 900 {
        a.fails = 0;
    }
    a.fails += 1;
    a.last_fail = now;
    if a.fails >= 5 {
        a.locked_until = now + 300;
    }
}

fn login_account_known(rt: &Runtime, username: &str) -> bool {
    if let Some(db) = &rt.db {
        aulamx_core::users::get_user_by_username(&db.conn, username)
            .map(|u| u.is_some())
            .unwrap_or(false)
    } else {
        rt.vault
            .as_ref()
            .map(|v| v.find_wrap(username).is_some())
            .unwrap_or(false)
    }
}

async fn login(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    Json(req): Json<LoginRequest>,
) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let now = now_epoch();
    let username = req.username.trim();
    if username.is_empty() || req.password.is_empty() {
        return Err(ApiError(AppError::BadRequest("Usuario y contraseña son obligatorios.".into())));
    }
    if username.chars().count() > 64
        || req.password.len() > 256
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(ApiError(AppError::Unauthorized));
    }
    let key = username.to_lowercase();
    rt.cleanup(now);
    if login_blocked(&rt, &key, now) {
        return Err(ApiError(AppError::TooManyAttempts));
    }
    // Límite global de intentos de acceso por minuto (mitiga fuerza bruta
    // distribuida y agotamiento de CPU por Argon2id).
    if now - rt.login_window_start >= 60 {
        rt.login_window_start = now;
        rt.login_window_count = 0;
    }
    if rt.login_window_count >= 120 {
        return Err(ApiError(AppError::TooManyAttempts));
    }
    rt.login_window_count += 1;
    if rt.needs_setup() {
        return Err(ApiError(AppError::Conflict("La instalación aún no está configurada. Completa el asistente inicial.".into())));
    }
    let known = login_account_known(&rt, username);
    let data_dir = st.data_dir().to_path_buf();
    let was_locked = rt.db.is_none();
    let result: AppResult<UserInfo> = (|| {
        ensure_unlocked(&mut rt, &data_dir, username, &req.password)?;
        let db = rt.db.as_ref().ok_or(AppError::Locked)?;
        authenticate(&db.conn, username, &req.password)
    })();
    match result {
        Ok(user) => {
            rt.login_attempts.remove(&key);
            if was_locked {
                if let Some(db) = rt.db.as_ref() {
                    let origen = if transport == Transport::Local { "equipo anfitrión" } else { "red local" };
                    let _ = aulamx_core::db::audit(
                        &db.conn,
                        Some(user.id),
                        &user.username,
                        &user.rol,
                        "base_desbloqueada",
                        Some("seguridad"),
                        None,
                        &format!("Base desbloqueada por inicio de sesión desde {origen}"),
                    );
                }
            }
            let token = rt.create_session(user.id);
            let cookie = session_cookie(&token, transport);
            let res = json_response(StatusCode::OK, &json!({ "user": user }))?;
            Ok(with_cookie(res, &cookie))
        }
        Err(e) => {
            // Si la base estaba bloqueada y el intento falla por cualquier
            // motivo, nunca debe quedar desbloqueada.
            if was_locked {
                rt.db = None;
            }
            if matches!(e, AppError::Unauthorized | AppError::AccountDisabled) {
                if known {
                    login_record_failure(&mut rt, &key, now);
                } else if was_locked {
                    // Igualar el costo de Argon2id frente a un usuario existente.
                    verify_dummy_password(&req.password);
                }
            }
            Err(ApiError(e))
        }
    }
}

async fn me(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
) -> ApiResult<Json<SessionInfo>> {
    let mut rt = st.inner.runtime.lock();
    let (session_hash, user) = app_err(rt.auth_session(&headers))?;
    let info = app_err(session_info(&st, &rt, &session_hash, user, transport))?;
    Ok(Json(info))
}

async fn logout(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    if let Some(token) = cookie_value(&headers, SESSION_COOKIE) {
        let hash = token_hash(&token);
        rt.sessions.remove(&hash);
        // La concesión maestra y los retos están ligados a esta sesión.
        rt.master_grants.remove(&hash);
        rt.master_challenges.retain(|_, (session_hash, _, _)| session_hash != &hash);
    }
    let res = json_response(StatusCode::OK, &json!({ "ok": true }))?;
    Ok(with_cookie(res, &clear_session_cookie(transport)))
}

async fn lock_base_handler(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    app_err(require_local(transport, "El bloqueo de la base"))?;
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    if !matches!(user.rol.as_str(), ROL_DIRECTOR | ROL_DOCENTE | ROL_SUBDIRECTOR) {
        return Err(ApiError(AppError::Forbidden(
            "Solo un docente, subdirector(a) o el director pueden bloquear la base en el equipo anfitrión.".into(),
        )));
    }
    if let Some(db) = rt.db.as_ref() {
        let _ = audit(
            &db.conn,
            Some(user.id),
            &user.username,
            &user.rol,
            "base_bloqueada_manual",
            Some("seguridad"),
            None,
            "Bloqueo manual desde el equipo anfitrión",
        );
    }
    rt.lock_base();
    let res = json_response(
        StatusCode::OK,
        &json!({"ok": true, "mensaje": "Base bloqueada. Al iniciar sesión nuevamente como docente, subdirección o dirección se desbloqueará."}),
    )?;
    Ok(with_cookie(res, &clear_session_cookie(transport)))
}

async fn change_password_handler(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let (_, user) = app_err(rt.auth_session(&headers))?;
    if req.new_password != req.new_password.trim() {
        return Err(ApiError(AppError::BadRequest("La contraseña nueva no debe iniciar ni terminar con espacios.".into())));
    }
    let data_dir = st.data_dir().to_path_buf();
    let (updated_user, new_vault) = {
        let db = rt.db.as_ref().ok_or(ApiError(AppError::Locked))?;
        let updated = app_err(change_password(
            &db.conn,
            &data_dir,
            &user,
            &req.current_password,
            &req.new_password,
            &db.dek,
        ))?;
        let v = app_err(read_vault(&data_dir))?;
        (updated, v)
    };
    rt.invalidate_user_sessions(user.id);
    rt.vault = new_vault;
    let token = rt.create_session(updated_user.id);
    let new_hash = token_hash(&token);
    let info = app_err(session_info(&st, &rt, &new_hash, updated_user, transport))?;
    let cookie = session_cookie(&token, transport);
    let res = json_response(StatusCode::OK, &info)?;
    Ok(with_cookie(res, &cookie))
}

// ---------------------------------------------------------------------------
// Grupos, alumnos, asistencia y calificaciones
// ---------------------------------------------------------------------------

async fn list_classrooms_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Vec<Classroom>>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(list_classrooms(&db.conn, &user))?))
}

async fn create_classroom_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ClassroomInput>,
) -> ApiResult<Json<Classroom>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(create_classroom(&db.conn, &user, &req))?))
}

async fn get_classroom_handler(State(st): State<AppState>, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<Json<Classroom>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let c = app_err(get_classroom(&db.conn, id))?;
    app_err(require_view_classroom(&user, &c))?;
    Ok(Json(c))
}

async fn update_classroom_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<ClassroomInput>,
) -> ApiResult<Json<Classroom>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(update_classroom(&db.conn, &user, id, &req))?))
}

async fn list_coverages_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<CoverageRow>>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(list_classroom_coverages(&db.conn, &actor, id))?))
}

async fn create_coverage_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<CreateCoverageRequest>,
) -> ApiResult<Json<CoverageRow>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(create_coverage(&db.conn, &actor, id, &req))?))
}

async fn end_coverage_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<EndCoverageRequest>,
) -> ApiResult<Json<CoverageRow>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(end_coverage(&db.conn, &actor, id, &req))?))
}

async fn make_coverage_permanent_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    let (coverage, classroom) = {
        let db = rt.db_ref()?;
        let (cov, cls) = app_err(make_coverage_permanent(&db.conn, &actor, id))?;
        (cov, cls)
    };
    Ok(Json(json!({
        "ok": true,
        "coverage": coverage,
        "classroom": classroom,
        "mensaje": "La cobertura se convirtió en asignación permanente del grupo."
    })))
}

async fn classroom_items(State(st): State<AppState>, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<Json<Vec<Item>>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let c = app_err(get_classroom(&db.conn, id))?;
    app_err(require_view_classroom(&user, &c))?;
    Ok(Json(app_err(get_items(&db.conn, id))?))
}

#[derive(Deserialize, Default)]
struct IncludeInactiveQuery {
    #[serde(default)]
    include_inactive: Option<bool>,
}

async fn list_students_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<IncludeInactiveQuery>,
) -> ApiResult<Json<Vec<Student>>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(list_students(&db.conn, &user, id, q.include_inactive.unwrap_or(false)))?))
}

async fn create_student_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<StudentInput>,
) -> ApiResult<Json<Student>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(create_student(&db.conn, &user, id, &req))?))
}

async fn get_student_handler(State(st): State<AppState>, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<Json<Student>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(get_student(&db.conn, &user, id))?))
}

async fn update_student_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<StudentInput>,
) -> ApiResult<Json<Student>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(update_student(&db.conn, &user, id, &req))?))
}

async fn baja_student_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<BajaRequest>,
) -> ApiResult<Json<Student>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(baja_student(&db.conn, &user, id, &req.motivo))?))
}

async fn get_pca_handler(State(st): State<AppState>, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<Json<Pca>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(get_pca_for(&db.conn, &user, id))?))
}

async fn set_pca_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(mut req): Json<Pca>,
) -> ApiResult<Json<Pca>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    req.student_id = id;
    Ok(Json(app_err(set_pca(&db.conn, &user, id, req))?))
}

async fn student_card_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<aulamx_core::analytics::StudentCard>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(student_card(&db.conn, &user, id))?))
}

#[derive(Deserialize)]
struct FechaQuery {
    fecha: Option<String>,
}

async fn get_attendance_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<FechaQuery>,
) -> ApiResult<Json<AttendanceSession>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let fecha = q.fecha.unwrap_or_else(today_local);
    Ok(Json(app_err(get_attendance(&db.conn, &user, id, &fecha))?))
}

async fn save_attendance_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<AttendanceSaveRequest>,
) -> ApiResult<Json<AttendanceSession>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(save_attendance(&db.conn, &user, id, &req))?))
}

#[derive(Deserialize)]
struct RangoQuery {
    desde: Option<String>,
    hasta: Option<String>,
}

async fn attendance_history_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<RangoQuery>,
) -> ApiResult<Json<Vec<AttendanceHistoryRow>>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let hoy = chrono::Local::now().date_naive();
    let hasta = q.hasta.unwrap_or_else(|| hoy.format("%Y-%m-%d").to_string());
    let desde = q.desde.unwrap_or_else(|| (hoy - chrono::Duration::days(29)).format("%Y-%m-%d").to_string());
    Ok(Json(app_err(attendance_history(&db.conn, &user, id, &desde, &hasta))?))
}

#[derive(Deserialize)]
struct PeriodoQuery {
    periodo: Option<i64>,
}

async fn get_grades_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<PeriodoQuery>,
) -> ApiResult<Json<GradesResponse>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(get_grades(&db.conn, &user, id, q.periodo.unwrap_or(1)))?))
}

async fn save_grades_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<GradesSaveRequest>,
) -> ApiResult<Json<GradesResponse>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(save_grades(&db.conn, &user, id, &req))?))
}

async fn dashboard_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PeriodoQuery>,
) -> ApiResult<Json<DashboardData>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(dashboard(&db.conn, &user, q.periodo.unwrap_or(1)))?))
}

async fn classroom_analytics_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<PeriodoQuery>,
) -> ApiResult<Json<ClassroomAnalytics>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(classroom_analytics(&db.conn, &user, id, q.periodo.unwrap_or(1)))?))
}

// ---------------------------------------------------------------------------
// Reconocimiento facial
// ---------------------------------------------------------------------------

fn with_face_engine<T>(st: &AppState, f: impl FnOnce(&mut FaceEngine) -> AppResult<T>) -> AppResult<T> {
    let mut guard = st.inner.face.lock();
    if guard.is_none() {
        *guard = Some(FaceEngine::load()?);
    }
    let engine = guard.as_mut().ok_or_else(|| AppError::Internal("motor facial no disponible".into()))?;
    f(engine)
}

async fn face_status(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<FaceStatus>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    if !matches!(user.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        return Err(ApiError(AppError::Forbidden(
            "Este rol no tiene acceso al reconocimiento facial.".into(),
        )));
    }
    let db = rt.db_ref()?;
    let school = app_err(get_school(&db.conn))?;
    drop(rt);
    if !school.face_enabled {
        return Ok(Json(FaceStatus {
            disponible: false,
            mensaje: "El reconocimiento facial está desactivado en la configuración del plantel.".into(),
            modelos_dir: "embebidos".into(),
        }));
    }
    match with_face_engine(&st, |_| Ok(())) {
        Ok(()) => Ok(Json(FaceStatus {
            disponible: true,
            mensaje: "YuNet + SFace listos. Inferencia 100 % local; no se envían imágenes a internet.".into(),
            modelos_dir: "embebidos (YuNet 2026may + SFace 2021dec)".into(),
        })),
        Err(e) => Ok(Json(FaceStatus {
            disponible: false,
            mensaje: format!("No se pudo cargar el motor facial: {e}"),
            modelos_dir: "embebidos".into(),
        })),
    }
}

async fn enroll_face_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<FaceImageRequest>,
) -> ApiResult<Json<FaceEnrollResponse>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let resp = with_face_engine(&st, |engine| {
        let db = rt.db.as_ref().ok_or(AppError::Locked)?;
        enroll_face(&db.conn, &user, engine, id, &req)
    });
    Ok(Json(app_err(resp)?))
}

async fn delete_face_handler(State(st): State<AppState>, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    app_err(delete_face(&db.conn, &user, id))?;
    Ok(Json(json!({ "ok": true, "mensaje": "Plantillas faciales eliminadas." })))
}

async fn recognize_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<FaceImageRequest>,
) -> ApiResult<Json<FaceRecognizeResponse>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let resp = with_face_engine(&st, |engine| {
        let db = rt.db.as_ref().ok_or(AppError::Locked)?;
        recognize_classroom(&db.conn, &user, engine, id, &req)
    });
    Ok(Json(app_err(resp)?))
}

// ---------------------------------------------------------------------------
// Reportes
// ---------------------------------------------------------------------------

async fn reports_history_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Vec<ReportHistoryRow>>> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(report_history(&db.conn, &user))?))
}

async fn report_boletas(State(st): State<AppState>, headers: HeaderMap, Json(req): Json<ReportRequest>) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let rep = app_err(boletas_pdf(&db.conn, &user, &req))?;
    file_response(rep)
}

async fn report_grades_xlsx(State(st): State<AppState>, headers: HeaderMap, Json(req): Json<ReportRequest>) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let rep = app_err(grades_xlsx(&db.conn, &user, &req))?;
    file_response(rep)
}

async fn report_attendance_pdf(State(st): State<AppState>, headers: HeaderMap, Json(req): Json<ReportRequest>) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let rep = app_err(attendance_pdf(&db.conn, &user, &req))?;
    file_response(rep)
}

async fn report_attendance_xlsx(State(st): State<AppState>, headers: HeaderMap, Json(req): Json<ReportRequest>) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let rep = app_err(attendance_xlsx(&db.conn, &user, &req))?;
    file_response(rep)
}

async fn report_group_summary(State(st): State<AppState>, headers: HeaderMap, Json(req): Json<ReportRequest>) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let user = app_err(rt.require_user(&headers))?;
    let db = rt.db_ref()?;
    let rep = app_err(group_summary_pdf(&db.conn, &user, &req))?;
    file_response(rep)
}

// ---------------------------------------------------------------------------
// Usuarios y auditoría
// ---------------------------------------------------------------------------

async fn list_teachers_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Vec<UserInfo>>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.auth_session(&headers))?;
    if actor.must_change_password {
        return Err(ApiError(AppError::PasswordChangeRequired));
    }
    if !matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR) {
        return Err(ApiError(AppError::Forbidden(
            "Solo la dirección o subdirección pueden consultar la lista de docentes para asignar grupos.".into(),
        )));
    }
    let db = rt.db_ref()?;
    let teachers: Vec<UserInfo> = app_err(list_users(&db.conn))?
        .into_iter()
        .filter(|u| matches!(u.rol.as_str(), ROL_DOCENTE | ROL_DIRECTOR | ROL_SUBDIRECTOR))
        .collect();
    Ok(Json(teachers))
}

async fn list_users_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Vec<UserInfo>>> {
    let mut rt = st.inner.runtime.lock();
    app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    // Las cuentas de autoridad se gestionan exclusivamente en su consola aislada.
    let users: Vec<UserInfo> = app_err(list_users(&db.conn))?
        .into_iter()
        .filter(|u| u.rol != ROL_AUTORIDAD)
        .collect();
    Ok(Json(users))
}

async fn create_user_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateUserRequest>,
) -> ApiResult<Json<UserCreatedResponse>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let data_dir = st.data_dir().to_path_buf();
    let (resp, vault) = {
        let db = rt.db_ref()?;
        let resp = app_err(create_user(&db.conn, &data_dir, &actor, &req, &db.dek))?;
        (resp, app_err(read_vault(&data_dir))?)
    };
    rt.vault = vault;
    Ok(Json(resp))
}

async fn update_user_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<UpdateUserRequest>,
) -> ApiResult<Json<UserInfo>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let (before, updated) = {
        let db = rt.db_ref()?;
        let before = app_err(aulamx_core::users::get_user(&db.conn, id))?;
        let updated = app_err(update_user(&db.conn, &actor, id, &req))?;
        (before, updated)
    };
    if id != actor.id {
        // Se invalidan las sesiones antes de cualquier operación posterior para
        // que un cambio de rol o desactivación surta efecto de inmediato.
        rt.invalidate_user_sessions(id);
    }
    // Si deja de ser docente/director activo, sus grupos quedan sin responsable.
    let era_docente = matches!(before.rol.as_str(), aulamx_core::db::ROL_DOCENTE | aulamx_core::db::ROL_DIRECTOR);
    let sigue_docente = updated.activo
        && matches!(updated.rol.as_str(), aulamx_core::db::ROL_DOCENTE | aulamx_core::db::ROL_DIRECTOR);
    if era_docente && !sigue_docente {
        let db = rt.db_ref()?;
        app_err(unassign_teacher_classrooms(&db.conn, id, &actor))?;
    }
    Ok(Json(updated))
}

async fn reset_password_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let data_dir = st.data_dir().to_path_buf();
    let (temp, vault) = {
        let db = rt.db_ref()?;
        let temp = app_err(reset_password(&db.conn, &data_dir, &actor, id, &db.dek))?;
        (temp, app_err(read_vault(&data_dir))?)
    };
    rt.invalidate_user_sessions(id);
    rt.vault = vault;
    Ok(Json(json!({ "temporary_password": temp, "mensaje": "Contraseña temporal generada. Se mostrará una sola vez." })))
}


// ---------------------------------------------------------------------------
// Consola de autoridad escolar y dirección única
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct AuthorityActivateBody {
    username: String,
    code: String,
    new_password: String,
}

#[derive(Deserialize)]
struct AuthorityRecoverBody {
    username: String,
    recovery_code: String,
    new_password: String,
}

#[derive(Deserialize)]
struct RecoveryCodesBody {
    password: String,
}

#[derive(Deserialize)]
struct SignRequestSignBody {
    password: String,
    approve: bool,
    #[serde(default)]
    reason: Option<String>,
}

async fn authority_activate_handler(
    State(st): State<AppState>,
    Json(req): Json<AuthorityActivateBody>,
) -> ApiResult<Json<serde_json::Value>> {
    if req.username.len() > 64 || req.code.len() > 160 || req.new_password.len() > 256 {
        return Err(ApiError(AppError::BadRequest("Datos de activación inválidos o demasiado largos.".into())));
    }
    let rt = st.inner.runtime.lock();
    let db = rt.db_ref()?;
    let (user, recovery_codes) =
        app_err(activate_authority_with_recovery(&db.conn, &req.username, &req.code, &req.new_password))?;
    Ok(Json(json!({
        "ok": true,
        "user": user,
        "recovery_codes": recovery_codes,
        "mensaje": "Cuenta de autoridad activada. Guarda tus códigos de recuperación: se muestran una sola vez."
    })))
}

async fn authority_recover_handler(
    State(st): State<AppState>,
    Json(req): Json<AuthorityRecoverBody>,
) -> ApiResult<Json<serde_json::Value>> {
    if req.username.len() > 64 || req.recovery_code.len() > 200 || req.new_password.len() > 256 {
        return Err(ApiError(AppError::BadRequest("Datos de recuperación inválidos o demasiado largos.".into())));
    }
    let mut rt = st.inner.runtime.lock();
    let (user, recovery_codes) = {
        let db = rt.db_ref()?;
        app_err(recover_authority_with_code(&db.conn, &req.username, &req.recovery_code, &req.new_password))?
    };
    rt.invalidate_user_sessions(user.id);
    Ok(Json(json!({
        "ok": true,
        "user": user,
        "recovery_codes": recovery_codes,
        "mensaje": "Contraseña de autoridad restablecida. Los códigos de recuperación anteriores quedaron invalidados; guarda los nuevos."
    })))
}

async fn authority_regenerate_recovery_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RecoveryCodesBody>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.require_authority_session(&headers))?;
    let db = rt.db_ref()?;
    let recovery_codes = app_err(regenerate_recovery_codes(&db.conn, &actor, &req.password))?;
    Ok(Json(json!({
        "ok": true,
        "recovery_codes": recovery_codes,
        "mensaje": "Se generaron nuevos códigos de recuperación; los anteriores quedaron invalidados."
    })))
}

async fn authority_status_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.require_authority_or_director(&headers))?;
    let db = rt.db_ref()?;
    let total = app_err(count_all_authorities(&db.conn))?;
    let activas = app_err(count_active_authorities(&db.conn))?;
    let activadas = app_err(count_activated_authorities(&db.conn))?;
    let pendientes = app_err(count_pending_authorities(&db.conn))?;
    let testigos = app_err(count_eligible_witnesses(&db.conn))?;
    Ok(Json(json!({
        "hay_autoridades": total > 0,
        "total": total,
        "activas": activas,
        "activadas": activadas,
        "pendientes_activacion": pendientes,
        "testigos_activos": testigos,
        "testigos_recomendados": 3,
        "puede_bootstrap": actor.rol == ROL_DIRECTOR && total == 0,
        "puede_rescatar": actor.rol == ROL_DIRECTOR && activadas <= 1,
    })))
}

async fn authority_staff_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<Vec<aulamx_core::authority::AuthorityStaffItem>>> {
    let mut rt = st.inner.runtime.lock();
    app_err(rt.require_authority_session(&headers))?;
    let db = rt.db_ref()?;
    let mut staff = app_err(list_authority_staff(&db.conn))?;
    // Se devuelve el directorio mínimo; el indicador de testificación ya viene calculado.
    staff.sort_by(|a, b| a.rol.cmp(&b.rol).then_with(|| a.nombre.cmp(&b.nombre)));
    Ok(Json(staff))
}

async fn authority_rescue_candidates_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let _ = app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    let activated = app_err(count_activated_authorities(&db.conn))?;
    if activated > 1 {
        return Err(ApiError(AppError::Forbidden(
            "El rescate local solo está disponible cuando hay cero o una autoridad activada.".into(),
        )));
    }
    let staff = app_err(list_authority_staff(&db.conn))?;
    let mut autoridades: Vec<_> = staff
        .into_iter()
        .filter(|s| s.rol == ROL_AUTORIDAD && s.activo)
        .filter(|s| activated == 0 || !s.pendiente_activacion)
        .collect();
    autoridades.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    let activas = app_err(count_active_authorities(&db.conn))?;
    let puede_crear = activated == 0 && activas < MAX_AUTORIDADES_ACTIVAS;
    Ok(Json(json!({
        "autoridades_activadas": activated,
        "puede_crear": puede_crear,
        "autoridades": autoridades,
    })))
}

async fn authority_create_director_request_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AssignDirectorRequest>,
) -> ApiResult<Json<aulamx_core::authority_requests::SignRequestSummary>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.require_authority_or_director(&headers))?;
    let db = rt.db_ref()?;
    let summary = app_err(create_director_request(&db.conn, &actor, &req))?;
    Ok(Json(summary))
}

async fn authority_create_authority_request_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ManageAuthorityRequest>,
) -> ApiResult<Json<aulamx_core::authority_requests::SignRequestSummary>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.require_authority_session(&headers))?;
    let db = rt.db_ref()?;
    let summary = app_err(create_authority_request(&db.conn, &actor, &req))?;
    Ok(Json(summary))
}

async fn authority_create_rescue_request_handler(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<ManageAuthorityRequest>,
) -> ApiResult<Json<aulamx_core::authority_requests::SignRequestSummary>> {
    let mut rt = st.inner.runtime.lock();
    let _ = app_err(rt.require_director(&headers))?;
    if transport != Transport::Local {
        return Err(ApiError(AppError::Forbidden(
            "El rescate de autoridades solo puede solicitarse en el equipo anfitrión.".into(),
        )));
    }
    let (_, actor) = app_err(rt.require_director_session(&headers))?;
    let db = rt.db_ref()?;
    let summary = app_err(create_rescue_request(&db.conn, &actor, true, &req))?;
    Ok(Json(summary))
}

async fn authority_sign_requests_mine_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<aulamx_core::authority_requests::SignRequestSummary>>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.require_authority_or_director(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(list_my_requests(&db.conn, &actor))?))
}

async fn authority_sign_requests_pending_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<aulamx_core::authority_requests::SignRequestSummary>>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.auth_session(&headers))?;
    if actor.must_change_password {
        return Err(ApiError(AppError::PasswordChangeRequired));
    }
    let db = rt.db_ref()?;
    Ok(Json(app_err(list_pending_for_witness(&db.conn, &actor))?))
}

async fn authority_sign_request_sign_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<SignRequestSignBody>,
) -> ApiResult<Json<aulamx_core::authority_requests::SignRequestSignOutcome>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.auth_session(&headers))?;
    if actor.must_change_password {
        return Err(ApiError(AppError::PasswordChangeRequired));
    }
    let db = rt.db_ref()?;
    let outcome = app_err(sign_request(
        &db.conn,
        &actor,
        id,
        &req.password,
        req.approve,
        req.reason.as_deref().unwrap_or(""),
    ))?;
    Ok(Json(outcome))
}

async fn authority_sign_request_execute_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<SignRequestExecution>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.auth_session(&headers))?;
    if actor.must_change_password {
        return Err(ApiError(AppError::PasswordChangeRequired));
    }
    let data_dir = st.data_dir().to_path_buf();
    let execution = {
        let db = rt.db_ref()?;
        app_err(execute_request(&db.conn, &data_dir, &actor, id, &db.dek))?
    };
    match &execution {
        SignRequestExecution::Director(result) => {
            let new_vault = app_err(read_vault(&data_dir))?
                .ok_or(ApiError(AppError::Internal("No existe vault.json tras el acto de dirección.".into())))?;
            rt.vault = Some(new_vault);
            for d in &result.inhabilitados {
                rt.invalidate_user_sessions(d.id);
            }
            rt.invalidate_user_sessions(result.director_user_id);
        }
        SignRequestExecution::Authority(result) => {
            if result.user_id != actor.id {
                rt.invalidate_user_sessions(result.user_id);
            }
        }
    }
    Ok(Json(execution))
}

async fn authority_sign_request_cancel_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.auth_session(&headers))?;
    if actor.must_change_password {
        return Err(ApiError(AppError::PasswordChangeRequired));
    }
    let db = rt.db_ref()?;
    app_err(cancel_request(&db.conn, &actor, id))?;
    Ok(Json(json!({ "ok": true, "mensaje": "Solicitud cancelada." })))
}

async fn authority_sign_request_evidence_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<aulamx_core::authority::AuthorityEvidence>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.auth_session(&headers))?;
    if actor.must_change_password {
        return Err(ApiError(AppError::PasswordChangeRequired));
    }
    let db = rt.db_ref()?;
    let ev = app_err(get_request_evidence(&db.conn, &actor, id))?;
    let _ = audit(
        &db.conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "solicitud_evidencia_consultada",
        Some("solicitud_acto"),
        Some(&id.to_string()),
        &format!("sha256={}", ev.sha256),
    );
    Ok(Json(ev))
}

async fn authority_acts_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<aulamx_core::authority::AuthorityActRow>>> {
    let mut rt = st.inner.runtime.lock();
    app_err(rt.require_authority_session(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(list_authority_acts(&db.conn))?))
}

async fn authority_evidence_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> ApiResult<Json<aulamx_core::authority::AuthorityEvidence>> {
    let mut rt = st.inner.runtime.lock();
    let (_, actor) = app_err(rt.require_authority_session(&headers))?;
    let db = rt.db_ref()?;
    let ev = app_err(get_authority_act_evidence(&db.conn, id))?;
    let _ = audit(
        &db.conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "evidencia_acto_consultada",
        Some("acto_autoridad"),
        Some(&id.to_string()),
        &format!("sha256={}", ev.sha256),
    );
    Ok(Json(ev))
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<i64>,
}

async fn audit_handler(State(st): State<AppState>, headers: HeaderMap, Query(q): Query<LimitQuery>) -> ApiResult<Json<Vec<AuditRow>>> {
    let mut rt = st.inner.runtime.lock();
    app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    let limit = q.limit.unwrap_or(150).clamp(1, 1000);
    let mut stmt = db
        .conn
        .prepare("SELECT id, ts, username, rol, accion, entidad, entidad_id, detalle FROM audit_log ORDER BY id DESC LIMIT ?1")
        .map_err(|e| ApiError(AppError::from(e)))?;
    let rows = stmt
        .query_map([limit], |r| {
            Ok(AuditRow {
                id: r.get(0)?,
                ts: r.get(1)?,
                username: r.get(2)?,
                rol: r.get(3)?,
                accion: r.get(4)?,
                entidad: r.get(5)?,
                entidad_id: r.get(6)?,
                detalle: r.get(7)?,
            })
        })
        .map_err(|e| ApiError(AppError::from(e)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| ApiError(AppError::from(e)))?);
    }
    Ok(Json(out))
}

// ---------------------------------------------------------------------------
// Cierre de ciclo y archivo escolar
// ---------------------------------------------------------------------------

fn require_archive_viewer(actor: &UserInfo) -> AppResult<()> {
    if matches!(actor.rol.as_str(), ROL_DIRECTOR | ROL_SUBDIRECTOR | ROL_DOCENTE) {
        Ok(())
    } else {
        Err(AppError::Forbidden("El archivo escolar solo está disponible para docentes, subdirección y dirección.".into()))
    }
}

async fn cycle_close_preview_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<aulamx_core::cycle::ClosePreview>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    Ok(Json(app_err(close_preview(&db.conn, &actor))?))
}

async fn cycle_close_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CloseCycleRequest>,
) -> ApiResult<Json<aulamx_core::cycle::CloseCycleResponse>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let data_dir = st.data_dir().to_path_buf();
    let resp = {
        let db = rt.db_ref()?;
        app_err(close_cycle(&db.conn, &actor, &data_dir, &db.dek, &req))?
    };
    Ok(Json(resp))
}

async fn list_archives_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<aulamx_core::archive::ArchiveInfo>>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    app_err(require_archive_viewer(&actor))?;
    let db = rt.db_ref()?;
    let school = app_err(aulamx_core::db::get_school(&db.conn))?;
    Ok(Json(app_err(list_archives(&db.conn, st.data_dir(), &school))?))
}

#[derive(Deserialize, Default)]
struct ArchiveSearchQuery {
    q: Option<String>,
}

async fn archive_students_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<ArchiveSearchQuery>,
) -> ApiResult<Json<Vec<aulamx_core::archive::ArchiveStudentSummary>>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    app_err(require_archive_viewer(&actor))?;
    let db = rt.db_ref()?;
    let school = app_err(aulamx_core::db::get_school(&db.conn))?;
    Ok(Json(app_err(archive_students(
        &db.conn,
        st.data_dir(),
        &school,
        &db.dek,
        id,
        q.q.as_deref().unwrap_or(""),
    ))?))
}

async fn archive_student_detail_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Path((id, student_id)): Path<(i64, i64)>,
) -> ApiResult<Json<aulamx_core::archive::ArchiveStudentDetail>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_user(&headers))?;
    app_err(require_archive_viewer(&actor))?;
    let db = rt.db_ref()?;
    let school = app_err(aulamx_core::db::get_school(&db.conn))?;
    Ok(Json(app_err(archive_student_detail(
        &db.conn,
        st.data_dir(),
        &school,
        &db.dek,
        id,
        student_id,
    ))?))
}

// ---------------------------------------------------------------------------
// Configuración, custodia y respaldos
// ---------------------------------------------------------------------------

async fn get_config_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    let school = app_err(get_school(&db.conn))?;
    let periods = app_err(get_periods(&db.conn))?;
    let vault = rt.vault.as_ref().ok_or(ApiError(AppError::Locked))?;
    let bdir = resolve_backup_dir(st.data_dir(), school.backup_dir.as_deref());
    Ok(Json(json!({
        "school": school,
        "periods": periods,
        "custodia": custody_status_of(vault),
        "respaldo_dir": bdir.to_string_lossy(),
        "respaldo_dir_por_defecto": st.data_dir().join("backups").to_string_lossy(),
    })))
}

#[derive(Deserialize)]
struct ConfigUpdate {
    school: SchoolConfig,
    periods: Vec<Period>,
}

async fn update_config_handler(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<ConfigUpdate>,
) -> ApiResult<Response> {
    let mut rt = st.inner.runtime.lock();
    let (session_hash, actor) = app_err(rt.require_director_session(&headers))?;
    let db = rt.db_ref()?;
    let old = app_err(get_school(&db.conn))?;
    if req.school.tipo_plantel != old.tipo_plantel || req.school.cam_tipo != old.cam_tipo {
        return Err(ApiError(AppError::BadRequest(
            "El tipo de plantel y el tipo de CAM no pueden cambiarse después de la configuración inicial.".into(),
        )));
    }
    if req.school.ciclo_escolar != old.ciclo_escolar {
        return Err(ApiError(AppError::BadRequest(
            "El ciclo escolar no puede cambiarse desde aquí; los grupos y alumnos existentes pertenecen al ciclo actual.".into(),
        )));
    }
    app_err(validate_school(&req.school))?;
    app_err(validate_periods(&req.periods, &req.school.fecha_inicio, &req.school.fecha_fin))?;
    let backup_dir_changed = req.school.backup_dir.as_deref().map(str::trim).filter(|s| !s.is_empty())
        != old.backup_dir.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if backup_dir_changed {
        if transport != Transport::Local {
            return Err(ApiError(AppError::Forbidden(
                "El directorio de respaldos solo puede cambiarse desde el equipo anfitrión.".into(),
            )));
        }
        if let Some(dir) = req.school.backup_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            fs::create_dir_all(dir).map_err(|e| ApiError(AppError::BadRequest(format!("No se pudo crear el directorio de respaldos: {e}"))))?;
            let probe = PathBuf::from(dir).join(format!(".aulamx-probe-{}", aulamx_core::crypto::random_hex(3)));
            let _ = fs::remove_file(&probe);
            write_private_new(&probe, b"ok").map_err(|e| ApiError(AppError::BadRequest(format!("El directorio de respaldos no es escribible: {e}"))))?;
            let _ = fs::remove_file(&probe);
        }
    }
    app_err((|| -> AppResult<()> {
        let tx = db.conn.unchecked_transaction()?;
        set_school(&tx, &req.school)?;
        set_periods(&tx, &req.periods)?;
        tx.commit()?;
        Ok(())
    })())?;
    let _ = audit(
        &db.conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "configuracion_actualizada",
        Some("plantel"),
        Some("1"),
        &format!("nombre={}; alerta_asistencia={}; face_threshold={}; backup_auto={}", req.school.nombre, req.school.alerta_asistencia, req.school.face_threshold, req.school.backup_auto),
    );
    let fresh = {
        let db = rt.db_ref()?;
        app_err(aulamx_core::users::get_user(&db.conn, actor.id))?
    };
    // Devolver la sesión actualizada con los datos del plantel y del usuario.
    let info = app_err(session_info(&st, &rt, &session_hash, fresh, transport))?;
    json_response(StatusCode::OK, &info)
}

async fn custody_status_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<CustodyStatus>> {
    let mut rt = st.inner.runtime.lock();
    let _ = app_err(rt.require_director(&headers))?;
    let vault = rt.vault.as_ref().ok_or(ApiError(AppError::Locked))?;
    Ok(Json(custody_status_of(vault)))
}

async fn enroll_custody_handler(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<EnrollCustodyRequest>,
) -> ApiResult<Json<EnrollCustodyResponse>> {
    if transport != Transport::Local {
        return Err(ApiError(AppError::Forbidden("La custodia solo puede inscribirse desde el equipo anfitrión.".into())));
    }
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let data_dir = st.data_dir().to_path_buf();
    let (resp, new_vault) = {
        let db = rt.db_ref()?;
        let mut vault = rt.vault.clone().ok_or(ApiError(AppError::Locked))?;
        if vault.custodian.is_some() {
            return Err(ApiError(AppError::Conflict("La custodia ya está configurada. Para reemplazarla se requiere un procedimiento de rotación.".into())));
        }
        let enr = app_err(parse_enrollment_code(&req.enrollment_code))?;
        let binding = app_err(bind_custodian(&enr, &vault.vault_id, &db.dek))?;
        let code = app_err(build_import_code(&vault.vault_id, "", &binding))?;
        // Etiqueta legible del plantel en el código de importación.
        let school = app_err(get_school(&db.conn))?;
        let code = if school.nombre.trim().is_empty() { code } else {
            app_err(build_import_code(&vault.vault_id, &school.nombre, &binding))?
        };
        vault.custodian = Some(binding);
        app_err(write_vault(&data_dir, &vault))?;
        let _ = audit(
            &db.conn,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            "custodia_inscrita",
            Some("custodia"),
            Some(&enr.key_id),
            "Se inscribió la clave pública de la app custodia",
        );
        (EnrollCustodyResponse { import_code: code, instructions: aulamx_core::db::custody_import_instructions() }, vault)
    };
    rt.vault = Some(new_vault);
    Ok(Json(resp))
}

async fn list_backups_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let _ = app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    let school = app_err(get_school(&db.conn))?;
    let vault = rt.vault.as_ref().ok_or(ApiError(AppError::Locked))?;
    let dir = resolve_backup_dir(st.data_dir(), school.backup_dir.as_deref());
    let backups = list_backups(&dir);
    Ok(Json(json!({
        "directorio": dir.to_string_lossy(),
        "directorio_por_defecto": st.data_dir().join("backups").to_string_lossy(),
        "auto": school.backup_auto,
        "retencion": school.backup_keep,
        "custodia": custody_status_of(vault),
        "respaldos": backups,
        "lan_url": st.inner.lan_url,
        "tls_fingerprint": st.inner.tls_fingerprint
    })))
}

async fn create_backup_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<BackupCreateResponse>> {
    let mut rt = st.inner.runtime.lock();
    let actor = app_err(rt.require_director(&headers))?;
    let db = rt.db_ref()?;
    let vault = rt.vault.clone().ok_or(ApiError(AppError::Locked))?;
    let school = app_err(get_school(&db.conn))?;
    let dir = resolve_backup_dir(st.data_dir(), school.backup_dir.as_deref());
    let info = app_err(create_backup(st.data_dir(), &dir, &db.conn, &db.dek, &vault, "manual"))?;
    let _ = audit(
        &db.conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "respaldo_manual",
        Some("respaldo"),
        Some(&info.filename),
        &format!("archivo={}; bytes={}", info.filename, info.size_bytes),
    );
    Ok(Json(BackupCreateResponse {
        mensaje: "Respaldo cifrado creado. Para restaurarlo o extraer la base se pedirá la llave maestra.".into(),
        backup: info,
    }))
}

#[derive(Deserialize)]
struct MasterVerifyRequest {
    pending_id: String,
    response_code: String,
}

async fn master_status_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<serde_json::Value>> {
    let mut rt = st.inner.runtime.lock();
    let (session_hash, actor) = app_err(rt.require_director_session(&headers))?;
    let grant = rt.master_grant_active(&session_hash, actor.id);
    Ok(Json(json!({
        "active": grant.is_some(),
        "expires_at": grant.as_ref().map(|g| utc_rfc3339(g.expires_at)),
        "bucket_date": grant.as_ref().map(|g| now_date_utc_from_bucket(g.bucket)),
    })))
}

async fn master_challenge_handler(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Json<MasterChallengeResponse>> {
    let mut rt = st.inner.runtime.lock();
    let (session_hash, actor) = app_err(rt.require_director_session(&headers))?;
    let vault = rt.vault.clone().ok_or(ApiError(AppError::Locked))?;
    let binding = vault.custodian.as_ref().ok_or_else(|| {
        ApiError(AppError::BadRequest("La custodia no está configurada. Inscríbela en Configuración → Custodia.".into()))
    })?;
    let pub_bytes = app_err(b64d(&binding.public_key_b64))?;
    let pub_key: [u8; 32] = pub_bytes.try_into().map_err(|_| ApiError(AppError::Internal("clave de custodia inválida".into())))?;
    let now = now_epoch();
    let (challenge, code) = {
        let db = rt.db.as_ref().ok_or(ApiError(AppError::Locked))?;
        let auth_key = Zeroizing::new(challenge_auth_key_from_dek(&db.dek, &vault.vault_id));
        create_master_challenge(&vault.vault_id, &pub_key, now, ChallengeMode::Dek, &auth_key)
    };
    let expires_at = challenge.expires_at;
    let pending_id = aulamx_core::crypto::random_hex(8);
    // Un solo reto vigente por director.
    rt.master_challenges.retain(|_, (_, uid, _)| *uid != actor.id);
    rt.master_challenges.insert(pending_id.clone(), (session_hash, actor.id, challenge));
    Ok(Json(MasterChallengeResponse {
        pending_id,
        challenge_code: code,
        expires_at: utc_rfc3339(expires_at),
        instructions: "Abre la app custodia en el otro dispositivo, elige «Responder reto» y pega el código de reto (AMXQ2). Pega aquí la respuesta obtenida.".into(),
        custodian_key_id: binding.key_id.clone(),
    }))
}

async fn master_respond_handler(
    State(st): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MasterVerifyRequest>,
) -> ApiResult<Json<MasterGrantResponse>> {
    let mut rt = st.inner.runtime.lock();
    let (session_hash, actor) = app_err(rt.require_director_session(&headers))?;
    if req.pending_id.is_empty() || req.pending_id.len() > 64 || req.response_code.len() > 1024 {
        return Err(ApiError(AppError::MasterInvalid));
    }
    let (owner_session, owner_user, challenge) = rt
        .master_challenges
        .remove(&req.pending_id)
        .ok_or_else(|| ApiError(AppError::MasterInvalid))?;
    if owner_user != actor.id || owner_session != session_hash {
        return Err(ApiError(AppError::MasterInvalid));
    }
    let now = now_epoch();
    let (dek, info) = match verify_master_response(&challenge, &req.response_code, now) {
        Ok(v) => v,
        Err(e) => return Err(ApiError(e)),
    };
    // La DEK recuperada debe ser la de esta instalación; si no, la respuesta no corresponde.
    let matches = rt.db.as_ref().map(|db| db.dek.as_bytes() == dek.as_bytes()).unwrap_or(false);
    if !matches {
        return Err(ApiError(AppError::MasterInvalid));
    }
    rt.master_grants.insert(
        session_hash.clone(),
        MasterGrant {
            user_id: actor.id,
            session_hash,
            bucket: info.bucket,
            expires_at: info.expires_at,
            verified_at: now,
        },
    );
    if let Some(db) = rt.db.as_ref() {
        let _ = audit(
            &db.conn,
            Some(actor.id),
            &actor.username,
            &actor.rol,
            "llave_maestra_validada",
            Some("custodia"),
            Some(&req.pending_id),
            &format!("vigente_hasta={}; dia_utc={}", utc_rfc3339(info.expires_at), now_date_utc_from_bucket(info.bucket)),
        );
    }
    Ok(Json(MasterGrantResponse {
        ok: true,
        expires_at: utc_rfc3339(info.expires_at),
        bucket_date: now_date_utc_from_bucket(info.bucket),
        mensaje: "Llave maestra validada. La autorización vence en 24 horas y quedó ligada a tu sesión de director.".into(),
    }))
}

async fn export_database_handler(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    if transport != Transport::Local {
        return Err(ApiError(AppError::Forbidden("La exportación abierta de la base solo se permite en el equipo anfitrión.".into())));
    }
    let mut rt = st.inner.runtime.lock();
    let (session_hash, actor) = app_err(rt.require_director_session(&headers))?;
    if rt.master_grant_active(&session_hash, actor.id).is_none() {
        return Err(ApiError(AppError::MasterRequired));
    }
    let db = rt.db_ref()?;
    let bytes = app_err(export_decrypted(&db.conn, st.data_dir()))?;
    let _ = audit(
        &db.conn,
        Some(actor.id),
        &actor.username,
        &actor.rol,
        "exportacion_base_abierta",
        Some("base"),
        None,
        "Copia SQLite en texto claro exportada con llave maestra vigente; sin plantillas biométricas, evidencia de actos ni códigos de activación",
    );
    let filename = format!("aulamx-base-abierta-{}.sqlite", chrono::Local::now().format("%Y%m%d-%H%M"));
    let cd = format!("attachment; filename=\"{filename}\"");
    let mut res = Response::new(Body::from(bytes));
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/vnd.sqlite3"));
    res.headers_mut().insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&cd).unwrap_or(HeaderValue::from_static("attachment")));
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

// ---------------------------------------------------------------------------
// Recuperación y restauración de respaldos
// ---------------------------------------------------------------------------

/// Decodifica un nombre de archivo percent-encoded (UTF-8) recibido en un encabezado.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn backup_db_slice(bytes: &[u8]) -> AppResult<&[u8]> {
    if bytes.len() < 14 || &bytes[..10] != b"AULAMXBAK1" {
        return Err(AppError::BadRequest("Archivo de respaldo inválido.".into()));
    }
    let hlen = u32::from_le_bytes(bytes[10..14].try_into().expect("4 bytes")) as usize;
    if hlen == 0 || bytes.len() < 14 + hlen {
        return Err(AppError::BadRequest("Encabezado de respaldo corrupto.".into()));
    }
    Ok(&bytes[14 + hlen..])
}

fn require_local(transport: Transport, what: &str) -> AppResult<()> {
    if transport == Transport::Local {
        Ok(())
    } else {
        Err(AppError::Forbidden(format!("{what} solo puede realizarse en el equipo anfitrión.")))
    }
}

fn discard_pending(p: &PendingRestore) {
    let _ = fs::remove_file(&p.upload_path);
    if let Some(prep) = &p.prepared_path {
        let _ = fs::remove_file(prep);
    }
}

fn pending_cleanup(rt: &mut Runtime, keep_id: Option<&str>) {
    let now = now_epoch();
    let expired: Vec<String> = rt
        .pending_restores
        .iter()
        .filter(|(id, p)| keep_id.map(|k| k != id.as_str()).unwrap_or(false) || now - p.created_at > 7200)
        .map(|(id, _)| id.clone())
        .collect();
    for id in expired {
        if let Some(p) = rt.pending_restores.remove(&id) {
            discard_pending(&p);
        }
    }
}

const MAX_PENDING_RESTORES: usize = 3;

fn evict_old_pending(rt: &mut Runtime) {
    while rt.pending_restores.len() >= MAX_PENDING_RESTORES {
        let Some(oldest) = rt
            .pending_restores
            .iter()
            .min_by_key(|(_, p)| p.created_at)
            .map(|(id, _)| id.clone())
        else {
            break;
        };
        if let Some(p) = rt.pending_restores.remove(&oldest) {
            discard_pending(&p);
        }
    }
}

async fn recovery_upload(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Json<RestoreInspectResponse>> {
    app_err(require_local(transport, "La restauración de respaldos"))?;
    if body.is_empty() {
        return Err(ApiError(AppError::BadRequest("No se recibió ningún archivo de respaldo.".into())));
    }
    let mut rt = st.inner.runtime.lock();
    let was_unlocked = rt.db.is_some();
    if rt.needs_setup() {
        return Err(ApiError(AppError::BadRequest("Primero completa la configuración inicial del equipo antes de restaurar un respaldo.".into())));
    }
    if was_unlocked {
        app_err(rt.require_director(&headers))?;
    }
    let mut info = app_err(inspect_backup(&body))?;
    let header = app_err(parse_header_from_upload(&body))?;
    let same_vault = rt.vault.as_ref().map(|v| v.vault_id == header.vault.vault_id).unwrap_or(false);
    let has_custodian = header.vault.custodian.is_some();
    let can_restore_same_vault = same_vault && (was_unlocked || has_custodian);
    pending_cleanup(&mut rt, None);
    evict_old_pending(&mut rt);
    let tmp_dir = st.data_dir().join("tmp");
    app_err(ensure_private_dir(&tmp_dir))?;
    let pending_id = aulamx_core::crypto::random_hex(8);
    let upload_path = tmp_dir.join(format!("restore-upload-{pending_id}.aulamx"));
    app_err(write_private_new(&upload_path, &body))?;
    if let Some(raw_name) = headers.get("x-filename").and_then(|v| v.to_str().ok()) {
        // El navegador envía el nombre percent-encoded para que el encabezado sea ASCII.
        let decoded = percent_decode(raw_name);
        let clean: String = decoded.chars().filter(|c| !c.is_control() && *c != '"' && *c != '/' && *c != '\\').take(120).collect();
        if !clean.trim().is_empty() {
            info.filename = clean;
        }
    }
    let mensaje = if same_vault && was_unlocked {
        if has_custodian {
            "Respaldo de esta instalación. Para restaurarlo se pedirá la llave maestra de 24 h (o la sesión actual si no hay custodia).".into()
        } else {
            "Respaldo de esta instalación sin custodia. Puedes restaurarlo con la sesión actual del director; se recomienda configurar la custodia.".into()
        }
    } else if has_custodian {
        "Respaldo cifrado con custodia. Genera un reto y respóndelo con la app custodia para obtener la llave maestra.".into()
    } else {
        "Este respaldo no tiene bloque de custodia y pertenece a otra instalación; no puede recuperarse sin la llave original.".into()
    };
    rt.pending_restores.insert(
        pending_id.clone(),
        PendingRestore {
            header,
            upload_path,
            created_at: now_epoch(),
            was_unlocked,
            challenge: None,
            challenge_id: None,
            source_dek: None,
            backup_key: None,
            prepared_path: None,
            verified_at: None,
            local_only: true,
        },
    );
    Ok(Json(RestoreInspectResponse {
        pending_id,
        backup: info,
        has_custodian_recovery: has_custodian,
        same_vault,
        can_restore_same_vault,
        mensaje,
    }))
}

#[derive(Deserialize)]
struct PendingIdRequest {
    pending_id: String,
}

#[derive(Deserialize)]
struct RecoveryChallengeRequest {
    pending_id: String,
    #[serde(default)]
    recovery_pin: Option<String>,
}

async fn recovery_challenge(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<RecoveryChallengeRequest>,
) -> ApiResult<Json<MasterChallengeResponse>> {
    app_err(require_local(transport, "La restauración de respaldos"))?;
    let mut rt = st.inner.runtime.lock();
    if rt.db.is_some() {
        app_err(rt.require_director(&headers))?;
    }
    if req.pending_id.is_empty() || req.pending_id.len() > 64 {
        return Err(ApiError(AppError::NotFound("La restauración pendiente no existe o expiró.".into())));
    }
    pending_cleanup(&mut rt, Some(&req.pending_id));
    let now = now_epoch();
    let pending = rt
        .pending_restores
        .get_mut(&req.pending_id)
        .ok_or_else(|| ApiError(AppError::NotFound("La restauración pendiente no existe o expiró.".into())))?;
    let binding = pending
        .header
        .vault
        .custodian
        .as_ref()
        .ok_or_else(|| ApiError(AppError::BadRequest("Este respaldo no incluye bloque de custodia; usa «Restaurar con la sesión actual» si la base está abierta en la instalación original.".into())))?;
    let pin = req.recovery_pin.as_deref().ok_or_else(|| {
        ApiError(AppError::BadRequest(
            "Indica la clave de autorización de recuperación para autenticar el reto.".into(),
        ))
    })?;
    let auth_key = Zeroizing::new(app_err(challenge_auth_key_from_recovery_pin(
        pin,
        &pending.header.vault.vault_id,
    ))?);
    let pub_bytes = app_err(b64d(&binding.public_key_b64))?;
    let pub_key: [u8; 32] = pub_bytes.try_into().map_err(|_| ApiError(AppError::Internal("clave de custodia inválida".into())))?;
    let vault_id = pending.header.vault.vault_id.clone();
    let (challenge, code) = create_master_challenge(
        &vault_id,
        &pub_key,
        now,
        ChallengeMode::RecoveryPin,
        &auth_key,
    );
    let expires_at = challenge.expires_at;
    let key_id = binding.key_id.clone();
    pending.challenge = Some(challenge);
    pending.source_dek = None;
    pending.backup_key = None;
    pending.verified_at = None;
    Ok(Json(MasterChallengeResponse {
        pending_id: req.pending_id,
        challenge_code: code,
        expires_at: utc_rfc3339(expires_at),
        instructions: "Abre la app custodia en el dispositivo de custodia, elige «Responder reto», pega este código AMXQ2 y teclea la misma clave de autorización de recuperación. Pega aquí la respuesta AMXR2.".into(),
        custodian_key_id: key_id,
    }))
}

async fn recovery_respond(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<MasterVerifyRequest>,
) -> ApiResult<Json<RestoreSummary>> {
    app_err(require_local(transport, "La restauración de respaldos"))?;
    let mut rt = st.inner.runtime.lock();
    if rt.db.is_some() {
        app_err(rt.require_director(&headers))?;
    }
    if req.pending_id.is_empty() || req.pending_id.len() > 64 || req.response_code.len() > 1024 {
        return Err(ApiError(AppError::MasterInvalid));
    }
    pending_cleanup(&mut rt, Some(&req.pending_id));
    let now = now_epoch();
    let data_dir = st.data_dir().to_path_buf();
    let current_dek = rt.db.as_ref().map(|d| d.dek.clone());
    let current_vault_id = rt.vault.as_ref().map(|v| v.vault_id.clone());

    let (header, upload_path, was_unlocked) = {
        let pending = rt
            .pending_restores
            .get(&req.pending_id)
            .ok_or_else(|| ApiError(AppError::NotFound("La restauración pendiente no existe o expiró.".into())))?;
        (pending.header.clone(), pending.upload_path.clone(), pending.was_unlocked)
    };
    let same_vault = current_vault_id.as_deref() == Some(header.vault.vault_id.as_str());
    let no_custodian = header.vault.custodian.is_none();

    let source_dek: aulamx_core::crypto::Dek = if req.response_code.trim().eq_ignore_ascii_case("ACTUAL") {
        if !(was_unlocked && rt.db.is_some() && same_vault && no_custodian) {
            return Err(ApiError(AppError::MasterRequired));
        }
        current_dek.ok_or(ApiError(AppError::MasterRequired))?
    } else {
        let challenge = {
            let pending = rt
                .pending_restores
                .get_mut(&req.pending_id)
                .ok_or_else(|| ApiError(AppError::NotFound("La restauración pendiente ya no existe.".into())))?;
            pending
                .challenge
                .take()
                .ok_or_else(|| ApiError(AppError::BadRequest("Genera primero un reto para este respaldo.".into())))?
        };
        let (dek, _info) = match verify_master_response(&challenge, &req.response_code, now) {
            Ok(v) => v,
            Err(e) => {
                // Devolver el reto mientras no expire permite corregir la respuesta.
                if now <= challenge.expires_at {
                    if let Some(p) = rt.pending_restores.get_mut(&req.pending_id) {
                        p.challenge = Some(challenge);
                    }
                }
                return Err(ApiError(e));
            }
        };
        dek
    };

    let body = fs::read(&upload_path).map_err(|e| ApiError(AppError::Internal(format!("no se pudo leer el respaldo subido: {e}"))))?;
    if body.len() > 512 * 1024 * 1024 {
        return Err(ApiError(AppError::BadRequest("El respaldo excede el tamaño máximo de 512 MB.".into())));
    }
    let db_slice = app_err(backup_db_slice(&body))?;
    let backup_key = app_err(unwrap_backup_key(&source_dek, &header))?;
    let (prepared_path, summary) = app_err(prepare_restore(&data_dir, &header, db_slice, &backup_key, &source_dek))?;
    if let Some(p) = rt.pending_restores.get_mut(&req.pending_id) {
        p.source_dek = Some(source_dek);
        p.backup_key = Some(backup_key);
        p.prepared_path = Some(prepared_path);
        p.verified_at = Some(now);
    }
    Ok(Json(summary))
}

async fn recovery_apply(
    State(st): State<AppState>,
    Extension(transport): Extension<Transport>,
    headers: HeaderMap,
    Json(req): Json<PendingIdRequest>,
) -> ApiResult<Json<RestoreApplyResponse>> {
    app_err(require_local(transport, "La restauración de respaldos"))?;
    let mut rt = st.inner.runtime.lock();
    let actor = if rt.db.is_some() {
        Some(app_err(rt.require_director(&headers))?)
    } else {
        None
    };
    if req.pending_id.is_empty() || req.pending_id.len() > 64 {
        return Err(ApiError(AppError::NotFound("La restauración pendiente no existe o expiró.".into())));
    }
    let now = now_epoch();
    let (header, upload_path, ready, prepared_path, source_dek) = {
        let pending = rt
            .pending_restores
            .get(&req.pending_id)
            .ok_or_else(|| ApiError(AppError::NotFound("La restauración pendiente no existe o expiró.".into())))?;
        let ready = pending.verified_at.map(|t| now - t <= 1800).unwrap_or(false)
            && pending.prepared_path.as_ref().map(|p| p.exists()).unwrap_or(false)
            && pending.source_dek.is_some();
        (
            pending.header.clone(),
            pending.upload_path.clone(),
            ready,
            pending.prepared_path.clone(),
            pending.source_dek.clone(),
        )
    };
    if !ready {
        return Err(ApiError(AppError::BadRequest("Primero valida el respaldo con la llave maestra antes de aplicarlo.".into())));
    }
    let prepared_path = prepared_path.expect("prepared_path verificado");
    let source_dek = source_dek.expect("source_dek verificado");
    let data_dir = st.data_dir().to_path_buf();

    // Respaldo de seguridad del estado actual antes de reemplazar la base.
    if rt.db.is_some() {
        let school = {
            let db = rt.db.as_ref().ok_or(ApiError(AppError::Locked))?;
            app_err(get_school(&db.conn))?
        };
        let vault = rt.vault.clone().ok_or(ApiError(AppError::Locked))?;
        let bdir = resolve_backup_dir(&data_dir, school.backup_dir.as_deref());
        let db = rt.db.as_ref().ok_or(ApiError(AppError::Locked))?;
        let _ = app_err(create_backup(&data_dir, &bdir, &db.conn, &db.dek, &vault, "previo_restauracion"))?;
        if let Some(actor) = &actor {
            let _ = audit(
                &db.conn,
                Some(actor.id),
                &actor.username,
                &actor.rol,
                "restauracion_iniciada",
                Some("respaldo"),
                Some(&req.pending_id),
                "Se creó respaldo previo y se aplicará el respaldo validado",
            );
        }
    }

    // Cerrar la base actual antes de reemplazarla y revocar todas las sesiones
    // y autorizaciones en memoria, incluso si la instalación llegara a fallar.
    drop(rt.db.take());
    rt.sessions.clear();
    rt.master_grants.clear();
    rt.master_challenges.clear();
    rt.login_attempts.clear();
    rt.login_window_start = 0;
    rt.login_window_count = 0;
    app_err(install_restored_db(&data_dir, &prepared_path, &header))?;
    let db_path = data_dir.join(aulamx_core::db::DB_FILENAME);
    let new_conn = match open_encrypted(&db_path, &source_dek) {
        Ok(c) => c,
        Err(e) => {
            // El vault en disco ya corresponde al respaldo restaurado.
            rt.vault = Some(header.vault.clone());
            return Err(ApiError(AppError::Internal(format!("La base restaurada no se pudo abrir: {e}"))));
        }
    };
    rt.vault = Some(header.vault.clone());
    rt.db = Some(OpenDb { conn: new_conn, dek: source_dek });
    rt.touch_activity();
    // Limpiar todas las restauraciones pendientes.
    let ids: Vec<String> = rt.pending_restores.keys().cloned().collect();
    for id in ids {
        if let Some(p) = rt.pending_restores.remove(&id) {
            discard_pending(&p);
        }
    }
    let _ = fs::remove_file(&upload_path);

    if let Some(db) = rt.db.as_ref() {
        let (uid, uname, urol) = actor
            .as_ref()
            .map(|a| (Some(a.id), a.username.as_str(), a.rol.as_str()))
            .unwrap_or((None, "recuperacion", "sistema"));
        let _ = audit(
            &db.conn,
            uid,
            uname,
            urol,
            "respaldo_restaurado",
            Some("base"),
            None,
            &format!(
                "respaldo={}; creado={}; respaldo_previo={}",
                req.pending_id,
                header.created_at,
                if actor.is_some() { "sí" } else { "no aplica (equipo bloqueado)" }
            ),
        );
    }
    Ok(Json(RestoreApplyResponse {
        ok: true,
        mensaje: "Respaldo restaurado. Inicia sesión con las credenciales de la copia restaurada.".into(),
    }))
}
