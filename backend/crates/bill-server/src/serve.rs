use std::io::{self, Write};
use std::net::SocketAddr;

use tokio::net::TcpListener;
use tokio::signal;

use crate::{app_with_state, generate_api_token, AppState, BIND_HOST};

/// Options for the loopback HTTP server.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub port: u16,
}

/// Bind strictly to `127.0.0.1`. Port `0` asks the OS for an ephemeral port.
pub async fn bind_loopback(port: u16) -> io::Result<TcpListener> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    debug_assert_eq!(addr.ip().to_string(), BIND_HOST);
    TcpListener::bind(addr).await
}

/// Serve until SIGINT/SIGTERM, then drop every session so sensitive buffers zeroize.
pub async fn run_until_shutdown(options: ServeOptions) -> io::Result<SocketAddr> {
    let listener = bind_loopback(options.port).await?;
    serve_listener(listener).await
}

/// Serve an already-bound loopback listener until shutdown.
pub async fn serve_listener(listener: TcpListener) -> io::Result<SocketAddr> {
    let local_addr = listener.local_addr()?;
    if local_addr.ip().to_string() != BIND_HOST {
        return Err(io::Error::other(
            "bill-server must bind strictly to 127.0.0.1",
        ));
    }

    let token = generate_api_token();
    let state = AppState::with_bind_port(token, local_addr.port());
    let shutdown_state = state.clone();

    println!("http://{}:{}", BIND_HOST, local_addr.port());
    let _ = io::stdout().flush();

    axum::serve(listener, app_with_state(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    shutdown_state.shutdown_and_zeroize().await;
    Ok(local_addr)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("install Ctrl+C handler for bill-server shutdown");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler for bill-server shutdown")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}
