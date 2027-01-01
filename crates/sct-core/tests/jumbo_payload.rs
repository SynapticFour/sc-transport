//! SCT_MAX_UDP_PAYLOAD lets quinn use packets above 1452 bytes where the path carries them
//! (loopback MTU is 65536), and rejects values quinn cannot use.

use sct_core::transport::{SctEndpoint, TransportConfig};
use serial_test::serial;
mod common;

async fn mtu_after_transfer() -> u16 {
    let server = SctEndpoint::server(TransportConfig {
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        ..Default::default()
    })
    .expect("server");
    let addr = server.local_addr().expect("addr");
    let accept = tokio::spawn(async move {
        let conn = server.accept().await.expect("incoming").expect("conn");
        let mut data = conn.accept_data_stream().await.expect("stream");
        data.read_to_end(usize::MAX).await.expect("read").len()
    });
    let client = SctEndpoint::client(TransportConfig {
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        ..Default::default()
    })
    .expect("client");
    let conn = client
        .connect(addr, &format!("jumbo-{}", addr.port()))
        .await
        .expect("connect");
    let mut data = conn.open_data_stream().await.expect("open");
    // Long enough for quinn's MTU search, which runs a few round trips after the handshake.
    // The largest value seen counts: on a busy machine quinn takes lost packets for a narrower
    // path and goes back to 1200 for a while.
    let mut peak = 0;
    for _ in 0..64 {
        data.write_all(&vec![7_u8; 1 << 20]).await.expect("write");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        peak = peak.max(conn.stats().path.current_mtu);
    }
    data.finish().expect("finish");
    assert_eq!(accept.await.expect("join"), 64 << 20);
    peak.max(conn.stats().path.current_mtu)
}

#[tokio::test]
#[serial]
async fn jumbo_payload_is_used_only_when_configured() {
    common::with_timeout("jumbo_payload_is_used_only_when_configured", 60, async {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::env::set_var("HOME", tmp.path());
        std::env::remove_var("SCT_MAX_UDP_PAYLOAD");
        let default = mtu_after_transfer().await;
        assert!(default <= 1452, "default mtu {default}");

        std::env::set_var("SCT_MAX_UDP_PAYLOAD", "8868");
        let jumbo = mtu_after_transfer().await;
        std::env::remove_var("SCT_MAX_UDP_PAYLOAD");
        assert!(jumbo > 4000 && jumbo <= 8868, "jumbo mtu {jumbo}");
    })
    .await;
}

#[test]
#[serial]
fn invalid_payload_size_is_an_error() {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::env::set_var("HOME", tmp.path());
    for bad in ["1000", "70000", "jumbo"] {
        std::env::set_var("SCT_MAX_UDP_PAYLOAD", bad);
        let result = SctEndpoint::client(TransportConfig {
            bind_addr: "127.0.0.1:0".parse().expect("addr"),
            ..Default::default()
        });
        assert!(result.is_err(), "{bad} accepted");
    }
    std::env::remove_var("SCT_MAX_UDP_PAYLOAD");
}
