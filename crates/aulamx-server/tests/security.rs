// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;
use std::sync::Arc;

use aulamx_core::backup::create_backup;
use aulamx_core::crypto::Dek;
use aulamx_core::custody::{
    enrollment_code, new_custodian_secret, public_key_of, respond_to_challenge,
};
use aulamx_core::db::{setup_installation, SetupOutcome};
use aulamx_core::authority::activate_authority;
use aulamx_core::models::{
    AuthoritySetupInput, CreateUserRequest, Period, SchoolConfig, SetupRequest, UpdateUserRequest,
};
use aulamx_core::users::{
    authenticate, change_password, create_user, get_user_by_username, update_user,
};
use aulamx_server::{
    now_epoch, run_auto_lock_if_idle, spawn_server, AppInner, AppState, OpenDb, RunningServer, Runtime,
    ServerOptions,
};
use parking_lot::Mutex;
use reqwest::StatusCode;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn school(_custodian: bool) -> SchoolConfig {
    SchoolConfig {
        nombre: "Escuela Primaria Seguridad".into(),
        cct: "09DPR7777X".into(),
        turno: "matutino".into(),
        entidad: "Ciudad de México".into(),
        municipio: "Benito Juárez".into(),
        direccion: "Calle Prueba 1".into(),
        telefono: "5555555555".into(),
        responsable: "Directora Seguridad".into(),
        tipo_plantel: "primaria".into(),
        cam_tipo: None,
        modalidad: "escolarizado".into(),
        ciclo_escolar: "2026-2027".into(),
        fecha_inicio: "2026-08-31".into(),
        fecha_fin: "2027-07-09".into(),
        primaria_eval_mode: "campos".into(),
        face_enabled: true,
        face_threshold: 0.42,
        face_margin: 0.08,
        backup_auto: false,
        backup_dir: None,
        backup_keep: 30,
        alerta_asistencia: 80.0,
        auto_lock_minutes: 15,
    }
}

fn periods() -> Vec<Period> {
    vec![
        Period { numero: 1, nombre: "Periodo 1".into(), inicio: "2026-08-31".into(), fin: "2026-11-30".into() },
        Period { numero: 2, nombre: "Periodo 2".into(), inicio: "2026-12-01".into(), fin: "2027-03-31".into() },
        Period { numero: 3, nombre: "Periodo 3".into(), inicio: "2027-04-01".into(), fin: "2027-07-09".into() },
    ]
}

fn authorities() -> Vec<AuthoritySetupInput> {
    vec![AuthoritySetupInput { username: "autoridad".into(), nombre: "Supervisión Escolar".into(), cargo: "Supervisor".into() }]
}

fn setup(dir: &Path, code: Option<String>) -> SetupOutcome {
    setup_installation(
        dir,
        &SetupRequest { school: school(code.is_some()), periods: periods(), custodian_enrollment_code: code, authorities: authorities() },
    )
    .unwrap()
}

fn director_temp_password(outcome: &SetupOutcome) -> String {
    outcome
        .response
        .credentials
        .iter()
        .find(|c| c.username == "director")
        .unwrap()
        .password
        .clone()
}

fn cred_temp(outcome: &SetupOutcome, username: &str) -> String {
    outcome
        .response
        .credentials
        .iter()
        .find(|c| c.username == username)
        .unwrap()
        .password
        .clone()
}

fn set_initial_password(
    outcome: &SetupOutcome,
    data_dir: &Path,
    username: &str,
    temp: &str,
    new_password: &str,
) -> aulamx_core::models::UserInfo {
    let user = authenticate(&outcome.conn, username, temp).unwrap();
    change_password(&outcome.conn, data_dir, &user, temp, new_password, &outcome.dek).unwrap()
}

fn tiny_png_data_url() -> String {
    // PNG 1x1 válido para el normalizador de evidencia.
    const B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    format!("data:image/png;base64,{B64}")
}

fn free_port() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap().port()
}

async fn start_server(dir: &Path) -> (RunningServer, String, u16) {
    let port = free_port();
    let mut opts = ServerOptions::new(dir.to_path_buf());
    opts.local_port = port;
    opts.lan_port = free_port();
    opts.enable_lan = false;
    let server = spawn_server(opts).await.unwrap();
    (server, format!("http://127.0.0.1:{port}"), port)
}

fn session_cookie(resp: &reqwest::Response) -> String {
    let raw = resp
        .headers()
        .get("set-cookie")
        .expect("Set-Cookie esperado")
        .to_str()
        .unwrap();
    assert!(raw.contains("HttpOnly"));
    assert!(raw.contains("SameSite=Strict"));
    raw.split(';').next().unwrap().split_once('=').unwrap().1.to_string()
}

