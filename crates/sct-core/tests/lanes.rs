//! Transfers over several QUIC connections ("lanes"), each from its own UDP socket.

use sct_core::protocol::CompressionType;
use sct_core::receiver::{FileReceiver, ReceiverConfig};
use sct_core::sender::{FileSender, SenderConfig};
use sct_core::transport::{SctEndpoint, TransportConfig};
use serial_test::serial;
use std::net::SocketAddr;

mod common;

async fn transfer_with_lanes(lanes: usize, chunks: usize) {
    const CHUNK: usize = 64 * 1024;
    let data: Vec<u8> = (0..chunks * CHUNK + 777)
        .map(|i| (i * 7 % 253) as u8)
        .collect();
    let tmp_in = tempfile::NamedTempFile::new().expect("tmp_in");
    std::fs::write(tmp_in.path(), &data).expect("write tmp_in");
    let recv_tmp = tempfile::tempdir().expect("recv tempdir");
    std::env::set_var("HOME", recv_tmp.path());

    let server = SctEndpoint::server(TransportConfig {
        bind_addr: "127.0.0.1:0".parse().expect("addr"),
        ..Default::default()
    })
    .expect("server");
    let addr: SocketAddr = server.local_addr().expect("local addr");
    let receiver = FileReceiver::new(
        server,
        recv_tmp.path().to_path_buf(),
        ReceiverConfig::default(),
    );
    let recv_task = tokio::spawn(async move { receiver.accept_transfer().await.expect("receive") });

    let client = || {
        SctEndpoint::client(TransportConfig {
            bind_addr: "0.0.0.0:0".parse().expect("addr"),
            ..Default::default()
        })
        .expect("client")
    };
    let main_ep = client();
    let server_name = format!("lanes-{}", addr.port());
    let conn = main_ep.connect(addr, &server_name).await.expect("connect");
    let lane_eps: Vec<SctEndpoint> = (1..lanes).map(|_| client()).collect();
    let sender = FileSender::new(
        conn,
        SenderConfig {
            chunk_size: CHUNK,
            compression: CompressionType::None,
            ..Default::default()
        },
    )
    .with_lanes(lane_eps, addr, &server_name);
    let src = tmp_in.path().to_path_buf();
    let send_task = tokio::spawn(async move {
        sender.send(&src).await?;
        anyhow::Ok(sender.lane_connections().len())
    });

    let (send_res, recv_res) = tokio::join!(send_task, recv_task);
    let extra = send_res.expect("send join").expect("send");
    assert_eq!(extra, lanes - 1);
    let out_path = recv_res.expect("recv join");
    let received = tokio::fs::read(&out_path).await.expect("read output");
    assert_eq!(data, received);
}

#[tokio::test]
#[serial]
async fn one_lane_is_the_plain_transfer() {
    common::with_timeout("one_lane", 60, transfer_with_lanes(1, 20)).await;
}

#[tokio::test]
#[serial]
async fn four_lanes_deliver_the_file_intact() {
    common::with_timeout("four_lanes", 60, transfer_with_lanes(4, 50)).await;
}

#[tokio::test]
#[serial]
async fn more_lanes_than_chunks() {
    common::with_timeout("more_lanes_than_chunks", 60, transfer_with_lanes(8, 3)).await;
}
