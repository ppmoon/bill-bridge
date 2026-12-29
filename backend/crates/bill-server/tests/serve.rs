use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use bill_server::{bind_listener, bind_loopback, serve_listener, BIND_HOST};
use tokio::net::TcpListener;

#[tokio::test]
async fn bind_loopback_stays_on_localhost() {
    let listener = bind_loopback(0).await.expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    assert_eq!(addr.ip().to_string(), BIND_HOST);
}

#[tokio::test]
async fn bind_listener_accepts_explicit_ip() {
    let listener = bind_listener(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
        .await
        .expect("bind listener");
    let addr = listener.local_addr().expect("local addr");
    assert_eq!(addr.ip().to_string(), BIND_HOST);
}

#[tokio::test]
async fn serve_listener_rejects_non_loopback_bind() {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)))
        .await
        .expect("bind wildcard for rejection test");
    let err = serve_listener(listener)
        .await
        .expect_err("non-loopback listener must be rejected");
    assert!(
        err.to_string().contains("127.0.0.1"),
        "unexpected error: {err}"
    );
}
