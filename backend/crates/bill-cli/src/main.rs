use std::process::Command;

use bill_server::{bind_loopback, serve_listener, spa_assets_embedded, BIND_HOST};
use clap::Parser;

/// Local BillBridge workbench. Binds only to 127.0.0.1 and keeps every session in RAM.
#[derive(Debug, Parser)]
#[command(name = "bill-cli", about = "Start the local BillBridge workbench")]
struct Args {
    /// TCP port on 127.0.0.1. `0` asks the OS for an ephemeral port.
    #[arg(long, default_value_t = 0)]
    port: u16,

    /// Do not open a browser window (headless / CI).
    #[arg(long)]
    no_open: bool,
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    if !spa_assets_embedded() {
        eprintln!(
            "warning: frontend/dist was missing at compile time; rebuild after `npm run build` to embed the SPA"
        );
    }

    let listener = match bind_loopback(args.port).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("failed to bind {BIND_HOST}:{}: {err}", args.port);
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

    if let Err(err) = serve_listener(listener).await {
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
