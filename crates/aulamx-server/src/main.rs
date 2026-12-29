// SPDX-License-Identifier: GPL-3.0-or-later
use std::env;
use std::path::PathBuf;

use aulamx_server::{spawn_server, ServerOptions};

/// Espera Ctrl+C o SIGTERM (systemd) para cerrar el servidor ordenadamente.
async fn wait_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,aulamx_server=info".into()))
        .init();

    let mut data_dir = env::var_os("AULAMX_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let base = env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local/share"));
            base.join("aulamx")
        });
    let mut local_port: u16 = 47821;
    let mut lan_port: u16 = 47822;
    let mut enable_lan = true;
    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--data-dir" => data_dir = PathBuf::from(args.next().unwrap_or_default()),
            "--local-port" => local_port = args.next().and_then(|s| s.parse().ok()).unwrap_or(local_port),
            "--lan-port" => lan_port = args.next().and_then(|s| s.parse().ok()).unwrap_or(lan_port),
            "--no-lan" => enable_lan = false,
            "--help" | "-h" => {
                println!("AulaMX server\n  --data-dir DIR\n  --local-port N (47821)\n  --lan-port N (47822)\n  --no-lan");
                return Ok(());
            }
            _ => {}
        }
    }
    let mut opts = ServerOptions::new(data_dir.clone());
    opts.local_port = local_port;
    opts.lan_port = lan_port;
    opts.enable_lan = enable_lan;
    let running = spawn_server(opts).await?;
    println!("AulaMX disponible en {}", running.local_url);
    if let Some(url) = &running.lan_url {
        println!("Red local (HTTPS): {url}");
        if let Some(fp) = &running.ca_fingerprint {
            println!("Huella SHA-256 del certificado: {fp}");
        }
    }
    println!("Datos en: {}", data_dir.display());
    println!("Presiona Ctrl+C para detener.");
    wait_shutdown_signal().await;
    let mut running = running;
    running.shutdown();
    Ok(())
}
