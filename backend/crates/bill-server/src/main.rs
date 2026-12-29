use bill_server::{run_until_shutdown, ServeOptions, BIND_PORT};

#[tokio::main]
async fn main() {
    if let Err(err) = run_until_shutdown(ServeOptions {
        port: BIND_PORT,
        ..ServeOptions::default()
    })
    .await
    {
        eprintln!("bill-server failed: {err}");
        std::process::exit(1);
    }
}
