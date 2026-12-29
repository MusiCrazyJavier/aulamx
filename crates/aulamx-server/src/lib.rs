// SPDX-License-Identifier: GPL-3.0-or-later
pub mod api;
pub mod tls;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aulamx_core::backup::BackupHeader;
use aulamx_core::crypto::{sha256_hex, CustodianBinding, Dek, Vault};
use aulamx_core::custody::MasterChallenge;
use aulamx_core::db::{read_vault, DB_FILENAME};
use aulamx_core::error::{AppError, AppResult};
use aulamx_core::face::FaceEngine;
use aulamx_core::fsutil::{cleanup_tmp_dir, ensure_private_dir};
use aulamx_core::models::UserInfo;
use axum::extract::{DefaultBodyLimit, Extension, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use parking_lot::Mutex;
use rust_embed::RustEmbed;
use tokio::sync::oneshot;

use crate::tls::TlsInfo;

pub const SESSION_COOKIE: &str = "aulamx_session";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Local,
    LanTls,
}

#[derive(Debug, Clone)]
pub struct ServerOptions {
    pub data_dir: PathBuf,
    pub local_port: u16,
    pub lan_port: u16,
    pub enable_lan: bool,
    pub app_version: String,
}

impl ServerOptions {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        ServerOptions {
            data_dir: data_dir.into(),
            local_port: 47821,
            lan_port: 47822,
            enable_lan: true,
            app_version: APP_VERSION.to_string(),
        }
    }
}

pub struct RunningServer {
    pub local_url: String,
    pub lan_url: Option<String>,
    pub ca_fingerprint: Option<String>,
    pub ca_pem: Option<String>,
    local_shutdown: Option<oneshot::Sender<()>>,
    lan_handle: Option<axum_server::Handle<SocketAddr>>,
}

impl RunningServer {
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.local_shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(h) = &self.lan_handle {
            h.shutdown();
        }
    }
}

pub struct OpenDb {
    pub conn: aulamx_core::db::DbConnection,
    pub dek: Dek,
}

pub struct Session {
    pub user_id: i64,
    pub created_at: i64,
    pub last_seen: i64,
}

#[derive(Default, Clone)]
pub struct LoginAttempts {
    pub fails: u32,
    pub locked_until: i64,
    pub last_fail: i64,
}

#[derive(Clone)]
pub struct MasterGrant {
    pub user_id: i64,
    pub session_hash: String,
    pub bucket: i64,
    pub expires_at: i64,
    pub verified_at: i64,
}

pub struct PendingRestore {
    pub header: BackupHeader,
    pub upload_path: PathBuf,
    pub created_at: i64,
    pub was_unlocked: bool,
    pub challenge: Option<MasterChallenge>,
    pub challenge_id: Option<String>,
    pub source_dek: Option<Dek>,
    pub backup_key: Option<Dek>,
    pub prepared_path: Option<PathBuf>,
    pub verified_at: Option<i64>,
    pub local_only: bool,
}

pub struct Runtime {
    pub vault: Option<Vault>,
    pub db: Option<OpenDb>,
    pub sessions: HashMap<String, Session>,
    pub login_attempts: HashMap<String, LoginAttempts>,
    pub login_window_start: i64,
    pub login_window_count: u32,
    /// Última actividad autenticada (para el bloqueo por inactividad).
    pub last_activity: i64,
    /// pending_id -> (session_hash, user_id, reto)
    pub master_challenges: HashMap<String, (String, i64, MasterChallenge)>,
    /// session_hash -> concesión de llave maestra (ligada a la sesión)
    pub master_grants: HashMap<String, MasterGrant>,
    pub pending_restores: HashMap<String, PendingRestore>,
}

impl Runtime {
    pub fn new(vault: Option<Vault>) -> Self {
        Runtime {
            vault,
            db: None,
            sessions: HashMap::new(),
            login_attempts: HashMap::new(),
            login_window_start: 0,
            login_window_count: 0,
            last_activity: now_epoch(),
            master_challenges: HashMap::new(),
            master_grants: HashMap::new(),
            pending_restores: HashMap::new(),
        }
    }

