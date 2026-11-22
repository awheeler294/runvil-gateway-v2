//! The home-network listener (S-2.28). No test listens on an address other
//! computers could reach (Windows could ask about its firewall): the
//! listener is bound at `127.0.0.1` here, and what makes it the
//! home-network listener is which router serves it.

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use super::{address, listen, router, serve};

const MAIN: &str = "127.0.0.1:8081";

fn at(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

#[test]
fn s2_28_it_listens_on_every_address_at_the_port() {
    assert_eq!(address(8090), at("0.0.0.0:8090"));
    assert_eq!(address(9000), at("0.0.0.0:9000"));
}

#[tokio::test]
async fn s2_28_off_or_with_a_bind_other_computers_reach_nothing_more_listens() {
    assert!(
        listen(None, at(MAIN), |_| at("127.0.0.1:0"))
            .await
            .is_none()
    );
    assert!(
        listen(Some(8090), at("192.168.1.5:8080"), |_| at("127.0.0.1:0"))
            .await
            .is_none()
    );
}

#[tokio::test]
async fn s2_28_a_port_in_use_leaves_the_gateway_serving_this_computer() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let at = SocketAddr::from(([127, 0, 0, 1], port));
    assert!(listen(Some(port), self::at(MAIN), |_| at).await.is_none());
}

/// Sends `GET path` with `headers` to `port` and reads the whole answer.
async fn get(port: u16, path: &str, headers: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let text = format!(
        "GET {path} HTTP/1.1\r\nHost: 192.168.1.5:{port}\r\nConnection: close\r\n{headers}\r\n"
    );
    stream.write_all(text.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer
}

#[tokio::test]
async fn s2_28_s3_4_requests_through_it_count_as_another_computer() {
    let listener = listen(Some(8090), at(MAIN), |_| at("127.0.0.1:0"))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let gate = Arc::new(crate::http::tests::gate(true));
    let app = router(&gate).unwrap();
    let (close, closing) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(serve(Some(listener), app, async move {
        let _ = closing.await;
    }));
    // Another name in `Host` is fine there (S-3.5).
    assert!(get(port, "/health", "").await.starts_with("HTTP/1.1 200"));
    let keyless = get(port, "/v1/models", "").await;
    assert!(keyless.starts_with("HTTP/1.1 401"), "{keyless}");
    assert!(
        keyless.contains("the request did not come from this computer"),
        "{keyless}"
    );
    let keyed = get(port, "/v1/models", "Authorization: Bearer the-key\r\n").await;
    assert!(keyed.starts_with("HTTP/1.1 200"), "{keyed}");
    let page = get(port, "/config/", "Authorization: Bearer the-key\r\n").await;
    assert!(page.starts_with("HTTP/1.1 403"), "{page}");
    close.send(()).unwrap();
    server.await.unwrap();
}
