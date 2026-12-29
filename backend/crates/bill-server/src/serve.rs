use std::io::{self, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use tokio::net::TcpListener;
use tokio::signal;

use crate::{app_with_state, generate_api_token, AppState, BIND_HOST};

/// Options for the HTTP server.
#[derive(Debug, Clone)]
pub struct ServeOptions {
    /// Bind IP. Defaults to `127.0.0.1`.
    pub bind: IpAddr,
    pub port: u16,
    /// When true, Host/Origin may use any TCP port on `127.0.0.1` or `localhost`.
    pub allow_any_loopback_port: bool,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: crate::BIND_PORT,
            allow_any_loopback_port: false,
        }
    }
}

/// Bind strictly to `127.0.0.1`. Port `0` asks the OS for an ephemeral port.
pub async fn bind_loopback(port: u16) -> io::Result<TcpListener> {
    bind_addr(IpAddr::V4(Ipv4Addr::LOCALHOST), port).await
}

/// Bind a TCP listener to `ip:port`. Port `0` asks the OS for an ephemeral port.
pub async fn bind_addr(ip: IpAddr, port: u16) -> io::Result<TcpListener> {
    let addr = SocketAddr::from((ip, port));
    if ip == IpAddr::V4(Ipv4Addr::LOCALHOST) {
        debug_assert_eq!(addr.ip().to_string(), BIND_HOST);
    }
    TcpListener::bind(addr).await
}

/// Serve until SIGINT/SIGTERM, then drop every session so sensitive buffers zeroize.
pub async fn run_until_shutdown(options: ServeOptions) -> io::Result<SocketAddr> {
    if options.bind.to_string() == BIND_HOST && !options.allow_any_loopback_port {
        let listener = bind_loopback(options.port).await?;
        return serve_listener(listener).await;
    }
    let listener = bind_addr(options.bind, options.port).await?;
    serve_listener_with_options(listener, options).await
}

/// Serve an already-bound loopback listener until shutdown.
pub async fn serve_listener(listener: TcpListener) -> io::Result<SocketAddr> {
    let local_addr = listener.local_addr()?;
    if local_addr.ip().to_string() != BIND_HOST {
        return Err(io::Error::other(
            "bill-server must bind strictly to 127.0.0.1",
        ));
    }

    serve_listener_with_options(
        listener,
        ServeOptions {
            bind: local_addr.ip(),
            port: local_addr.port(),
            allow_any_loopback_port: false,
        },
    )
    .await
}

/// Serve an already-bound listener until shutdown, honoring `ServeOptions`.
pub async fn serve_listener_with_options(
    listener: TcpListener,
    options: ServeOptions,
) -> io::Result<SocketAddr> {
    let local_addr = listener.local_addr()?;

    let token = generate_api_token();
    let mut state = AppState::with_bind_port(token, local_addr.port());
    state.allow_any_loopback_port = options.allow_any_loopback_port;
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