    pub fn needs_setup(&self) -> bool {
        self.vault.is_none()
    }

    pub fn locked(&self) -> bool {
        self.vault.is_some() && self.db.is_none()
    }

    pub fn db_ref(&self) -> AppResult<&OpenDb> {
        self.db.as_ref().ok_or(AppError::Locked)
    }

    pub fn db_mut(&mut self) -> AppResult<&mut OpenDb> {
        self.db.as_mut().ok_or(AppError::Locked)
    }

    pub fn cleanup(&mut self, now: i64) {
        self.sessions
            .retain(|_, s| now - s.created_at < 24 * 3600 && now - s.last_seen < 8 * 3600);
        let sessions = &self.sessions;
        self.master_challenges
            .retain(|_, (session_hash, _, c)| now <= c.expires_at && sessions.contains_key(session_hash));
        self.master_grants
            .retain(|session_hash, g| now < g.expires_at && sessions.contains_key(session_hash));
        // Restauraciones pendientes: 2 horas.
        self.pending_restores.retain(|_, p| now - p.created_at < 7200);
        self.login_attempts.retain(|_, a| now - a.last_fail < 3600 && (a.locked_until == 0 || now < a.locked_until + 3600));
    }

    pub fn create_session(&mut self, user_id: i64) -> String {
        let token = aulamx_core::crypto::b64url_e(&aulamx_core::crypto::random_bytes(32));
        let now = now_epoch();
        self.cleanup(now);
        self.last_activity = now;
        self.sessions.insert(
            token_hash(&token),
            Session {
                user_id,
                created_at: now,
                last_seen: now,
            },
        );
        token
    }

    pub fn touch_activity(&mut self) {
        self.last_activity = now_epoch();
    }

    /// Bloquea la base: cierra SQLCipher, revoca sesiones, concesiones y retos.
    pub fn lock_base(&mut self) {
        self.db = None;
        self.sessions.clear();
        self.master_grants.clear();
        self.master_challenges.clear();
        self.login_attempts.clear();
        self.login_window_start = 0;
        self.login_window_count = 0;
        self.last_activity = now_epoch();
    }

    pub fn invalidate_user_sessions(&mut self, user_id: i64) {
        self.sessions.retain(|_, s| s.user_id != user_id);
        self.master_grants.retain(|_, g| g.user_id != user_id);
        self.master_challenges.retain(|_, (_, uid, _)| *uid != user_id);
    }

    pub fn auth_session(&mut self, headers: &HeaderMap) -> AppResult<(String, UserInfo)> {
        let token = cookie_value(headers, SESSION_COOKIE).ok_or(AppError::Unauthorized)?;
        let hash = token_hash(&token);
        let now = now_epoch();
        let user_id = {
            let db = self.db.as_ref().ok_or(AppError::Locked)?;
            let sess = self.sessions.get_mut(&hash).ok_or(AppError::Unauthorized)?;
            if now - sess.created_at > 24 * 3600 || now - sess.last_seen > 8 * 3600 {
                return Err(AppError::Unauthorized);
            }
            sess.last_seen = now;
            let user = aulamx_core::users::get_user(&db.conn, sess.user_id)?;
            aulamx_core::users::ensure_account_usable(&user)?;
            sess.user_id
        };
        let user = {
            let db = self.db.as_ref().ok_or(AppError::Locked)?;
            aulamx_core::users::get_user(&db.conn, user_id)?
        };
        self.last_activity = now;
        Ok((hash, user))
    }

