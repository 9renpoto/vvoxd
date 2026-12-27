use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;
use vvoxd::api::{AppState, build_router};
use vvoxd::config::Config;
use vvoxd::queue::SynthesisQueue;
use vvoxd::voicevox::VoicevoxClient;

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}

#[tokio::main]
async fn main() -> ExitCode {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .init();

    let config = match Config::from_env() {
        Ok(cfg) => Arc::new(cfg),
        Err(err) => {
            tracing::error!(error = %err, "configuration error");
            return ExitCode::FAILURE;
        }
    };

    let voicevox = match VoicevoxClient::new(
        &config.voicevox_url,
        Duration::from_millis(config.voicevox_timeout_ms),
        config.max_retries,
        Duration::from_millis(config.retry_delay_ms),
    ) {
        Ok(client) => Arc::new(client),
        Err(err) => {
            tracing::error!(error = %err, "failed to initialize VOICEVOX client");
            return ExitCode::FAILURE;
        }
    };

    let queue = Arc::new(SynthesisQueue::new(config.max_queue_depth));
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(err) => {
            tracing::error!(addr = %addr, error = %err, "failed to bind TCP listener");
            return ExitCode::FAILURE;
        }
    };

    tracing::info!(
        version = vvoxd::VERSION,
        addr = %addr,
        voicevox_url = %config.voicevox_url,
        "vvoxd listening"
    );

    let router = build_router(AppState {
        config,
        voicevox,
        queue,
    });

    if let Err(err) = axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        tracing::error!(error = %err, "HTTP server error");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}
