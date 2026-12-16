use serde::{Deserialize, Serialize};
use std::collections::HashMap;

fn default_data_shards() -> usize {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferManifest {
    pub transfer_id: [u8; 16],
    pub filename: String,
    pub total_size: u64,
    pub chunk_size: u32,
    pub num_chunks: u64,
    pub checksum_algorithm: ChecksumAlg,
    pub file_checksum: [u8; 32],
    pub compression: CompressionType,
    pub metadata: HashMap<String, String>,
    /// FEC data shards (must match sender RS block width). Default keeps older manifests valid.
    #[serde(default = "default_data_shards")]
    pub data_shards: usize,
    /// FEC parity shards (0 = no Reed–Solomon parity on the wire).
    #[serde(default)]
    pub parity_shards: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChecksumAlg {
    Blake3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CompressionType {
    None,
    Zstd { level: i32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkDescriptor {
    pub index: u64,
    pub offset: u64,
    pub compressed_size: u32,
    pub uncompressed_size: u32,
    pub checksum: [u8; 32],
    /// True when the chunk bytes on the wire are ZSTD-compressed; false when passed through
    /// (e.g. already-compressed payload or expansion guard). Receiver must not call zstd decode
    /// when false. Omitted in older encodings → `false` via `serde(default)`.
    #[serde(default)]
    pub was_compressed: bool,
    #[serde(default)]
    pub is_parity: bool,
    #[serde(default)]
    pub parity_index: usize,
    #[serde(default)]
    pub fec_group: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestAck {
    pub accepted: bool,
    pub message: Option<String>,
    pub received_chunks: Vec<u64>,
    #[serde(default)]
    pub chunk_hashes: Vec<[u8; 32]>, // index i → BLAKE3-Hash von Chunk i beim Receiver; leer = kein Delta-Info
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FinalAck {
    pub success: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferComplete {
    pub transfer_id: [u8; 16],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiverFeedbackFrame {
    pub transfer_id: [u8; 16],
    pub decode_delay_ms: u32,
    pub buffer_occupancy: f32,
    pub cpu_load: f32,
    pub loss_hint: f32,
    pub rtt_ms: u32,
    #[serde(default)]
    pub completed_block_id: Option<u64>,
    #[serde(default)]
    pub block_reconstructable: bool,
    #[serde(default)]
    pub missing_chunk_indices: Vec<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use bincode::config::standard;
    use bincode::serde::{decode_from_slice, encode_to_vec};
    use serde::de::DeserializeOwned;
    use std::fmt::Debug;

    /// `sct-core` puts these types on the wire with this exact codec and configuration.
    fn assert_roundtrip<T: Serialize + DeserializeOwned + Debug>(msg: &T) {
        let bytes = encode_to_vec(msg, standard()).expect("encode");
        let (got, used): (T, usize) = decode_from_slice(&bytes, standard()).expect("decode");
        assert_eq!(used, bytes.len(), "trailing bytes");
        assert_eq!(format!("{got:?}"), format!("{msg:?}"));
    }

    #[test]
    fn wire_types_survive_bincode_roundtrip() {
        for compression in [CompressionType::None, CompressionType::Zstd { level: -3 }] {
            assert_roundtrip(&TransferManifest {
                transfer_id: [1; 16],
                filename: "lauf-ä.fastq".to_string(),
                total_size: u64::MAX,
                chunk_size: 4 << 20,
                num_chunks: 9,
                checksum_algorithm: ChecksumAlg::Blake3,
                file_checksum: [2; 32],
                compression,
                metadata: HashMap::from([("k".to_string(), "v".to_string())]),
                data_shards: 8,
                parity_shards: 2,
            });
        }
        assert_roundtrip(&ChunkDescriptor {
            index: 5,
            offset: 1 << 40,
            compressed_size: 10,
            uncompressed_size: 20,
            checksum: [3; 32],
            was_compressed: true,
            is_parity: true,
            parity_index: 1,
            fec_group: 7,
        });
        assert_roundtrip(&ManifestAck {
            accepted: false,
            message: Some("no".to_string()),
            received_chunks: vec![0, 300, u64::MAX],
            chunk_hashes: vec![[4; 32]],
        });
        assert_roundtrip(&FinalAck {
            success: true,
            message: None,
        });
        assert_roundtrip(&TransferComplete {
            transfer_id: [5; 16],
        });
        assert_roundtrip(&ReceiverFeedbackFrame {
            transfer_id: [6; 16],
            decode_delay_ms: 1,
            buffer_occupancy: 0.5,
            cpu_load: 0.25,
            loss_hint: 0.01,
            rtt_ms: 140,
            completed_block_id: Some(3),
            block_reconstructable: true,
            missing_chunk_indices: vec![1, 2],
        });
    }
}