    /// Usuario autenticado con contraseña ya cambiada.
    pub fn require_user(&mut self, headers: &HeaderMap) -> AppResult<UserInfo> {
        let (_, user) = self.auth_session(headers)?;
        if user.must_change_password {
            return Err(AppError::PasswordChangeRequired);
        }
        if user.rol == aulamx_core::db::ROL_AUTORIDAD {
            return Err(AppError::Forbidden(
                "La cuenta de autoridad solo puede usar la consola de autoridad escolar.".into(),
            ));
        }
        Ok(user)
    }

    /// Sesión de la consola aislada de autoridad escolar.
    pub fn require_authority_session(&mut self, headers: &HeaderMap) -> AppResult<(String, UserInfo)> {
        let (hash, user) = self.auth_session(headers)?;
        if user.must_change_password {
            return Err(AppError::PasswordChangeRequired);
        }
        if user.rol != aulamx_core::db::ROL_AUTORIDAD {
            return Err(AppError::Forbidden(
                "Solo una cuenta de autoridad escolar puede usar esta consola.".into(),
            ));
        }
        Ok((hash, user))
    }

    /// Actos de dirección: los realiza una autoridad o, en entrega voluntaria,
    /// el director en funciones.
    pub fn require_authority_or_director(
        &mut self,
        headers: &HeaderMap,
    ) -> AppResult<(String, UserInfo)> {
        let (hash, user) = self.auth_session(headers)?;
        if user.must_change_password {
            return Err(AppError::PasswordChangeRequired);
        }
        if !matches!(
            user.rol.as_str(),
            aulamx_core::db::ROL_AUTORIDAD | aulamx_core::db::ROL_DIRECTOR
        ) {
            return Err(AppError::Forbidden(
                "Solo la autoridad escolar o el director en funciones pueden realizar esta acción.".into(),
            ));
        }
        Ok((hash, user))
    }

    pub fn require_director(&mut self, headers: &HeaderMap) -> AppResult<UserInfo> {
        Ok(self.require_director_session(headers)?.1)
    }

    /// Como `require_director`, pero también devuelve el hash de la sesión para
    /// ligar retos y concesiones de llave maestra a esta sesión concreta.
    pub fn require_director_session(&mut self, headers: &HeaderMap) -> AppResult<(String, UserInfo)> {
        let (hash, user) = self.auth_session(headers)?;
        if user.must_change_password {
            return Err(AppError::PasswordChangeRequired);
        }
        if user.rol != aulamx_core::db::ROL_DIRECTOR {
            return Err(AppError::Forbidden("Solo el director puede realizar esta acción.".into()));
        }
        Ok((hash, user))
    }

    pub fn master_grant_active(&self, session_hash: &str, user_id: i64) -> Option<MasterGrant> {
        let now = now_epoch();
        self.master_grants
            .get(session_hash)
            .filter(|g| g.user_id == user_id && now < g.expires_at)
            .cloned()
    }
}

pub fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn token_hash(token: &str) -> String {
    sha256_hex(token.as_bytes())
}

