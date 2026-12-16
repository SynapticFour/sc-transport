//! A remote sender controls `TransferManifest::filename`. It must never steer the receiver
//! outside its output directory.

use sct_core::protocol::{write_framed, CompressionType, TransferManifest};
use sct_core::receiver::{FileReceiver, ReceiverConfig};
use sct_core::transport::{SctEndpoint, TransportConfig};
use serial_test::serial;
use std::collections::HashMap;
use std::path::Path;
mod common;

/// Offers an empty file named `filename` to a receiver writing into `out_dir`.
async fn offer_empty_file(out_dir: &Path, filename: &str) -> anyhow::Result<std::path::PathBuf> {
    let server = SctEndpoint::server(TransportConfig {
        bind_addr: "127.0.0.1:0".parse()?,
        ..Default::default()
    })?;
    let addr = server.local_addr()?;
    let receiver = FileReceiver::new(server, out_dir.to_path_buf(), ReceiverConfig::default());
    let recv_task = tokio::spawn(async move { receiver.accept_transfer().await });

    let client = SctEndpoint::client(TransportConfig {
        bind_addr: "127.0.0.1:0".parse()?,
        ..Default::default()
    })?;
    let conn = client
        .connect(addr, &format!("jail-{}", addr.port()))
        .await?;
    let (mut ctrl_send, _ctrl_recv) = conn.open_control_stream().await?;
    let manifest = TransferManifest {
        transfer_id: [7; 16],
        filename: filename.to_string(),
        total_size: 0,
        chunk_size: 1024,
        num_chunks: 0,
        checksum_algorithm: sct_proto::ChecksumAlg::Blake3,
        file_checksum: *blake3::hash(b"").as_bytes(),
        compression: CompressionType::None,
        metadata: HashMap::new(),
        data_shards: 1,
        parity_shards: 0,
    };
    write_framed(&mut ctrl_send, &manifest).await?;
    write_framed(
        &mut ctrl_send,
        &sct_core::protocol::TransferComplete {
            transfer_id: [7; 16],
        },
    )
    .await?;
    recv_task.await?
}

#[tokio::test]
#[serial]
async fn filename_cannot_escape_output_dir() {
    common::with_timeout("filename_cannot_escape_output_dir", 60, async {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::env::set_var("HOME", tmp.path());
        let out_dir = tmp.path().join("incoming");
        let absolute = tmp.path().join("absolute.bin");

        for name in ["../escaped.bin", absolute.to_str().expect("utf8")] {
            let result = offer_empty_file(&out_dir, name).await;
            assert!(result.is_err(), "{name} was accepted: {result:?}");
        }
        let outside: Vec<_> = std::fs::read_dir(tmp.path())
            .expect("read tmp")
            .map(|e| e.expect("entry").file_name())
            .filter(|n| n.to_string_lossy().contains(".bin"))
            .collect();
        assert!(outside.is_empty(), "written outside: {outside:?}");
    })
    .await;
}

#[tokio::test]
#[serial]
async fn plain_filename_is_accepted() {
    common::with_timeout("plain_filename_is_accepted", 60, async {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::env::set_var("HOME", tmp.path());
        let out_dir = tmp.path().join("incoming");
        let path = offer_empty_file(&out_dir, "probe run..1.bin")
            .await
            .expect("plain name");
        assert_eq!(path, out_dir.join("probe run..1.bin"));
        assert!(path.is_file());
    })
    .await;
}