async fn login(client: &reqwest::Client, base: &str, user: &str, password: &str) -> reqwest::Response {
    client
        .post(format!("{base}/api/auth/login"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": user, "password": password}))
        .send()
        .await
        .unwrap()
}

async fn post_json(
    client: &reqwest::Client,
    base: &str,
    cookie: &str,
    path: &str,
    body: Value,
) -> reqwest::Response {
    client
        .post(format!("{base}{path}"))
        .header("X-Requested-With", "AulaMX")
        .header("Cookie", format!("aulamx_session={cookie}"))
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn post_empty(client: &reqwest::Client, base: &str, cookie: &str, path: &str) -> reqwest::Response {
    client
        .post(format!("{base}{path}"))
        .header("X-Requested-With", "AulaMX")
        .header("Cookie", format!("aulamx_session={cookie}"))
        .send()
        .await
        .unwrap()
}

async fn get_auth(client: &reqwest::Client, base: &str, cookie: &str, path: &str) -> reqwest::Response {
    client
        .get(format!("{base}{path}"))
        .header("Cookie", format!("aulamx_session={cookie}"))
        .send()
        .await
        .unwrap()
}

async fn raw_http(port: u16, request: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    String::from_utf8_lossy(&buf).to_string()
}

fn body_code(body: &Value) -> &str {
    body.get("code").and_then(Value::as_str).unwrap_or("")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn host_permitido_origen_csrf_encabezados_y_limite_de_cuerpo() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let temp = director_temp_password(&outcome);
    drop(outcome);
    let (mut server, base, port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();

    let health = client.get(format!("{base}/api/health")).send().await.unwrap();
    assert_eq!(health.status(), StatusCode::OK);
    let h = health.headers();
    assert!(h.get("cache-control").unwrap().to_str().unwrap().contains("no-store"));
    assert_eq!(h.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(h.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(h.get("referrer-policy").unwrap(), "no-referrer");
    assert_eq!(h.get("cross-origin-opener-policy").unwrap(), "same-origin");
    assert_eq!(h.get("cross-origin-resource-policy").unwrap(), "same-origin");
    let csp = h.get("content-security-policy").unwrap().to_str().unwrap();
    assert!(csp.contains("script-src 'self'"));
    assert!(csp.contains("frame-ancestors 'none'"));

    // Host fuera de la lista local (DNS rebinding) se rechaza.
    let raw = raw_http(port, "GET /api/health HTTP/1.1\r\nHost: evil.example\r\nConnection: close\r\n\r\n").await;
    assert!(raw.starts_with("HTTP/1.1 421"), "respuesta inesperada: {raw}");
    let raw = raw_http(port, &format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n")).await;
    assert!(raw.starts_with("HTTP/1.1 200"), "respuesta inesperada: {raw}");

    // Origen ajeno en una petición de API se rechaza aunque traiga CSRF header.
    let bad = client
        .post(format!("{base}/api/auth/login"))
        .header("X-Requested-With", "AulaMX")
        .header("Origin", "http://evil.example")
        .json(&json!({"username": "director", "password": temp}))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_code(&bad.json().await.unwrap()), "csrf");

    // Cuerpo excesivo en login se rechaza antes de procesarlo.
    let huge = client
        .post(format!("{base}/api/auth/login"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "director", "password": "x".repeat(20_000)}))
        .send()
        .await
        .unwrap();
    assert_eq!(huge.status(), StatusCode::PAYLOAD_TOO_LARGE);

    // Login legítimo con Origin del mismo host.
    let ok = client
        .post(format!("{base}/api/auth/login"))
        .header("X-Requested-With", "AulaMX")
        .header("Origin", base.as_str())
        .json(&json!({"username": "director", "password": temp}))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK, "login falló: {:?}", ok.text().await);
    let _cookie = session_cookie(&ok);

    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn concesion_maestra_ligada_a_sesion_y_revocada_al_salir() {
    let dir = tempfile::tempdir().unwrap();
    let secret = new_custodian_secret();
    let enrollment = enrollment_code(&public_key_of(&secret));
    let outcome = setup(dir.path(), Some(enrollment));
    let temp = director_temp_password(&outcome);
    let dek: Dek = outcome.dek.clone();
    let vault_id = outcome.response.vault_id.clone();
    drop(outcome);
    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();
    let new_password = "DirectoraSegura2026!";

    // Primer ingreso: cambio obligatorio de contraseña.
    let first = login(&client, &base, "director", &temp).await;
    assert_eq!(first.status(), StatusCode::OK);
    let cookie_temp = session_cookie(&first);
    let changed = post_json(
        &client,
        &base,
        &cookie_temp,
        "/api/auth/change-password",
        json!({"current_password": temp, "new_password": new_password}),
    )
    .await;
    assert_eq!(changed.status(), StatusCode::OK);
    let cookie_a = session_cookie(&changed);

    // Segunda sesión del mismo director.
    let second = login(&client, &base, "director", new_password).await;
    assert_eq!(second.status(), StatusCode::OK);
    let cookie_b = session_cookie(&second);

    // Un reto creado en la sesión A no se puede responder desde la sesión B.
    let ch_a = post_empty(&client, &base, &cookie_a, "/api/master/challenge").await;
    assert_eq!(ch_a.status(), StatusCode::OK);
    let ch_a: Value = ch_a.json().await.unwrap();
    let now = aulamx_server::now_epoch();
    let response_code = respond_to_challenge(
        &secret,
        &vault_id,
        &dek,
        ch_a["challenge_code"].as_str().unwrap(),
        now,
        None,
    )
    .unwrap();
    let wrong_session = post_json(
        &client,
        &base,
        &cookie_b,
        "/api/master/respond",
        json!({"pending_id": ch_a["pending_id"], "response_code": response_code}),
    )
    .await;
    assert_eq!(wrong_session.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_code(&wrong_session.json().await.unwrap()), "master_invalid");

    // La sesión A obtiene una concesión válida solo para sí misma.
    let ch_a = post_empty(&client, &base, &cookie_a, "/api/master/challenge").await;
    assert_eq!(ch_a.status(), StatusCode::OK);
    let ch_a: Value = ch_a.json().await.unwrap();
    let response_code = respond_to_challenge(
        &secret,
        &vault_id,
        &dek,
        ch_a["challenge_code"].as_str().unwrap(),
        aulamx_server::now_epoch(),
        None,
    )
    .unwrap();
    let responded = post_json(
        &client,
        &base,
        &cookie_a,
        "/api/master/respond",
        json!({"pending_id": ch_a["pending_id"], "response_code": response_code}),
    )
    .await;
    assert_eq!(responded.status(), StatusCode::OK);

    let status_a: Value = get_auth(&client, &base, &cookie_a, "/api/master/status").await.json().await.unwrap();
    assert_eq!(status_a["active"], Value::Bool(true));
    let status_b: Value = get_auth(&client, &base, &cookie_b, "/api/master/status").await.json().await.unwrap();
    assert_eq!(status_b["active"], Value::Bool(false));

    // La exportación abierta exige la concesión de la sesión actual.
    let export_b = post_empty(&client, &base, &cookie_b, "/api/export/database").await;
    assert_eq!(export_b.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_code(&export_b.json().await.unwrap()), "master_required");
    let export_a = post_empty(&client, &base, &cookie_a, "/api/export/database").await;
    assert_eq!(export_a.status(), StatusCode::OK);
    let bytes = export_a.bytes().await.unwrap();
    assert!(bytes.starts_with(b"SQLite format 3\0"));

    // Logout revoca la sesión A y su concesión; un nuevo login no la hereda.
    let out = post_empty(&client, &base, &cookie_a, "/api/auth/logout").await;
    assert_eq!(out.status(), StatusCode::OK);
    assert!(out.headers().get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    let old_a = get_auth(&client, &base, &cookie_a, "/api/master/status").await;
    assert_eq!(old_a.status(), StatusCode::UNAUTHORIZED);

    let again = login(&client, &base, "director", new_password).await;
    assert_eq!(again.status(), StatusCode::OK);
    let cookie_c = session_cookie(&again);
    let status_c: Value = get_auth(&client, &base, &cookie_c, "/api/master/status").await.json().await.unwrap();
    assert_eq!(status_c["active"], Value::Bool(false));
    let export_c = post_empty(&client, &base, &cookie_c, "/api/export/database").await;
    assert_eq!(export_c.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_code(&export_c.json().await.unwrap()), "master_required");

    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn la_carga_de_respaldo_permite_mas_de_24mb_pero_valida_formato() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    drop(outcome);
    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();

    let big = vec![0u8; 25 * 1024 * 1024];
    let res = client
        .post(format!("{base}/api/recovery/upload"))
        .header("X-Requested-With", "AulaMX")
        .header("Content-Type", "application/octet-stream")
        .body(big)
        .send()
        .await
        .unwrap();
    // Supera el límite global de 24 MB y llega al validador del respaldo
    // (la ruta de restauración conserva su límite propio de 512 MB).
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body_code(&res.json().await.unwrap()), "bad_request");

    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bloqueo_tras_cinco_intentos_fallidos() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let temp = director_temp_password(&outcome);
    drop(outcome);
    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();

    for _ in 0..5 {
        let res = login(&client, &base, "director", "ClaveIncorrecta2026").await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }
    // Incluso con la contraseña correcta, la cuenta queda bloqueada temporalmente.
    let blocked = login(&client, &base, "director", &temp).await;
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(body_code(&blocked.json().await.unwrap()), "too_many_attempts");

    // Un usuario inexistente no crea cuentas ni desbloquea la base.
    let unknown = login(&client, &base, "nadie", "ClaveIncorrecta2026").await;
    assert_eq!(unknown.status(), StatusCode::UNAUTHORIZED);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bloqueo_manual_y_recuperacion_con_clave_autenticada() {
    let dir = tempfile::tempdir().unwrap();
    let secret = new_custodian_secret();
    let enrollment = enrollment_code(&public_key_of(&secret));
    let outcome = setup(dir.path(), Some(enrollment));
    let temp = director_temp_password(&outcome);
    let dek: Dek = outcome.dek.clone();
    let vault_id = outcome.response.vault_id.clone();
    let new_password = "DirectoraSegura2026!";
    // Cambia la contraseña y crea un respaldo antes de arrancar el servidor.
    let director = authenticate(&outcome.conn, "director", &temp).unwrap();
    change_password(&outcome.conn, dir.path(), &director, &temp, new_password, &dek).unwrap();
    let info = create_backup(
        dir.path(),
        &dir.path().join("backups"),
        &outcome.conn,
        &dek,
        &outcome.vault,
        "manual",
    )
    .unwrap();
    let backup_bytes = std::fs::read(dir.path().join("backups").join(&info.filename)).unwrap();
    drop(outcome);
    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();

    let first = login(&client, &base, "director", new_password).await;
    assert_eq!(first.status(), StatusCode::OK);
    let cookie = session_cookie(&first);

    // Bloqueo manual: cierra la base, revoca la sesión y exige login para desbloquear.
    let locked = post_empty(&client, &base, &cookie, "/api/auth/lock").await;
    assert_eq!(locked.status(), StatusCode::OK);
    assert!(locked.headers().get("set-cookie").unwrap().to_str().unwrap().contains("Max-Age=0"));
    let old = get_auth(&client, &base, &cookie, "/api/auth/me").await;
    assert_eq!(old.status(), StatusCode::LOCKED);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    let unlocked = login(&client, &base, "director", new_password).await;
    assert_eq!(unlocked.status(), StatusCode::OK);
    let cookie = session_cookie(&unlocked);

    // Sube el respaldo y exige la clave de autorización de recuperación.
    let up = client
        .post(format!("{base}/api/recovery/upload"))
        .header("X-Requested-With", "AulaMX")
        .header("Cookie", format!("aulamx_session={cookie}"))
        .header("X-Filename", "respaldo.aulamx")
        .body(backup_bytes)
        .send()
        .await
        .unwrap();
    assert_eq!(up.status(), StatusCode::OK);
    let inspect: Value = up.json().await.unwrap();
    let pending_id = inspect["pending_id"].as_str().unwrap().to_string();

    let missing_pin = post_json(
        &client,
        &base,
        &cookie,
        "/api/recovery/challenge",
        json!({"pending_id": pending_id}),
    )
    .await;
    assert_eq!(missing_pin.status(), StatusCode::BAD_REQUEST);
    let short_pin = post_json(
        &client,
        &base,
        &cookie,
        "/api/recovery/challenge",
        json!({"pending_id": pending_id, "recovery_pin": "corta"}),
    )
    .await;
    assert_eq!(short_pin.status(), StatusCode::BAD_REQUEST);

    let pin = "ClaveRecuperacion2026";
    let ch = post_json(
        &client,
        &base,
        &cookie,
        "/api/recovery/challenge",
        json!({"pending_id": pending_id, "recovery_pin": pin}),
    )
    .await;
    assert_eq!(ch.status(), StatusCode::OK);
    let ch: Value = ch.json().await.unwrap();
    let challenge_code = ch["challenge_code"].as_str().unwrap();
    assert!(challenge_code.starts_with("AMXQ2.P."));

    // Sin la misma clave (o con clave incorrecta) la custodia no responde.
    assert!(respond_to_challenge(
        &secret,
        &vault_id,
        &dek,
        challenge_code,
        aulamx_server::now_epoch(),
        Some("OtraClaveRecuperacion2026"),
    )
    .is_err());
    let response_code = respond_to_challenge(
        &secret,
        &vault_id,
        &dek,
        challenge_code,
        aulamx_server::now_epoch(),
        Some(pin),
    )
    .unwrap();
    assert!(response_code.starts_with("AMXR2."));
    let validated = post_json(
        &client,
        &base,
        &cookie,
        "/api/recovery/respond",
        json!({"pending_id": pending_id, "response_code": response_code}),
    )
    .await;
    assert_eq!(validated.status(), StatusCode::OK);
    let applied = post_json(
        &client,
        &base,
        &cookie,
        "/api/recovery/apply",
        json!({"pending_id": pending_id}),
    )
    .await;
    assert_eq!(applied.status(), StatusCode::OK);

    // Sesiones revocadas y base restaurada operativa con la contraseña del respaldo.
    let after = login(&client, &base, "director", new_password).await;
    assert_eq!(after.status(), StatusCode::OK);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(false));

    server.shutdown();
}

#[test]
fn bloqueo_automatico_por_inactividad() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let state = AppState {
        inner: Arc::new(AppInner {
            opts: ServerOptions::new(dir.path()),
            runtime: Mutex::new(Runtime::new(Some(outcome.vault))),
            face: Mutex::new(None),
            lan_url: None,
            tls_fingerprint: None,
            ca_pem: None,
            allowed_hosts: vec!["127.0.0.1".into()],
        }),
    };
    {
        let mut rt = state.inner.runtime.lock();
        rt.db = Some(OpenDb { conn: outcome.conn, dek: outcome.dek });
        // El valor por defecto es 15 minutos; simula 16 minutos sin actividad.
        rt.last_activity = now_epoch() - 16 * 60;
    }
    assert!(run_auto_lock_if_idle(&state).unwrap());
    {
        let rt = state.inner.runtime.lock();
        assert!(rt.db.is_none(), "la base debe quedar bloqueada");
        assert!(rt.sessions.is_empty());
    }
    // Con la base ya bloqueada no vuelve a disparar el evento.
    assert!(!run_auto_lock_if_idle(&state).unwrap());
}


#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn consola_autoridad_aislada_y_desbloqueo_por_roles() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let temp_dir = director_temp_password(&outcome);
    let temp_doc = cred_temp(&outcome, "docente");
    let temp_sec = cred_temp(&outcome, "secretaria");
    let auth_code = outcome.response.authorities_created[0].activation_code.clone();

    let director = set_initial_password(&outcome, dir.path(), "director", &temp_dir, "DirectorUnlock2026!");
    let _docente = set_initial_password(&outcome, dir.path(), "docente", &temp_doc, "DocenteUnlock2026!");
    let sec = get_user_by_username(&outcome.conn, "secretaria").unwrap().unwrap();
    let _director = update_user(
        &outcome.conn,
        &director,
        sec.id,
        &UpdateUserRequest {
            nombre: sec.nombre.clone(),
            rol: "secretaria".into(),
            activo: true,
            valid_from: None,
            valid_until: None,
        },
    )
    .unwrap();
    let _sec = set_initial_password(&outcome, dir.path(), "secretaria", &temp_sec, "SecretariaUnlock2026!");
    let created_sub = create_user(
        &outcome.conn,
        dir.path(),
        &director,
        &CreateUserRequest {
            username: "subdir".into(),
            nombre: "Subdirector Desbloqueo".into(),
            rol: "subdirector".into(),
            valid_from: None,
            valid_until: None,
        },
        &outcome.dek,
    )
    .unwrap();
    let _sub = set_initial_password(
        &outcome,
        dir.path(),
        "subdir",
        &created_sub.temporary_password,
        "SubdirectorUnlock2026!",
    );
    activate_authority(&outcome.conn, "autoridad", &auth_code, "AutoridadUnlock2026!").unwrap();
    let authority_id = get_user_by_username(&outcome.conn, "autoridad").unwrap().unwrap().id;
    // El director no puede modificar una cuenta de autoridad desde el portal.
    let intento = update_user(
        &outcome.conn,
        &director,
        authority_id,
        &UpdateUserRequest {
            nombre: "Intento".into(),
            rol: "docente".into(),
            activo: false,
            valid_from: None,
            valid_until: None,
        },
    );
    assert!(intento.is_err());
    drop(outcome);

    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    // La autoridad no puede desbloquear la base (no tiene envoltura de DEK).
    let auth_locked = login(&client, &base, "autoridad", "AutoridadUnlock2026!").await;
    assert_eq!(auth_locked.status(), StatusCode::UNAUTHORIZED);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    // Secretaría tampoco puede desbloquear la base, aun con contraseña correcta.
    let sec_locked = login(&client, &base, "secretaria", "SecretariaUnlock2026!").await;
    assert_eq!(sec_locked.status(), StatusCode::LOCKED);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    // Docente desbloquea en el anfitrión.
    let doc_login = login(&client, &base, "docente", "DocenteUnlock2026!").await;
    assert_eq!(doc_login.status(), StatusCode::OK);
    let doc_cookie = session_cookie(&doc_login);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(false));

    // Con la base abierta, la autoridad inicia sesión en su consola aislada.
    let auth_login = login(&client, &base, "autoridad", "AutoridadUnlock2026!").await;
    assert_eq!(auth_login.status(), StatusCode::OK);
    let auth_cookie = session_cookie(&auth_login);
    let me: Value = get_auth(&client, &base, &auth_cookie, "/api/auth/me").await.json().await.unwrap();
    assert_eq!(me["user"]["rol"], "autoridad");
    assert_eq!(get_auth(&client, &base, &auth_cookie, "/api/authority/staff").await.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &auth_cookie, "/api/authority/acts").await.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &auth_cookie, "/api/authority/status").await.status(), StatusCode::OK);
    for path in [
        "/api/users",
        "/api/classrooms",
        "/api/dashboard?periodo=1",
        "/api/backups",
        "/api/config",
        "/api/audit",
        "/api/reports/history",
        "/api/students/1",
    ] {
        let r = get_auth(&client, &base, &auth_cookie, path).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "autoridad no debe acceder a {path}");
    }
    let lock_auth = post_empty(&client, &base, &auth_cookie, "/api/auth/lock").await;
    assert_eq!(lock_auth.status(), StatusCode::FORBIDDEN);

    // El director no ve a la autoridad en la lista de usuarios ni accede a sus actos.
    let dir_login = login(&client, &base, "director", "DirectorUnlock2026!").await;
    assert_eq!(dir_login.status(), StatusCode::OK);
    let dir_cookie = session_cookie(&dir_login);
    let users: Value = get_auth(&client, &base, &dir_cookie, "/api/users").await.json().await.unwrap();
    let users_arr = users.as_array().unwrap();
    assert!(users_arr.iter().all(|u| u["rol"] != "autoridad"));
    assert!(users_arr.iter().any(|u| u["username"] == "docente" && u["activo"] == true && u["rol"] == "docente"));
    let director_acts = get_auth(&client, &base, &dir_cookie, "/api/authority/acts").await;
    assert_eq!(director_acts.status(), StatusCode::FORBIDDEN);

    // Bloqueo manual por docente y desbloqueo por subdirección.
    let lock_doc = post_empty(&client, &base, &doc_cookie, "/api/auth/lock").await;
    assert_eq!(lock_doc.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &auth_cookie, "/api/auth/me").await.status(), StatusCode::LOCKED);
    let sub_login = login(&client, &base, "subdir", "SubdirectorUnlock2026!").await;
    assert_eq!(sub_login.status(), StatusCode::OK);
    let sub_cookie = session_cookie(&sub_login);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(false));

    // Subdirección: apoyo académico sin administración, cierre ni exportación.
    assert_eq!(get_auth(&client, &base, &sub_cookie, "/api/classrooms").await.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &sub_cookie, "/api/dashboard?periodo=1").await.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &sub_cookie, "/api/teachers").await.status(), StatusCode::OK);
    for path in [
        "/api/users",
        "/api/audit",
        "/api/config",
        "/api/backups",
        "/api/cycle/close/preview",
        "/api/authority/staff",
        "/api/authority/acts",
    ] {
        let r = get_auth(&client, &base, &sub_cookie, path).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "subdirector no debe acceder a {path}");
    }
    let exp = post_json(&client, &base, &sub_cookie, "/api/export/database", json!({})).await;
    assert_eq!(exp.status(), StatusCode::FORBIDDEN);
    let acc = post_json(
        &client,
        &base,
        &sub_cookie,
        "/api/authority/sign-requests/authority",
        json!({"accion": "crear", "username": "nadie", "nombre": "Nadie", "cargo": "Nadie"}),
    )
    .await;
    assert_eq!(acc.status(), StatusCode::FORBIDDEN);
    let resc = post_json(
        &client,
        &base,
        &sub_cookie,
        "/api/authority/sign-requests/rescue",
        json!({"accion": "rescate", "username": "nadie", "nombre": "Nadie", "cargo": "Nadie"}),
    )
    .await;
    assert_eq!(resc.status(), StatusCode::FORBIDDEN);
    let usr = post_json(
        &client,
        &base,
        &sub_cookie,
        "/api/users",
        json!({"username": "nuevo", "nombre": "Nuevo Usuario", "rol": "docente"}),
    )
    .await;
    assert_eq!(usr.status(), StatusCode::FORBIDDEN);
    let lock_sub = post_empty(&client, &base, &sub_cookie, "/api/auth/lock").await;
    assert_eq!(lock_sub.status(), StatusCode::OK);
    let health: Value = client.get(format!("{base}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn firmas_por_sesion_rescate_recuperacion_y_promocion_de_subdireccion_api() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let temp_dir = director_temp_password(&outcome);
    let temp_doc = cred_temp(&outcome, "docente");
    let temp_sec = cred_temp(&outcome, "secretaria");
    let sub_pass = "SubdirectorApi2026!";
    let sec_pass = "SecretariaApi2026!";
    let setup_auth_code = outcome.response.authorities_created[0].activation_code.clone();
    let auth_id = get_user_by_username(&outcome.conn, "autoridad").unwrap().unwrap().id;
    let director_id = get_user_by_username(&outcome.conn, "director").unwrap().unwrap().id;

    let director = set_initial_password(&outcome, dir.path(), "director", &temp_dir, "DirectorApi2026!");
    let _docente = set_initial_password(&outcome, dir.path(), "docente", &temp_doc, "DocenteApi2026!");
    let sec = get_user_by_username(&outcome.conn, "secretaria").unwrap().unwrap();
    let _sec_updated = update_user(
        &outcome.conn,
        &director,
        sec.id,
        &UpdateUserRequest {
            nombre: sec.nombre.clone(),
            rol: "secretaria".into(),
            activo: true,
            valid_from: None,
            valid_until: None,
        },
    )
    .unwrap();
    let secretaria = set_initial_password(&outcome, dir.path(), "secretaria", &temp_sec, sec_pass);
    let created_sub = create_user(
        &outcome.conn,
        dir.path(),
        &director,
        &CreateUserRequest {
            username: "subdir".into(),
            nombre: "Subdirectora Sucesora".into(),
            rol: "subdirector".into(),
            valid_from: None,
            valid_until: None,
        },
        &outcome.dek,
    )
    .unwrap();
    let subdir = set_initial_password(&outcome, dir.path(), "subdir", &created_sub.temporary_password, sub_pass);
    drop(outcome);

    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();
    let dir_login = login(&client, &base, "director", "DirectorApi2026!").await;
    assert_eq!(dir_login.status(), StatusCode::OK);
    let old_dir_cookie = session_cookie(&dir_login);
    let doc_login = login(&client, &base, "docente", "DocenteApi2026!").await;
    assert_eq!(doc_login.status(), StatusCode::OK);
    let doc_cookie = session_cookie(&doc_login);
    let sec_login = login(&client, &base, "secretaria", sec_pass).await;
    assert_eq!(sec_login.status(), StatusCode::OK);
    let sec_cookie = session_cookie(&sec_login);
    let sub_login = login(&client, &base, "subdir", sub_pass).await;
    assert_eq!(sub_login.status(), StatusCode::OK);
    let sub_cookie = session_cookie(&sub_login);

    // Estado inicial: 0 autoridades activadas, 1 pendiente, 3 testigos activos y rescate disponible.
    let status: Value = get_auth(&client, &base, &old_dir_cookie, "/api/authority/status").await.json().await.unwrap();
    assert_eq!(status["activadas"], 0);
    assert_eq!(status["total"], 1);
    assert_eq!(status["testigos_activos"], 3);
    assert_eq!(status["puede_rescatar"], true);
    let cand = get_auth(&client, &base, &old_dir_cookie, "/api/authority/rescue/candidates").await;
    assert_eq!(cand.status(), StatusCode::OK);
    let cand_json: Value = cand.json().await.unwrap();
    assert_eq!(cand_json["puede_crear"], true);
    assert_eq!(cand_json["autoridades"][0]["username"], "autoridad");

    // Rescate local API: solicitud del director, firmas por sesión de dos testigos y ejecución.
    let rescue_req = post_json(
        &client,
        &base,
        &old_dir_cookie,
        "/api/authority/sign-requests/rescue",
        json!({
            "accion": "rescate",
            "user_id": auth_id,
            "motivo": "Código de activación extraviado antes de activar",
            "doc_ref": "OFICIO/RESC-1"
        }),
    )
    .await;
    assert_eq!(rescue_req.status(), StatusCode::OK);
    let rescue_json: Value = rescue_req.json().await.unwrap();
    let rescue_id = rescue_json["id"].as_i64().unwrap();
    assert_eq!(rescue_json["kind"], "rescue");
    assert_eq!(rescue_json["status"], "pendiente");
    // Un testigo (docente) firma con su sesión; el actor no puede firmar como testigo.
    let actor_sign = post_json(&client, &base, &old_dir_cookie, &format!("/api/authority/sign-requests/{rescue_id}/sign"), json!({"password": "DirectorApi2026!", "approve": true})).await;
    assert_eq!(actor_sign.status(), StatusCode::FORBIDDEN);
    let wrong_sign = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{rescue_id}/sign"), json!({"password": "Incorrecta2026!", "approve": true})).await;
    assert_eq!(wrong_sign.status(), StatusCode::BAD_REQUEST);
    let s1 = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{rescue_id}/sign"), json!({"password": "DocenteApi2026!", "approve": true})).await;
    assert_eq!(s1.status(), StatusCode::OK);
    let s1j: Value = s1.json().await.unwrap();
    assert_eq!(s1j["status"], "pendiente");
    assert_eq!(s1j["firmas_restantes"], 1);
    let s2 = post_json(&client, &base, &sec_cookie, &format!("/api/authority/sign-requests/{rescue_id}/sign"), json!({"password": sec_pass, "approve": true})).await;
    assert_eq!(s2.status(), StatusCode::OK);
    assert_eq!(s2.json::<Value>().await.unwrap()["status"], "firmada");
    // Solo el actor ejecuta; el testigo no puede ejecutar la solicitud del director.
    let nope = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{rescue_id}/execute"), json!({})).await;
    assert_eq!(nope.status(), StatusCode::FORBIDDEN);
    let exec = post_json(&client, &base, &old_dir_cookie, &format!("/api/authority/sign-requests/{rescue_id}/execute"), json!({})).await;
    assert_eq!(exec.status(), StatusCode::OK);
    let exec_json: Value = exec.json().await.unwrap();
    assert_eq!(exec_json["kind"], "authority");
    let rescue_code = exec_json["result"]["activation_code"].as_str().unwrap().to_string();
    assert!(rescue_code.starts_with("AMXA1."));
    assert_ne!(rescue_code, setup_auth_code);

    // El código viejo del setup quedó invalidado; el nuevo activa y entrega códigos de recuperación.
    let old_code_try = client
        .post(format!("{base}/api/authority/activate"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "autoridad", "code": setup_auth_code, "new_password": "AutoridadApi2026!"}))
        .send().await.unwrap();
    assert_eq!(old_code_try.status(), StatusCode::BAD_REQUEST);
    let act_res = client
        .post(format!("{base}/api/authority/activate"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "autoridad", "code": rescue_code, "new_password": "AutoridadApi2026!"}))
        .send().await.unwrap();
    assert_eq!(act_res.status(), StatusCode::OK);
    let act_json: Value = act_res.json().await.unwrap();
    let recovery_codes: Vec<String> = act_json["recovery_codes"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    assert_eq!(recovery_codes.len(), 5);
    assert!(recovery_codes[0].starts_with("AMXRC1."));
    let auth_login = login(&client, &base, "autoridad", "AutoridadApi2026!").await;
    assert_eq!(auth_login.status(), StatusCode::OK);
    let auth_cookie = session_cookie(&auth_login);
    // Un código de recuperación del setup ya no sirve tras el rescate (la cuenta ya estaba activada y se regeneró).
    let rescate_recovery = post_json(&client, &base, &auth_cookie, "/api/authority/recovery-codes", json!({"password": "AutoridadApi2026!"})).await;
    assert_eq!(rescate_recovery.status(), StatusCode::OK);
    assert_eq!(rescate_recovery.json::<Value>().await.unwrap()["recovery_codes"].as_array().unwrap().len(), 5);

    // Solicitud de acto de dirección: promover a subdirección con evidencia (sin contraseñas de testigos).
    let dir_req = post_json(
        &client,
        &base,
        &auth_cookie,
        "/api/authority/sign-requests/director",
        json!({
            "accion": "promover",
            "user_id": subdir.id,
            "motivo": "Promoción de subdirección",
            "doc_ref": "OFICIO/API-1",
            "doc_resguardo": "Archivo escolar, faja 2",
            "evidence_base64": tiny_png_data_url()
        }),
    )
    .await;
    assert_eq!(dir_req.status(), StatusCode::OK);
    let dir_json: Value = dir_req.json().await.unwrap();
    let req_id = dir_json["id"].as_i64().unwrap();
    assert_eq!(dir_json["kind"], "director");
    assert_eq!(dir_json["status"], "pendiente");
    assert_eq!(dir_json["target_user_id"], subdir.id);
    assert_eq!(dir_json["evidence_disponible"], true);

    // Bandeja de pendientes: docente y secretaría la ven; la persona designada no; director/autoridad no son testigos.
    let p_doc: Vec<Value> = get_auth(&client, &base, &doc_cookie, "/api/authority/sign-requests/pending").await.json().await.unwrap();
    assert!(p_doc.iter().any(|r| r["id"] == req_id));
    let p_sec: Vec<Value> = get_auth(&client, &base, &sec_cookie, "/api/authority/sign-requests/pending").await.json().await.unwrap();
    assert!(p_sec.iter().any(|r| r["id"] == req_id));
    let p_sub: Vec<Value> = get_auth(&client, &base, &sub_cookie, "/api/authority/sign-requests/pending").await.json().await.unwrap();
    assert!(p_sub.iter().all(|r| r["id"] != req_id));
    assert_eq!(get_auth(&client, &base, &old_dir_cookie, "/api/authority/sign-requests/pending").await.status(), StatusCode::FORBIDDEN);
    assert_eq!(get_auth(&client, &base, &auth_cookie, "/api/authority/sign-requests/pending").await.status(), StatusCode::FORBIDDEN);

    // Evidencia visible para testigo y actor, no para la persona designada.
    let ev_doc = get_auth(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{req_id}/evidence")).await;
    assert_eq!(ev_doc.status(), StatusCode::OK);
    let ev_doc_json: Value = ev_doc.json().await.unwrap();
    assert_eq!(ev_doc_json["mime"], "image/jpeg");
    assert_eq!(ev_doc_json["sha256"], dir_json["evidence_sha256"]);
    assert_eq!(get_auth(&client, &base, &auth_cookie, &format!("/api/authority/sign-requests/{req_id}/evidence")).await.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &sub_cookie, &format!("/api/authority/sign-requests/{req_id}/evidence")).await.status(), StatusCode::FORBIDDEN);

    // Firma desde la sesión: objetivo no puede firmar su acto; docente firma; duplicado rechazado; secretaría completa.
    let target_sign = post_json(&client, &base, &sub_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": sub_pass, "approve": true})).await;
    assert_eq!(target_sign.status(), StatusCode::FORBIDDEN);
    let auth_sign = post_json(&client, &base, &auth_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": "AutoridadApi2026!", "approve": true})).await;
    assert_eq!(auth_sign.status(), StatusCode::FORBIDDEN);
    let wrong_doc = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": "Incorrecta2026!", "approve": true})).await;
    assert_eq!(wrong_doc.status(), StatusCode::BAD_REQUEST);
    let d1 = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": "DocenteApi2026!", "approve": true})).await;
    assert_eq!(d1.status(), StatusCode::OK);
    let d1j: Value = d1.json().await.unwrap();
    assert_eq!(d1j["status"], "pendiente");
    assert_eq!(d1j["firmas_restantes"], 1);
    let dup = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": "DocenteApi2026!", "approve": true})).await;
    assert_eq!(dup.status(), StatusCode::BAD_REQUEST);
    let d2 = post_json(&client, &base, &sec_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": sec_pass, "approve": true})).await;
    assert_eq!(d2.status(), StatusCode::OK);
    assert_eq!(d2.json::<Value>().await.unwrap()["status"], "firmada");
    // Ya firmada: no se admiten más firmas ni ejecución por un testigo.
    let extra = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{req_id}/sign"), json!({"password": "DocenteApi2026!", "approve": true})).await;
    assert_eq!(extra.status(), StatusCode::BAD_REQUEST);
    let witness_exec = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{req_id}/execute"), json!({})).await;
    assert_eq!(witness_exec.status(), StatusCode::FORBIDDEN);

    // El actor ejecuta; se obtiene contraseña temporal una sola vez para la nueva dirección.
    let exec_dir = post_json(&client, &base, &auth_cookie, &format!("/api/authority/sign-requests/{req_id}/execute"), json!({})).await;
    assert_eq!(exec_dir.status(), StatusCode::OK);
    let exec_dir_json: Value = exec_dir.json().await.unwrap();
    assert_eq!(exec_dir_json["kind"], "director");
    assert_eq!(exec_dir_json["result"]["director_username"], "subdir");
    let new_dir_temp = exec_dir_json["result"]["temporary_password"].as_str().unwrap().to_string();
    assert_eq!(exec_dir_json["result"]["director_user_id"], subdir.id);
    // La sesión del director anterior quedó invalidada y su cuenta inhabilitada.
    assert_eq!(get_auth(&client, &base, &old_dir_cookie, "/api/auth/me").await.status(), StatusCode::UNAUTHORIZED);
    let old_dir_login = login(&client, &base, "director", "DirectorApi2026!").await;
    assert_eq!(old_dir_login.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_code(&old_dir_login.json().await.unwrap()), "account_disabled");

    // Nuevo director: contraseña temporal obligatoria y luego opera.
    let new_first = login(&client, &base, "subdir", &new_dir_temp).await;
    assert_eq!(new_first.status(), StatusCode::OK);
    let new_temp_cookie = session_cookie(&new_first);
    let before_change = get_auth(&client, &base, &new_temp_cookie, "/api/users").await;
    assert_eq!(before_change.status(), StatusCode::FORBIDDEN);
    assert_eq!(body_code(&before_change.json().await.unwrap()), "password_change_required");
    let changed = post_json(
        &client,
        &base,
        &new_temp_cookie,
        "/api/auth/change-password",
        json!({"current_password": new_dir_temp, "new_password": "DirectorSubApi2026!"}),
    )
    .await;
    assert_eq!(changed.status(), StatusCode::OK);
    let new_dir_cookie = session_cookie(&changed);
    let users: Value = get_auth(&client, &base, &new_dir_cookie, "/api/users").await.json().await.unwrap();
    let dirs = users.as_array().unwrap().iter().filter(|u| u["rol"] == "director").collect::<Vec<_>>();
    assert_eq!(dirs.iter().filter(|u| u["activo"] == true).count(), 1);
    assert!(dirs.iter().any(|u| u["username"] == "director" && u["activo"] == false));
    assert!(users.as_array().unwrap().iter().all(|u| u["rol"] != "autoridad"));

    // Historial: acta con testigos y evidencia; el director no lee actos de autoridad.
    let acts: Vec<Value> = get_auth(&client, &base, &auth_cookie, "/api/authority/acts").await.json().await.unwrap();
    let dir_act = acts.iter().find(|a| a["tipo"] == "asignar_director").unwrap();
    assert_eq!(dir_act["witness1"]["username"], "docente");
    assert_eq!(dir_act["witness2"]["username"], "secretaria");
    assert_eq!(dir_act["evidence_disponible"], true);
    let act_id = dir_act["id"].as_i64().unwrap();
    let act_ev = get_auth(&client, &base, &auth_cookie, &format!("/api/authority/acts/{act_id}/evidence")).await;
    assert_eq!(act_ev.status(), StatusCode::OK);
    assert_eq!(get_auth(&client, &base, &new_dir_cookie, "/api/authority/acts").await.status(), StatusCode::FORBIDDEN);
    let audit: Vec<Value> = get_auth(&client, &base, &new_dir_cookie, "/api/audit?limit=200").await.json().await.unwrap();
    assert!(audit.iter().any(|a| a["accion"] == "solicitud_acto_ejecutada"));
    assert!(audit.iter().any(|a| a["accion"] == "solicitud_evidencia_consultada" && a["username"] == "docente"));

    // Alta de segunda autoridad por solicitud firmada y activación con códigos de recuperación.
    let create_req = post_json(
        &client,
        &base,
        &auth_cookie,
        "/api/authority/sign-requests/authority",
        json!({"accion": "crear", "username": "autoridad2", "nombre": "Segunda Autoridad", "cargo": "Jefa de sector", "motivo": "Alta por API"}),
    )
    .await;
    assert_eq!(create_req.status(), StatusCode::OK);
    let create_json: Value = create_req.json().await.unwrap();
    let create_id = create_json["id"].as_i64().unwrap();
    let c1 = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{create_id}/sign"), json!({"password": "DocenteApi2026!", "approve": true})).await;
    assert_eq!(c1.status(), StatusCode::OK);
    let c2 = post_json(&client, &base, &sec_cookie, &format!("/api/authority/sign-requests/{create_id}/sign"), json!({"password": sec_pass, "approve": true})).await;
    assert_eq!(c2.status(), StatusCode::OK);
    let create_exec = post_json(&client, &base, &auth_cookie, &format!("/api/authority/sign-requests/{create_id}/execute"), json!({})).await;
    assert_eq!(create_exec.status(), StatusCode::OK);
    let create_exec_json: Value = create_exec.json().await.unwrap();
    assert_eq!(create_exec_json["kind"], "authority");
    let code2 = create_exec_json["result"]["activation_code"].as_str().unwrap().to_string();
    assert!(code2.starts_with("AMXA1."));
    let act2 = client
        .post(format!("{base}/api/authority/activate"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "autoridad2", "code": code2, "new_password": "Autoridad2Api2026!"}))
        .send().await.unwrap();
    assert_eq!(act2.status(), StatusCode::OK);
    let act2_json: Value = act2.json().await.unwrap();
    let codes2: Vec<String> = act2_json["recovery_codes"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    assert_eq!(codes2.len(), 5);
    // Recuperación de contraseña con un código de un solo uso y lote nuevo.
    let rec2 = client
        .post(format!("{base}/api/authority/recover"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "autoridad2", "recovery_code": codes2[0], "new_password": "Autoridad2Recuperada2026!"}))
        .send().await.unwrap();
    assert_eq!(rec2.status(), StatusCode::OK);
    let rec2_json: Value = rec2.json().await.unwrap();
    assert_eq!(rec2_json["recovery_codes"].as_array().unwrap().len(), 5);
    let old_auth2_login = login(&client, &base, "autoridad2", "Autoridad2Api2026!").await;
    assert_eq!(old_auth2_login.status(), StatusCode::UNAUTHORIZED);
    let auth2_login = login(&client, &base, "autoridad2", "Autoridad2Recuperada2026!").await;
    assert_eq!(auth2_login.status(), StatusCode::OK);
    let auth2_cookie = session_cookie(&auth2_login);
    // El código usado ya no sirve.
    let rec2_reuse = client
        .post(format!("{base}/api/authority/recover"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "autoridad2", "recovery_code": codes2[0], "new_password": "OtraAutoridad2Clave2026!"}))
        .send().await.unwrap();
    assert_eq!(rec2_reuse.status(), StatusCode::BAD_REQUEST);

    // Rechazo y cancelación de solicitudes.
    let rej_req = post_json(
        &client,
        &base,
        &auth2_cookie,
        "/api/authority/sign-requests/authority",
        json!({"accion": "crear", "username": "autoridad3", "nombre": "Tercera Autoridad", "cargo": "Supervisora", "motivo": "Prueba de rechazo"}),
    )
    .await;
    assert_eq!(rej_req.status(), StatusCode::OK);
    let rej_id = rej_req.json::<Value>().await.unwrap()["id"].as_i64().unwrap();
    let r1 = post_json(&client, &base, &doc_cookie, &format!("/api/authority/sign-requests/{rej_id}/sign"), json!({"password": "DocenteApi2026!", "approve": true})).await;
    assert_eq!(r1.status(), StatusCode::OK);
    let rej = post_json(&client, &base, &sec_cookie, &format!("/api/authority/sign-requests/{rej_id}/sign"), json!({"password": sec_pass, "approve": false, "reason": "No procede por ahora"})).await;
    assert_eq!(rej.status(), StatusCode::OK);
    assert_eq!(rej.json::<Value>().await.unwrap()["status"], "rechazada");
    let rej_exec = post_json(&client, &base, &auth2_cookie, &format!("/api/authority/sign-requests/{rej_id}/execute"), json!({})).await;
    assert_eq!(rej_exec.status(), StatusCode::BAD_REQUEST);
    let mine: Vec<Value> = get_auth(&client, &base, &auth2_cookie, "/api/authority/sign-requests/mine").await.json().await.unwrap();
    let rej_row = mine.iter().find(|r| r["id"] == rej_id).unwrap();
    assert_eq!(rej_row["status"], "rechazada");
    assert!(rej_row["error_message"].as_str().unwrap().contains("No procede"));

    let staff: Vec<Value> = get_auth(&client, &base, &auth_cookie, "/api/authority/staff").await.json().await.unwrap();
    let auth2_id = staff.iter().find(|s| s["username"] == "autoridad2").unwrap()["id"].as_i64().unwrap();
    let cancel_req = post_json(
        &client,
        &base,
        &auth_cookie,
        "/api/authority/sign-requests/authority",
        json!({"accion": "cesar", "user_id": auth2_id, "motivo": "Prueba de cancelación"}),
    )
    .await;
    assert_eq!(cancel_req.status(), StatusCode::OK);
    let cancel_id = cancel_req.json::<Value>().await.unwrap()["id"].as_i64().unwrap();
    let cancel = post_json(&client, &base, &auth_cookie, &format!("/api/authority/sign-requests/{cancel_id}/cancel"), json!({})).await;
    assert_eq!(cancel.status(), StatusCode::OK);
    let cancel_exec = post_json(&client, &base, &auth_cookie, &format!("/api/authority/sign-requests/{cancel_id}/execute"), json!({})).await;
    assert_eq!(cancel_exec.status(), StatusCode::BAD_REQUEST);

    // Con dos autoridades activadas, el rescate local queda bloqueado.
    let status2: Value = get_auth(&client, &base, &new_dir_cookie, "/api/authority/status").await.json().await.unwrap();
    assert_eq!(status2["activadas"], 2);
    assert_eq!(status2["puede_rescatar"], false);
    assert_eq!(get_auth(&client, &base, &new_dir_cookie, "/api/authority/rescue/candidates").await.status(), StatusCode::FORBIDDEN);
    let blocked_rescue = post_json(
        &client,
        &base,
        &new_dir_cookie,
        "/api/authority/sign-requests/rescue",
        json!({"accion": "rescate", "user_id": auth_id, "motivo": "No debe proceder"}),
    )
    .await;
    assert_eq!(blocked_rescue.status(), StatusCode::FORBIDDEN);

    server.shutdown();
}


#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn coberturas_temporales_api_y_conversion_permanente() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let temp_dir = director_temp_password(&outcome);
    let temp_doc = cred_temp(&outcome, "docente");
    let director = set_initial_password(&outcome, dir.path(), "director", &temp_dir, "DirectorCobApi2026!");
    let docente1 = set_initial_password(&outcome, dir.path(), "docente", &temp_doc, "DocenteUnoApi2026!");
    let created_doc2 = create_user(
        &outcome.conn,
        dir.path(),
        &director,
        &CreateUserRequest {
            username: "docente2".into(),
            nombre: "Maestro de Otro Plantel".into(),
            rol: "docente".into(),
            valid_from: None,
            valid_until: None,
        },
        &outcome.dek,
    )
    .unwrap();
    let docente2 = set_initial_password(&outcome, dir.path(), "docente2", &created_doc2.temporary_password, "DocenteDosApi2026!");
    let secretaria_id = get_user_by_username(&outcome.conn, "secretaria").unwrap().unwrap().id;
    let doc1_id = docente1.id;
    let doc2_id = docente2.id;
    drop(outcome);

    let (mut server, base, _port) = start_server(dir.path()).await;
    let client = reqwest::Client::new();
    let dir_login = login(&client, &base, "director", "DirectorCobApi2026!").await;
    assert_eq!(dir_login.status(), StatusCode::OK);
    let dir_cookie = session_cookie(&dir_login);
    let d1_login = login(&client, &base, "docente", "DocenteUnoApi2026!").await;
    assert_eq!(d1_login.status(), StatusCode::OK);
    let d1_cookie = session_cookie(&d1_login);
    let d2_login = login(&client, &base, "docente2", "DocenteDosApi2026!").await;
    assert_eq!(d2_login.status(), StatusCode::OK);
    let d2_cookie = session_cookie(&d2_login);

    // Director crea grupo con docente oficial.
    let cls_res = post_json(
        &client,
        &base,
        &dir_cookie,
        "/api/classrooms",
        json!({"nombre": "5° A", "nivel": "primaria", "grado": 5, "teacher_id": doc1_id, "talleres": [], "capacidad": 30, "activo": true}),
    )
    .await;
    assert_eq!(cls_res.status(), StatusCode::OK);
    let cls: Value = cls_res.json().await.unwrap();
    let cid = cls["id"].as_i64().unwrap();
    // Un docente sin asignación no ve el grupo todavía.
    let d2_list: Value = get_auth(&client, &base, &d2_cookie, "/api/classrooms").await.json().await.unwrap();
    assert!(d2_list.as_array().unwrap().is_empty());
    assert_eq!(get_auth(&client, &base, &d2_cookie, &format!("/api/classrooms/{cid}/students")).await.status(), StatusCode::FORBIDDEN);

    let today = chrono::Local::now().date_naive();
    let start = today.format("%Y-%m-%d").to_string();
    let end = (today + chrono::Duration::days(3)).format("%Y-%m-%d").to_string();

    // La secretaría no puede ser sustituta; un docente no puede crear coberturas.
    let bad_role = post_json(&client, &base, &dir_cookie, &format!("/api/classrooms/{cid}/coverages"), json!({"substitute_user_id": secretaria_id, "start_date": start, "end_date": end})).await;
    assert_eq!(bad_role.status(), StatusCode::BAD_REQUEST);
    let doc_create = post_json(&client, &base, &d1_cookie, &format!("/api/classrooms/{cid}/coverages"), json!({"substitute_user_id": doc2_id, "start_date": start, "end_date": end})).await;
    assert_eq!(doc_create.status(), StatusCode::FORBIDDEN);

    // Cobertura temporal para maestro de otro plantel (cuenta docente sin grupos).
    let cov_res = post_json(&client, &base, &dir_cookie, &format!("/api/classrooms/{cid}/coverages"), json!({"substitute_user_id": doc2_id, "start_date": start, "end_date": end, "motivo": "Incapacidad"})).await;
    assert_eq!(cov_res.status(), StatusCode::OK);
    let cov: Value = cov_res.json().await.unwrap();
    let cov_id = cov["id"].as_i64().unwrap();
    assert_eq!(cov["estado"], "activa");
    let d2_list: Value = get_auth(&client, &base, &d2_cookie, "/api/classrooms").await.json().await.unwrap();
    assert_eq!(d2_list.as_array().unwrap().len(), 1);
    assert_eq!(d2_list[0]["teacher_id"], doc1_id);
    assert_eq!(d2_list[0]["coverage_substitute_id"], doc2_id);
    assert_eq!(get_auth(&client, &base, &d2_cookie, &format!("/api/classrooms/{cid}/students")).await.status(), StatusCode::OK);
    let d1_list: Value = get_auth(&client, &base, &d1_cookie, "/api/classrooms").await.json().await.unwrap();
    assert_eq!(d1_list.as_array().unwrap().len(), 1);
    assert_eq!(d1_list[0]["teacher_id"], doc1_id);

    // Solapamiento rechazado; finalización por director quita acceso al sustituto.
    let overlap = post_json(&client, &base, &dir_cookie, &format!("/api/classrooms/{cid}/coverages"), json!({"substitute_user_id": doc2_id, "start_date": start, "end_date": end})).await;
    assert_eq!(overlap.status(), StatusCode::CONFLICT);
    let end_res = post_json(&client, &base, &dir_cookie, &format!("/api/coverages/{cov_id}/end"), json!({"motivo": "Reincorporación"})).await;
    assert_eq!(end_res.status(), StatusCode::OK);
    assert_eq!(end_res.json::<Value>().await.unwrap()["estado"], "finalizada");
    let d2_list: Value = get_auth(&client, &base, &d2_cookie, "/api/classrooms").await.json().await.unwrap();
    assert!(d2_list.as_array().unwrap().is_empty());
    assert_eq!(get_auth(&client, &base, &d2_cookie, &format!("/api/classrooms/{cid}/students")).await.status(), StatusCode::FORBIDDEN);

    // Nueva cobertura y conversión en permanente; el docente oficial cambia.
    let cov2_res = post_json(&client, &base, &dir_cookie, &format!("/api/classrooms/{cid}/coverages"), json!({"substitute_user_id": doc2_id, "start_date": start, "end_date": serde_json::Value::Null, "motivo": "Cobertura que se vuelve permanente"})).await;
    assert_eq!(cov2_res.status(), StatusCode::OK);
    let cov2_id = cov2_res.json::<Value>().await.unwrap()["id"].as_i64().unwrap();
    let perm = post_json(&client, &base, &dir_cookie, &format!("/api/coverages/{cov2_id}/permanent"), json!({})).await;
    assert_eq!(perm.status(), StatusCode::OK);
    let perm_json: Value = perm.json().await.unwrap();
    assert_eq!(perm_json["coverage"]["estado"], "convertida");
    assert_eq!(perm_json["classroom"]["teacher_id"], doc2_id);
    let d2_list: Value = get_auth(&client, &base, &d2_cookie, "/api/classrooms").await.json().await.unwrap();
    assert_eq!(d2_list[0]["teacher_id"], doc2_id);
    assert!(d2_list[0]["coverage_id"].is_null());
    let d1_list: Value = get_auth(&client, &base, &d1_cookie, "/api/classrooms").await.json().await.unwrap();
    assert!(d1_list.as_array().unwrap().is_empty());
    assert_eq!(get_auth(&client, &base, &d1_cookie, &format!("/api/classrooms/{cid}/students")).await.status(), StatusCode::FORBIDDEN);
    assert_eq!(get_auth(&client, &base, &d2_cookie, &format!("/api/classrooms/{cid}/students")).await.status(), StatusCode::OK);
    let hist: Vec<Value> = get_auth(&client, &base, &d2_cookie, &format!("/api/classrooms/{cid}/coverages")).await.json().await.unwrap();
    assert_eq!(hist.len(), 2);
    assert!(hist.iter().any(|r| r["estado"] == "convertida" && r["converted_permanent"] == true));
    let audit: Vec<Value> = get_auth(&client, &base, &dir_cookie, "/api/audit?limit=200").await.json().await.unwrap();
    assert!(audit.iter().any(|a| a["accion"] == "cobertura_creada"));
    assert!(audit.iter().any(|a| a["accion"] == "cobertura_permanente"));

    server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn desbloqueo_remoto_por_login_en_red_local() {
    let dir = tempfile::tempdir().unwrap();
    let outcome = setup(dir.path(), None);
    let temp_dir = director_temp_password(&outcome);
    let temp_doc = cred_temp(&outcome, "docente");
    set_initial_password(&outcome, dir.path(), "director", &temp_dir, "DirectorRemoto2026!");
    set_initial_password(&outcome, dir.path(), "docente", &temp_doc, "DocenteRemoto2026!");
    drop(outcome);

    let local_port = free_port();
    let lan_port = free_port();
    let mut opts = ServerOptions::new(dir.path().to_path_buf());
    opts.local_port = local_port;
    opts.lan_port = lan_port;
    opts.enable_lan = true;
    let mut server = spawn_server(opts).await.unwrap();
    let local = format!("http://127.0.0.1:{local_port}");
    let client = reqwest::Client::new();
    let health: Value = client.get(format!("{local}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(true));

    let Some(lan_url) = server.lan_url.clone() else {
        eprintln!("Sin interfaz IPv4 no local; se omite la prueba de desbloqueo remoto.");
        server.shutdown();
        return;
    };
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;

    // Un docente inicia sesión desde un cliente remoto por HTTPS y desbloquea la base.
    // El cliente confía únicamente en la CA local de AulaMX (sin desactivar TLS).
    let ca_pem = server.ca_pem.clone().expect("CA local de AulaMX");
    let ca = reqwest::Certificate::from_pem(ca_pem.as_bytes()).unwrap();
    let remote = reqwest::Client::builder()
        .add_root_certificate(ca)
        .build()
        .unwrap();
    let res = remote
        .post(format!("{lan_url}/api/auth/login"))
        .header("X-Requested-With", "AulaMX")
        .json(&json!({"username": "docente", "password": "DocenteRemoto2026!"}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let set_cookie = res.headers().get("set-cookie").unwrap().to_str().unwrap().to_string();
    assert!(set_cookie.contains("Secure"), "cookie LAN debe llevar Secure: {set_cookie}");
    let health: Value = client.get(format!("{local}/api/health")).send().await.unwrap().json().await.unwrap();
    assert_eq!(health["locked"], Value::Bool(false), "el login remoto debe desbloquear la base local");

    // El desbloqueo remoto queda auditado con su origen.
    let dir_login = login(&client, &local, "director", "DirectorRemoto2026!").await;
    assert_eq!(dir_login.status(), StatusCode::OK);
    let dir_cookie = session_cookie(&dir_login);
    let audit: Vec<Value> = get_auth(&client, &local, &dir_cookie, "/api/audit?limit=50").await.json().await.unwrap();
    assert!(
        audit.iter().any(|a| a["accion"] == "base_desbloqueada" && a["detalle"].as_str().unwrap_or("").contains("red local")),
        "debe registrarse el desbloqueo remoto en auditoría"
    );

    server.shutdown();
}