/// Extrae una cookie del encabezado `Cookie`.
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let p = part.trim();
        if let Some((k, v)) = p.split_once('=') {
            if k.trim() == name {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Firma el contenido de una cookie de sesión.
pub fn session_cookie(token: &str, transport: Transport) -> String {
    let secure = if transport == Transport::LanTls { "; Secure" } else { "" };
    format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=43200{secure}")
}

pub fn clear_session_cookie(transport: Transport) -> String {
    let secure = if transport == Transport::LanTls { "; Secure" } else { "" };
    format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0{secure}")
}

pub struct AppInner {
    pub opts: ServerOptions,
    pub runtime: Mutex<Runtime>,
    pub face: Mutex<Option<FaceEngine>>,
    pub lan_url: Option<String>,
    pub tls_fingerprint: Option<String>,
    pub ca_pem: Option<String>,
    pub allowed_hosts: Vec<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<AppInner>,
}

impl AppState {
    pub fn data_dir(&self) -> &Path {
        &self.inner.opts.data_dir
    }
}

#[derive(RustEmbed)]
#[folder = "../../dist"]
struct Assets;

async fn static_handler(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    // (archivo, ruta usada para el MIME, caché)
    let resolved: (Option<rust_embed::EmbeddedFile>, &str, &str) = if path.is_empty() {
        (Assets::get("index.html"), "index.html", "no-cache")
    } else if let Some(f) = Assets::get(path) {
        let cache = if path.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
        (Some(f), path, cache)
    } else if path.contains('.') {
        // Archivo inexistente con extensión: 404 real.
        return (StatusCode::NOT_FOUND, "No encontrado").into_response();
    } else {
        // Ruta del SPA: siempre se sirve index.html con tipo text/html.
        (Assets::get("index.html"), "index.html", "no-cache")
    };
    let (file, mime_path, cache) = resolved;
    let Some(file) = file else {
        return (StatusCode::NOT_FOUND, "La interfaz no está compilada.").into_response();
    };
    let mime = mime_guess::from_path(mime_path)
        .first_or_octet_stream()
        .to_string();
    let mut res = Response::new(axum::body::Body::from(file.data.into_owned()));
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(if cache.starts_with("public") { "public, max-age=31536000, immutable" } else { "no-cache" }));
    res
}

fn api_forbidden(message: &str, code: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({"error": message, "code": code})),
    )
        .into_response()
}

/// Extrae el nombre de host (sin puerto ni corchetes IPv6) de un Host header.
fn host_without_port(value: &str) -> Option<String> {
    let v = value.trim().trim_end_matches('.');
    if v.is_empty() {
        return None;
    }
    if let Some(rest) = v.strip_prefix('[') {
        let end = rest.find(']')?;
        let host = rest[..end].trim();
        if host.is_empty() {
            return None;
        }
        return Some(host.to_ascii_lowercase());
    }
    let host = v.split(':').next().unwrap_or("").trim();
    if host.is_empty() {
        None
    } else {
        Some(host.to_ascii_lowercase())
    }
}

/// Compara el origen de una petición con el Host al que fue dirigida.
fn origin_matches_host(origin: &str, host: &str) -> bool {
    let origin = origin.trim().to_ascii_lowercase();
    let Some((scheme, rest)) = origin.split_once("://") else { return false };
    if scheme != "http" && scheme != "https" {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or("").trim();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    let default_suffix = if scheme == "http" { ":80" } else { ":443" };
    let a = authority.strip_suffix(default_suffix).unwrap_or(authority);
    let h = host.strip_suffix(default_suffix).unwrap_or(&host);
    a == h
}

/// Obtiene el host tal como lo envió el cliente. En HTTP/2 el nombre viaja en
/// el pseudo-encabezado `:authority`, que Hyper expone en `req.uri().authority()`.
fn request_host(req: &Request) -> Option<String> {
    if let Some(h) = req.headers().get(header::HOST).and_then(|v| v.to_str().ok()) {
        if !h.trim().is_empty() {
            return Some(h.to_string());
        }
    }
    req.uri().authority().map(|a| a.as_str().to_string())
}

/// Rechaza peticiones con un Host que no corresponda a este equipo (defensa
/// contra DNS rebinding y accesos por nombres arbitrarios).
async fn host_guard(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let host = request_host(&req).and_then(|h| host_without_port(&h));
    let allowed = host
        .as_deref()
        .map(|h| st.inner.allowed_hosts.iter().any(|a| a == h))
        .unwrap_or(false);
    if !allowed {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            Json(serde_json::json!({"error": "Host no permitido para AulaMX.", "code": "bad_host"})),
        )
            .into_response();
    }
    next.run(req).await
}

