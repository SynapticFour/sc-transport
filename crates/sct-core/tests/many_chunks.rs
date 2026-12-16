//! Files with many chunks. The receiver once stopped accepting streams as soon as it had every
//! chunk, while the sender still waited to open streams for leftover parity: both sides then
//! waited forever. Small chunks reproduce the chunk count of a large file quickly.

use sct_core::receiver::{FileReceiver, ReceiverConfig};
use sct_core::sender::{FileSender, SenderConfig};
use sct_core::transport::{SctEndpoint, TransportConfig};
use serial_test::serial;
mod common;

async fn roundtrip(chunk_size: usize, chunks: usize, redundancy: bool) {
    let tmp = tempfile::tempdir().expect("tempdir");
    std::env::set_var("HOME", tmp.path());
    let src = tmp.path().join("many.bin");
    let payload: Vec<u8> = (0..chunk_size * chunks - 7)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    tokio::fs::write(&src, &payload).await.expect("write");

    let server = SctEndpoint::server(TransportConfig {
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        ..Default::default()
    })
    .expect("server");
    let addr = server.local_addr().expect("addr");
    let receiver = FileReceiver::new(server, tmp.path().join("out"), ReceiverConfig::default());
    let recv = tokio::spawn(async move { receiver.accept_transfer().await.expect("receive") });

    let client = SctEndpoint::client(TransportConfig {
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        ..Default::default()
    })
    .expect("client");
    let conn = client
        .connect(addr, &format!("many-{}", addr.port()))
        .await
        .expect("connect");
    let config = SenderConfig {
        chunk_size,
        redundancy,
        ..Default::default()
    };
    FileSender::new(conn, config)
        .send(&src)
        .await
        .expect("send");
    let out = recv.await.expect("join");
    assert!(tokio::fs::read(out).await.expect("read") == payload);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[serial]
async fn transfer_with_many_chunks_completes() {
    common::with_timeout("transfer_with_many_chunks_completes", 60, async {
        for chunks in [128, 1024] {
            for redundancy in [false, true] {
                roundtrip(16 * 1024, chunks, redundancy).await;
            }
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[serial]
async fn transfer_larger_than_the_backlog_completes() {
    common::with_timeout("transfer_larger_than_the_backlog_completes", 120, async {
        roundtrip(1024 * 1024, 160, true).await;
    })
    .await;
}
