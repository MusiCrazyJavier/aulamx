// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use aulamx_server::{spawn_server, RunningServer, ServerOptions};
use tauri::webview::{DownloadEvent, PermissionKind, PermissionResponse};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

struct ServerGuard {
    _server: Mutex<Option<RunningServer>>,
}

fn unique_download_path(dir: &Path, file_name: &str) -> PathBuf {
    let mut sanitized: String = file_name
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\' && *c != ':' && *c != '"' && *c != '<' && *c != '>' && *c != '|' && *c != '?' && *c != '*')
        .take(160)
        .collect();
    sanitized = sanitized.trim().trim_matches('.').trim().to_string();
    let upper_stem = sanitized
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let windows_reserved = matches!(upper_stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper_stem.len() == 4
            && (upper_stem.starts_with("COM") || upper_stem.starts_with("LPT"))
            && upper_stem.as_bytes()[3].is_ascii_digit());
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        sanitized = "aulamx-descarga".to_string();
    } else if windows_reserved {
        sanitized = format!("aulamx-{sanitized}");
    }
    let candidate = dir.join(&sanitized);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(&sanitized);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("aulamx-descarga");
    let ext = path.extension().and_then(|s| s.to_str());
    for i in 2..10_000 {
        let name = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
    }
    candidate
}

/// Solo se permite navegar dentro de la app local (o recursos blob/data
/// heredados); cualquier otro destino se bloquea en la ventana Tauri.
fn allowed_navigation(target: &tauri::Url, app_url: &tauri::Url) -> bool {
    match target.scheme() {
        "http" => {
            target.host_str() == Some("127.0.0.1")
                && target.port_or_known_default() == app_url.port_or_known_default()
        }
        "blob" | "data" | "about" => true,
        _ => false,
    }
}


/// defecto en los ajustes del WebView. Se habilita explícitamente; el permiso lo
/// sigue controlando el manejador `on_permission_request` de Tauri.
#[cfg(target_os = "linux")]
fn enable_linux_media_capture<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>) {
    use webkit2gtk::{SettingsExt, WebView, WebViewExt};
    let _ = window.with_webview(|platform_webview| {
        let webview: WebView = platform_webview.inner();
        if let Some(settings) = webview.settings() {
            settings.set_enable_media_stream(true);
        }
    });
}

/// Comprueba si ya hay un servidor AulaMX escuchando en el puerto local
/// (por ejemplo, el servicio systemd instalado por el paquete .deb). Si es así,
/// la app de escritorio se conecta a él en lugar de abrir una segunda instancia
/// con otro directorio de datos.
fn existing_local_aulamx(port: u16) -> bool {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(350)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(350)));
    let req = format!("GET /api/health HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 1024];
    let mut total = 0usize;
    while total < buf.len() {
        match stream.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&buf[..total]);
    text.starts_with("HTTP/1.") && text.contains("\"needs_setup\"") && text.contains("\"locked\"")
}

#[cfg(not(target_os = "linux"))]
fn enable_linux_media_capture<R: tauri::Runtime>(_window: &tauri::WebviewWindow<R>) {}

pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,aulamx_server=info".into()))
        .try_init();

    tauri::Builder::default()
        // La única aplicación local que pide cámara es AulaMX; el micrófono y otras
        // capacidades siguen el comportamiento predeterminado del sistema. La
        // navegación de la ventana está restringida al servidor local, por lo que
        // no se consulta la URL dentro de este callback (evita bloquear el hilo UI).
        .on_permission_request(|_webview, kind| match kind {
            PermissionKind::Camera => PermissionResponse::Allow,
            _ => PermissionResponse::Default,
        })
        .setup(|app| {
            let data_dir = app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("aulamx-data"));
            fs::create_dir_all(&data_dir).ok();
            let downloads_dir = app
                .path()
                .download_dir()
                .unwrap_or_else(|_| data_dir.clone())
                .join("AulaMX");

            // Si el servicio del sistema ya está activo (paquete .deb con
            // systemd), reutilizarlo. Si no, arrancar el servidor embebido como
            // hasta ahora para desarrollo y ejecución independiente.
            let local_port: u16 = 47821;
            let (server_url, running) = if existing_local_aulamx(local_port) {
                (format!("http://127.0.0.1:{local_port}"), None)
            } else {
                let mut opts = ServerOptions::new(data_dir.clone());
                opts.local_port = local_port;
                opts.lan_port = 47822;
                opts.enable_lan = true;
                opts.app_version = app.package_info().version.to_string();
                // Puerto alterno si el predeterminado está ocupado (por ejemplo, otra instancia).
                let running = match tauri::async_runtime::block_on(spawn_server(opts.clone())) {
                    Ok(r) => r,
                    Err(_) => {
                        let mut alt = opts;
                        alt.local_port = 47831;
                        alt.lan_port = 47832;
                        tauri::async_runtime::block_on(spawn_server(alt))?
                    }
                };
                (running.local_url.clone(), Some(running))
            };
            let url: tauri::Url = server_url.parse()?;
            let app_url = url.clone();
            let dl_dir = downloads_dir.clone();
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("AulaMX · Control escolar offline")
                .inner_size(1440.0, 930.0)
                .min_inner_size(1024.0, 680.0)
                .center()
                .resizable(true)
                .on_navigation(move |target| allowed_navigation(target, &app_url))
                .on_download(move |_webview, event| match event {
                    DownloadEvent::Requested { destination, .. } => {
                        let _ = fs::create_dir_all(&dl_dir);
                        let name = destination
                            .file_name()
                            .and_then(|n| n.to_str())
                            .filter(|n| !n.is_empty() && *n != "download" && *n != "Unknown")
                            .unwrap_or("aulamx-descarga");
                        *destination = unique_download_path(&dl_dir, name);
                        true
                    }
                    _ => true,
                })
                .build()?;
            enable_linux_media_capture(&window);
            let _ = window.set_focus();
            app.manage(ServerGuard { _server: Mutex::new(running) });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar AulaMX");
}