async fn csrf_guard(req: Request, next: Next) -> Response {
    let is_api = req.uri().path() == "/api" || req.uri().path().starts_with("/api/");
    if is_api {
        if let Some(site) = req.headers().get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
            if site.eq_ignore_ascii_case("cross-site") {
                return api_forbidden("Solicitud entre sitios rechazada.", "csrf");
            }
        }
        if let Some(origin) = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
            let host = request_host(&req).unwrap_or_default();
            if !origin_matches_host(origin, &host) {
                return api_forbidden("El origen de la solicitud no está permitido.", "csrf");
            }
        }
    }
    let method = req.method().clone();
    if matches!(method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return next.run(req).await;
    }
    let ok = req
        .headers()
        .get("x-requested-with")
        .and_then(|v| v.to_str().ok())
        .map(|v| v == "AulaMX")
        .unwrap_or(false);
    if !ok {
        return api_forbidden("Falta el encabezado X-Requested-With: AulaMX.", "csrf");
    }
    next.run(req).await
}

async fn security_headers(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
            "default-src 'self'; img-src 'self' data: blob:; media-src 'self' blob:; connect-src 'self'; style-src 'self' 'unsafe-inline'; script-src 'self'; font-src 'self'; object-src 'none'; frame-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
        ));
    h.insert(header::HeaderName::from_static("permissions-policy"), HeaderValue::from_static("camera=(self), microphone=(), geolocation=(), payment=(), usb=(), bluetooth=()"));
    h.insert(header::HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin"));
    h.insert(header::HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-origin"));
    h.insert(header::HeaderName::from_static("x-permitted-cross-domain-policies"), HeaderValue::from_static("none"));
    res
}

fn build_router(state: AppState, transport: Transport) -> Router {
    let guard_state = state.clone();
    Router::new()
        .nest("/api", api::router())
        .fallback(static_handler)
        .layer(Extension(transport))
        .layer(middleware::from_fn_with_state(guard_state, host_guard))
        .layer(middleware::from_fn(csrf_guard))
        .layer(DefaultBodyLimit::max(24 * 1024 * 1024))
        .layer(middleware::from_fn(security_headers))
        .with_state(state)
}

/// Arranca el servidor local (HTTP en 127.0.0.1) y, si es posible, el servidor
/// LAN con TLS propio. Devuelve las URLs para que Tauri abra la interfaz.
pub async fn spawn_server(opts: ServerOptions) -> AppResult<RunningServer> {
    ensure_private_dir(&opts.data_dir)?;
    ensure_private_dir(&opts.data_dir.join("backups"))?;
    ensure_private_dir(&opts.data_dir.join("tmp"))?;
    ensure_private_dir(&opts.data_dir.join("archives"))?;
    // Limpia restos temporales de ejecuciones anteriores (p. ej. exportaciones
    // en texto claro o cargas de restauración abandonadas).
    let _ = cleanup_tmp_dir(&opts.data_dir);
    let vault = read_vault(&opts.data_dir)?;
    let runtime = Runtime::new(vault);
    let allowed_hosts = tls::allowed_host_names();

    // TLS local: si falla, el servidor local sigue funcionando sin LAN.
    let tls_info: Option<TlsInfo> = match tls::ensure_tls(&opts.data_dir) {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!("No se pudo preparar TLS local: {e}");
            None
        }
    };
    let lan_ip = tls_info.as_ref().and_then(|t| t.local_ip);
    let lan_url = if opts.enable_lan {
        lan_ip.map(|ip| format!("https://{}:{}", ip, opts.lan_port))
    } else {
        None
    };
    let ca_pem = tls_info.as_ref().map(|t| t.ca_pem.clone());
    let fingerprint = tls_info.as_ref().map(|t| t.fingerprint_sha256.clone());

    let inner = Arc::new(AppInner {
        opts: opts.clone(),
        runtime: Mutex::new(runtime),
        face: Mutex::new(None),
        lan_url: lan_url.clone(),
        tls_fingerprint: fingerprint.clone(),
        ca_pem: ca_pem.clone(),
        allowed_hosts,
    });
    let state = AppState { inner: inner.clone() };

    // Listener local.
    let local_addr = SocketAddr::from(([127, 0, 0, 1], opts.local_port));
    let local_listener = tokio::net::TcpListener::bind(local_addr)
        .await
        .map_err(|e| AppError::Internal(format!("No se pudo abrir el puerto local {}: {e}", opts.local_port)))?;
    let local_router = build_router(state.clone(), Transport::Local);
    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let local_url = format!("http://127.0.0.1:{}", opts.local_port);
    tokio::spawn(async move {
        let server = axum::serve(local_listener, local_router).with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        });
        if let Err(e) = server.await {
            tracing::error!("Servidor local terminó con error: {e}");
        }
    });

    // Listener LAN con TLS, ligado solo a la IP local anunciada (no a todas las
    // interfaces del equipo).
    let mut lan_handle = None;
    if opts.enable_lan {
        match (tls_info.as_ref(), lan_url.as_ref(), lan_ip) {
            (Some(_), Some(_), None) => {
                tracing::warn!("No hay IPv4 local para el acceso LAN; solo queda disponible el acceso local.");
            }
            (Some(t), Some(_), Some(ip)) => {
                match std::net::TcpListener::bind((ip, opts.lan_port)) {
                    Ok(probe) => {
                        drop(probe);
                        match axum_server::tls_rustls::RustlsConfig::from_pem_file(&t.cert_path, &t.key_path).await {
                            Ok(cfg) => {
                                let handle = axum_server::Handle::new();
                                let lan_router = build_router(state.clone(), Transport::LanTls);
                                let task_handle = handle.clone();
                                let addr = SocketAddr::from((ip, opts.lan_port));
                                tokio::spawn(async move {
                                    if let Err(e) = axum_server::bind_rustls(addr, cfg)
                                        .handle(task_handle)
                                        .serve(lan_router.into_make_service())
                                        .await
                                    {
                                        tracing::error!("Servidor LAN terminó con error: {e}");
                                    }
                                });
                                tracing::info!("LAN AulaMX disponible en https://{ip}:{}", opts.lan_port);
                                lan_handle = Some(handle);
                            }
                            Err(e) => tracing::warn!("TLS LAN no disponible: {e}"),
                        }
                    }
                    Err(e) => tracing::warn!("No se pudo abrir {ip}:{} para LAN: {e}", opts.lan_port),
                }
            }
            _ => {}
        }
    }

    // Respaldo automático periódico.
    {
        let st = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(600));
            // Primer chequeo tras 25 s de iniciado.
            tokio::time::sleep(Duration::from_secs(25)).await;
            loop {
                tick.tick().await;
                let _ = run_auto_backup_if_needed(&st);
            }
        });
    }

    // Bloqueo automático por inactividad.
    {
        let st = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(15));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                if let Err(e) = run_auto_lock_if_idle(&st) {
                    tracing::warn!("No se pudo evaluar el bloqueo automático: {e}");
                }
            }
        });
    }

    Ok(RunningServer {
        local_url,
        lan_url,
        ca_fingerprint: fingerprint,
        ca_pem,
        local_shutdown: Some(shutdown_tx),
        lan_handle,
    })
}

