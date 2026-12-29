use std::net::{IpAddr, Ipv4Addr};
use std::process::Command;

use bill_server::{
    bind_listener, parse_allowed_host, serve_listener, serve_listener_with_options,
    spa_assets_embedded, ServeOptions, BIND_HOST,
};
use clap::Parser;

/// Local BillBridge workbench. Binds only to 127.0.0.1 unless `--bind` is set, and keeps every session in RAM.
#[derive(Debug, Parser)]
#[command(name = "bill-cli", about = "Start the local BillBridge workbench")]
struct Args {
    /// TCP port. `0` asks the OS for an ephemeral port.
    #[arg(long, default_value_t = 0)]
    port: u16,

    /// Bind address. Defaults to 127.0.0.1. Use 0.0.0.0 only inside a container or k3s Pod.
    #[arg(long, default_value_t = IpAddr::V4(Ipv4Addr::LOCALHOST))]
    bind: IpAddr,

    /// Do not open a browser window (headless / CI).
    #[arg(long)]
    no_open: bool,

    /// Allow any TCP port on loopback Host/Origin headers (SSH tunnels with a remapped local port).
    #[arg(long)]
    allow_any_loopback_port: bool,

    /// Extra Host/Origin name allowed besides loopback. Repeatable. Hostname or IPv4, no scheme.
    #[arg(
        long = "allowed-host",
        value_name = "HOST",
        value_parser = parse_allowed_host
    )]
    allowed_host: Vec<String>,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    if !spa_assets_embedded() {
        eprintln!(
            "warning: frontend/dist was missing at compile time; rebuild after `npm run build` to embed the SPA"
        );
    }

    let listener = match bind_listener(args.bind, args.port).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("failed to bind {}:{}: {err}", args.bind, args.port);
            std::process::exit(1);
        }
    };
    let local_addr = match listener.local_addr() {
        Ok(addr) => addr,
        Err(err) => {
            eprintln!("failed to read bound address: {err}");
            std::process::exit(1);
        }
    };

    let url = format!("http://{BIND_HOST}:{}", local_addr.port());
    if !args.no_open {
        open_local_browser(&url);
    }

    let serve_result = if args.bind.is_loopback()
        && args.bind == IpAddr::V4(Ipv4Addr::LOCALHOST)
        && !args.allow_any_loopback_port
        && args.allowed_host.is_empty()
    {
        serve_listener(listener).await
    } else {
        serve_listener_with_options(
            listener,
            ServeOptions {
                bind: args.bind,
                port: local_addr.port(),
                allow_any_loopback_port: args.allow_any_loopback_port,
                allowed_hosts: args.allowed_host,
            },
        )
        .await
    };

    if let Err(err) = serve_result {
        eprintln!("bill-cli failed: {err}");
        std::process::exit(1);
    }
}

fn open_local_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("open");
        cmd.arg(url);
        cmd
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", url]);
        cmd
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(url);
        cmd
    };

    if let Err(err) = command.spawn() {
        eprintln!("could not open browser for {url}: {err}");
    }
}
