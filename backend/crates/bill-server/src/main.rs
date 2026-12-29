use bill_server::{app_with_state, bind_addr, generate_api_token, AppState, BIND_HOST};

#[tokio::main]
async fn main() {
    let addr = bind_addr();
    assert_eq!(
        addr.ip().to_string(),
        BIND_HOST,
        "bill-server must bind strictly to 127.0.0.1"
    );
    let token = generate_api_token();
    let state = AppState::new(token);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|err| panic!("failed to bind {addr}: {err}"));
    axum::serve(listener, app_with_state(state))
        .await
        .unwrap_or_else(|err| panic!("server error: {err}"));
}