pub fn resolve_backup_dir(data_dir: &Path, configured: Option<&str>) -> PathBuf {
    match configured.map(str::trim) {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => data_dir.join("backups"),
    }
}

/// Bloquea la base si pasaron los minutos de inactividad configurados en el
/// plantel (0 desactiva el bloqueo automático). No bloquea durante una
/// restauración pendiente.
pub fn run_auto_lock_if_idle(state: &AppState) -> AppResult<bool> {
    let mut rt = state.inner.runtime.lock();
    let Some(db) = rt.db.as_ref() else { return Ok(false) };
    if !rt.pending_restores.is_empty() {
        return Ok(false);
    }
    let school = aulamx_core::db::get_school(&db.conn)?;
    let minutes = school.auto_lock_minutes;
    if minutes <= 0 {
        return Ok(false);
    }
    let now = now_epoch();
    if now.saturating_sub(rt.last_activity) < minutes.saturating_mul(60) {
        return Ok(false);
    }
    let _ = aulamx_core::db::audit(
        &db.conn,
        None,
        "sistema",
        "sistema",
        "base_bloqueada_inactividad",
        Some("seguridad"),
        None,
        &format!("Bloqueo automático tras {minutes} minuto(s) sin actividad"),
    );
    rt.lock_base();
    tracing::info!("Base bloqueada automáticamente tras {minutes} minuto(s) sin actividad");
    Ok(true)
}

/// Ejecuta un respaldo automático si hoy aún no existe uno y la base está abierta.
pub fn run_auto_backup_if_needed(state: &AppState) -> AppResult<Option<aulamx_core::models::BackupInfo>> {
    let rt = state.inner.runtime.lock();
    let Some(db) = rt.db.as_ref() else { return Ok(None) };
    let Some(vault) = rt.vault.as_ref() else { return Ok(None) };
    let school = aulamx_core::db::get_school(&db.conn)?;
    if !school.backup_auto {
        return Ok(None);
    }
    let backup_dir = resolve_backup_dir(state.data_dir(), school.backup_dir.as_deref());
    let today = chrono::Local::now().format("%Y%m%d").to_string();
    let ya_existe = aulamx_core::backup::list_backups(&backup_dir)
        .iter()
        .any(|b| b.label == "automatico" && b.filename.contains(&format!("aulamx-{today}-")));
    if ya_existe {
        return Ok(None);
    }
    let info = aulamx_core::backup::create_backup(state.data_dir(), &backup_dir, &db.conn, &db.dek, vault, "automatico")?;
    let _ = aulamx_core::backup::prune_auto_backups(&backup_dir, school.backup_keep);
    let _ = aulamx_core::db::audit(
        &db.conn,
        None,
        "sistema",
        "sistema",
        "respaldo_automatico",
        Some("respaldo"),
        Some(&info.filename),
        &format!("archivo={}; bytes={}", info.filename, info.size_bytes),
    );
    Ok(Some(info))
}

/// Indica si una sesión de director tiene una concesión maestra vigente.
pub fn master_status(state: &AppState, session_hash: &str, user_id: i64) -> Option<MasterGrant> {
    state.inner.runtime.lock().master_grant_active(session_hash, user_id)
}

/// Referencia al estado de la base actual; usada por la app Tauri y pruebas.
pub fn db_present(state: &AppState) -> bool {
    state.inner.runtime.lock().db.is_some()
}

pub fn data_dir_has_db(data_dir: &Path) -> bool {
    data_dir.join(DB_FILENAME).exists()
}

#[allow(dead_code)]
fn _assert_custodian(_: &CustodianBinding) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_host_usa_host_o_authority_http2() {
        let con_host = Request::builder()
            .uri("http://127.0.0.1:47821/api/health")
            .header(header::HOST, "192.168.1.32:47822")
            .body(axum::body::Body::empty())
            .unwrap();
        assert_eq!(request_host(&con_host).as_deref(), Some("192.168.1.32:47822"));

        // En HTTP/2 no hay cabecera Host: el nombre llega en :authority y Hyper
        // lo expone en la URI de la petición.
        let h2 = Request::builder()
            .uri("https://192.168.1.32:47822/api/health")
            .body(axum::body::Body::empty())
            .unwrap();
        assert!(h2.headers().get(header::HOST).is_none());
        assert_eq!(request_host(&h2).as_deref(), Some("192.168.1.32:47822"));
        assert_eq!(host_without_port(&request_host(&h2).unwrap()).as_deref(), Some("192.168.1.32"));
    }

    #[test]
    fn origin_coincide_con_host_incluido_puerto() {
        assert!(origin_matches_host("https://192.168.1.32:47822", "192.168.1.32:47822"));
        assert!(origin_matches_host("https://192.168.1.32", "192.168.1.32:443"));
        assert!(!origin_matches_host("http://evil.example", "192.168.1.32:47822"));
    }
}
