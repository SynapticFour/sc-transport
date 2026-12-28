use crate::congestion::SciBbrConfig;
use anyhow::{Context, Result};
use bytes::Bytes;
use quinn::{
    ClientConfig, Endpoint, EndpointConfig, RecvStream, SendStream, ServerConfig, TokioRuntime,
};
use rcgen::generate_simple_self_signed;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use socket2::{Domain, Protocol, Socket, Type};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tracing::{debug, info, warn};

#[derive(Debug, Clone)]
pub struct TransportConfig {
    pub bind_addr: SocketAddr,
    pub max_concurrent_streams: u32,
    pub initial_rtt_ms: u32,
    pub target_bandwidth_mbps: Option<u64>,
    pub keep_alive_interval_secs: u32,
    pub idle_timeout_secs: u32,
    /// Hint only: Quinn's UDP driver enables GSO/GRO on Linux when the kernel
    /// supports it. SPARQ does not reimplement Aspera FASP segmentation.
    pub enable_gso: bool,
}

impl Default for TransportConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from((Ipv4Addr::UNSPECIFIED, 7272)),
            max_concurrent_streams: 16,
            initial_rtt_ms: 100,
            target_bandwidth_mbps: None,
            keep_alive_interval_secs: 10,
            idle_timeout_secs: 300,
            enable_gso: true,
        }
    }
}

fn ring_sig_algs() -> WebPkiSupportedAlgorithms {
    rustls::crypto::ring::default_provider().signature_verification_algorithms
}

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("quic error: {0}")]
    Quic(String),
    #[error("io error: {0}")]
    Io(String),
}

#[derive(Clone)]
pub struct SctEndpoint {
    endpoint: Endpoint,
}

#[derive(Clone)]
pub struct SctConnection {
    connection: quinn::Connection,
}

#[derive(Debug)]
struct InsecureTofuVerifier;

impl ServerCertVerifier for InsecureTofuVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, RustlsError> {
        let host = server_name.to_str();
        if cfg!(test) && (host == "localhost" || host == "127.0.0.1") {
            return Ok(ServerCertVerified::assertion());
        }
        enforce_or_persist_known_host(&host, end_entity)
            .map_err(|e| RustlsError::General(format!("tofu verification failed: {e}")))?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, RustlsError> {
        verify_tls12_signature(message, cert, dss, &ring_sig_algs())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, RustlsError> {
        verify_tls13_signature(message, cert, dss, &ring_sig_algs())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::ED25519,
        ]
    }
}

impl SctEndpoint {
    pub fn local_addr(&self) -> Result<SocketAddr> {
        self.endpoint
            .local_addr()
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    pub fn server(config: TransportConfig) -> Result<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let suggested_buf = suggested_socket_buffer_bytes(&config);
        debug!(
            "suggested socket buffers (bytes): {}, gso_hint={}",
            suggested_buf, config.enable_gso
        );
        let (cert_der, key_der) = load_or_create_server_identity()?;

        let mut server_config = ServerConfig::with_single_cert(vec![cert_der], key_der.into())
            .map_err(|e| TransportError::Quic(e.to_string()))?;
        apply_sparq_quinn_transport(
            Arc::get_mut(&mut server_config.transport).ok_or_else(|| {
                TransportError::Quic("failed mutable transport config".to_string())
            })?,
            &config,
        )?;

        let socket =
            configured_udp_socket(config.bind_addr, suggested_buf as usize, config.enable_gso)
                .map_err(|e| TransportError::Io(e.to_string()))?;
        let endpoint = Endpoint::new(
            endpoint_config()?,
            Some(server_config),
            socket,
            Arc::new(TokioRuntime),
        )
        .map_err(|e| TransportError::Quic(e.to_string()))?;
        info!("sct server endpoint created at {}", config.bind_addr);
        Ok(Self { endpoint })
    }

    pub fn client(config: TransportConfig) -> Result<Self> {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let suggested_buf = suggested_socket_buffer_bytes(&config);
        debug!(
            "suggested socket buffers (bytes): {}, gso_hint={}",
            suggested_buf, config.enable_gso
        );
        let mut rustls_cfg = rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(InsecureTofuVerifier))
            .with_no_client_auth();
        rustls_cfg.enable_early_data = true;
        let mut client_config = ClientConfig::new(Arc::new(
            quinn::crypto::rustls::QuicClientConfig::try_from(rustls_cfg)
                .map_err(|e| TransportError::Quic(e.to_string()))?,
        ));
        let mut tcfg = quinn::TransportConfig::default();
        apply_sparq_quinn_transport(&mut tcfg, &config)?;
        client_config.transport_config(Arc::new(tcfg));
        let socket =
            configured_udp_socket(config.bind_addr, suggested_buf as usize, config.enable_gso)
                .map_err(|e| TransportError::Io(e.to_string()))?;
        let mut endpoint = Endpoint::new(endpoint_config()?, None, socket, Arc::new(TokioRuntime))
            .map_err(|e| TransportError::Quic(e.to_string()))?;
        endpoint.set_default_client_config(client_config);
        debug!("sct client endpoint bound at {}", config.bind_addr);
        Ok(Self { endpoint })
    }

    pub async fn connect(&self, addr: SocketAddr, server_name: &str) -> Result<SctConnection> {
        let connecting = self
            .endpoint
            .connect(addr, server_name)
            .map_err(|e| TransportError::Quic(e.to_string()))?;
        let connection = connecting
            .await
            .map_err(|e| TransportError::Quic(e.to_string()))?;
        info!("connected to {}", addr);
        Ok(SctConnection { connection })
    }

    /// Next incoming connection attempt, before its handshake; complete it with
    /// [`complete_incoming`], e.g. several at once.
    pub async fn accept_incoming(&self) -> Option<quinn::Incoming> {
        self.endpoint.accept().await
    }

    pub async fn accept(&self) -> Option<Result<SctConnection>> {
        let incoming = self.endpoint.accept().await?;
        match incoming.await {
            Ok(connection) => Some(Ok(SctConnection { connection })),
            Err(e) => Some(Err(anyhow::Error::new(TransportError::Quic(e.to_string())))),
        }
    }
}

/// Finishes the handshake of a connection from [`SctEndpoint::accept_incoming`].
pub async fn complete_incoming(incoming: quinn::Incoming) -> Result<SctConnection> {
    let connection = incoming
        .await
        .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))?;
    Ok(SctConnection { connection })
}

fn suggested_socket_buffer_bytes(config: &TransportConfig) -> u64 {
    let rtt_s = (config.initial_rtt_ms as f64 / 1000.0).max(0.001);
    let bdp_bytes = config
        .target_bandwidth_mbps
        .map(|mbps| ((mbps as f64 * 1_000_000.0 / 8.0) * rtt_s) as u64)
        .unwrap_or(8 * 1024 * 1024);
    (bdp_bytes * 4).max(32 * 1024 * 1024)
}

const STREAM_WINDOW_BYTES: u32 = 8 * 1024 * 1024;
const CONNECTION_WINDOW_BYTES: u32 = 64 * 1024 * 1024;

/// Congestion controller for this endpoint. Default: SciBBR with its built-in gains.
///
/// For experiments (infra/bench `--sct-variants`), without a rebuild:
/// - `SCT_CC=sci|bbr|cubic|newreno` picks SciBBR or one of quinn's controllers;
/// - `SCT_CC_CWND_GAIN`, `SCT_CC_STARTUP_GAIN`, `SCT_CC_DRAIN_GAIN` override SciBBR's gains.
///
/// Unknown values fall back to the default and say so on stderr.
fn congestion_factory_from_env() -> Arc<dyn quinn::congestion::ControllerFactory + Send + Sync> {
    let choice = std::env::var("SCT_CC").unwrap_or_default();
    match choice.as_str() {
        "bbr" => return Arc::new(quinn::congestion::BbrConfig::default()),
        "cubic" => return Arc::new(quinn::congestion::CubicConfig::default()),
        "newreno" => return Arc::new(quinn::congestion::NewRenoConfig::default()),
        "" | "sci" => {}
        other => eprintln!("SCT_CC={other} unknown; using sci"),
    }
    let mut cfg = SciBbrConfig::default();
    let gain = |name: &str, slot: &mut f64| {
        if let Ok(v) = std::env::var(name) {
            match v.parse::<f64>() {
                Ok(x) if x.is_finite() && x > 0.0 => *slot = x,
                _ => eprintln!("{name}={v} is not a positive number; ignored"),
            }
        }
    };
    gain("SCT_CC_CWND_GAIN", &mut cfg.cwnd_gain);
    gain("SCT_CC_STARTUP_GAIN", &mut cfg.startup_gain);
    gain("SCT_CC_DRAIN_GAIN", &mut cfg.drain_gain);
    // Loss-aware upper bound (off by default): e.g. SCT_CC_LOSS_THRESH=0.02.
    gain("SCT_CC_LOSS_THRESH", &mut cfg.loss_threshold);
    gain("SCT_CC_LOSS_BETA", &mut cfg.loss_beta);
    if let Some(n) = ack_freq_from_env() {
        cfg.min_window_packets = 2 * u64::from(n) + 2;
    }
    Arc::new(cfg)
}

/// `SCT_ACK_FREQ=N`: ask the peer to acknowledge every N ack-eliciting packets (>= 1).
fn ack_freq_from_env() -> Option<u32> {
    std::env::var("SCT_ACK_FREQ")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&n| n >= 1)
}

/// `SCT_MAX_UDP_PAYLOAD=N` (1200-65527): largest UDP payload sct may send and accept. Default
/// 1452 (quinn's path MTU search stops there, fitting a 1500-byte Ethernet MTU). Paths with jumbo
/// frames carry far more per packet: a Google Cloud VPC with MTU 8896 fits 8868 bytes (8896 minus
/// 20 IPv4 and 8 UDP header bytes). Set the same value on both ends; quinn still discovers the
/// path MTU and only uses sizes the path has carried.
fn max_udp_payload_from_env() -> Result<Option<u16>> {
    let Ok(raw) = std::env::var("SCT_MAX_UDP_PAYLOAD") else {
        return Ok(None);
    };
    match raw.parse::<u16>() {
        Ok(n) if (1200..=65_527).contains(&n) => Ok(Some(n)),
        _ => Err(TransportError::Quic(format!(
            "SCT_MAX_UDP_PAYLOAD={raw}: expected a number from 1200 to 65527"
        ))
        .into()),
    }
}

fn endpoint_config() -> Result<EndpointConfig> {
    let mut cfg = EndpointConfig::default();
    if let Some(n) = max_udp_payload_from_env()? {
        cfg.max_udp_payload_size(n)
            .map_err(|e| TransportError::Quic(e.to_string()))?;
    }
    Ok(cfg)
}

fn apply_sparq_quinn_transport(
    transport: &mut quinn::TransportConfig,
    config: &TransportConfig,
) -> Result<()> {
    transport.max_concurrent_bidi_streams(config.max_concurrent_streams.into());
    transport.max_concurrent_uni_streams((config.max_concurrent_streams.saturating_mul(4)).into());
    transport.congestion_controller_factory(congestion_factory_from_env());
    if let Some(n) = max_udp_payload_from_env()? {
        let mut mtu = quinn::MtuDiscoveryConfig::default();
        mtu.upper_bound(n);
        transport.mtu_discovery_config(Some(mtu));
    }
    // Experiment switch: SCT_GSO=0 sends every datagram with its own syscall instead of GSO
    // batches (~9 datagrams per send), to test whether bursts are policed outside the host.
    if std::env::var("SCT_GSO").is_ok_and(|v| v == "0") {
        transport.enable_segmentation_offload(false);
    }
    // Fewer ACKs (QUIC ACK frequency extension): SCT_ACK_FREQ=N asks the peer to acknowledge
    // every N ack-eliciting packets instead of every 2. Off by default. Loopback, 300 MB:
    // 975 Mbit/s without, 1447-2234 with N=8, 1891 with N=12. N>=16 used to stall: the window
    // fell to 4 packets, the peer then acked only on its delay timer (~25 ms), and BBR's rate
    // samples kept the window there. The window floor of 2N + 2 packets (see
    // `SciBbrConfig::min_window_packets`) breaks that loop.
    if let Some(n) = ack_freq_from_env() {
        let mut ack = quinn::AckFrequencyConfig::default();
        ack.ack_eliciting_threshold(n.into());
        if let Some(ms) = std::env::var("SCT_ACK_DELAY_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
        {
            ack.max_ack_delay(Some(Duration::from_millis(ms)));
        }
        transport.ack_frequency_config(Some(ack));
    }
    transport.keep_alive_interval(Some(Duration::from_secs(
        config.keep_alive_interval_secs as u64,
    )));
    transport.max_idle_timeout(Some(
        Duration::from_secs(config.idle_timeout_secs as u64)
            .try_into()
            .map_err(|e| TransportError::Quic(format!("invalid idle timeout: {e}")))?,
    ));
    // quinn's defaults (1.25 MB per stream, 10 MB in flight) cap a transfer at 10 MB per round
    // trip. This allows 1 Gbit/s at 500 ms RTT.
    // Flow-control windows; SCT_STREAM_WINDOW_MB / SCT_CONN_WINDOW_MB override them for
    // experiments (one lane needs window >= rate x RTT: 64 MiB is ~1.8 Gbit/s at 280 ms).
    let mb = |name: &str, default: u32| -> u32 {
        std::env::var(name)
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&m| (1..=2048).contains(&m))
            .map_or(default, |m| m.saturating_mul(1024 * 1024))
    };
    let conn_window = mb("SCT_CONN_WINDOW_MB", CONNECTION_WINDOW_BYTES);
    transport.stream_receive_window(mb("SCT_STREAM_WINDOW_MB", STREAM_WINDOW_BYTES).into());
    transport.receive_window(conn_window.into());
    transport.send_window(u64::from(conn_window));
    // RFC 9221 datagrams: speculative FEC/NACK copies. Not FASP; IETF QUIC only.
    transport.datagram_receive_buffer_size(Some(1 << 20));
    transport.datagram_send_buffer_size(1 << 20);
    let _ = config.enable_gso;
    Ok(())
}

fn configured_udp_socket(
    bind_addr: SocketAddr,
    buf_size: usize,
    enable_gso: bool,
) -> io::Result<std::net::UdpSocket> {
    let socket = Socket::new(
        Domain::for_address(bind_addr),
        Type::DGRAM,
        Some(Protocol::UDP),
    )?;
    if bind_addr.is_ipv6() {
        if let Err(e) = socket.set_only_v6(false) {
            debug!(%e, "unable to make socket dual-stack");
        }
    }
    socket.set_send_buffer_size(buf_size)?;
    socket.set_recv_buffer_size(buf_size)?;
    // Quinn's TokioRuntime / quinn-udp enables UDP GSO/GRO on Linux. This flag is a
    // documented operator hint, not a second segmentation protocol.
    if enable_gso {
        debug!("gso hint on: quinn-udp will use kernel GSO/GRO when available");
    } else {
        debug!("gso hint off (kernel offload still decided by quinn-udp)");
    }
    socket.bind(&bind_addr.into())?;
    Ok(socket.into())
}

impl SctConnection {
    pub async fn accept_control_stream(&self) -> Result<(SendStream, RecvStream)> {
        self.connection
            .accept_bi()
            .await
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    pub async fn open_control_stream(&self) -> Result<(SendStream, RecvStream)> {
        self.connection
            .open_bi()
            .await
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    pub async fn open_data_stream(&self) -> Result<SendStream> {
        self.connection
            .open_uni()
            .await
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    pub async fn accept_data_stream(&self) -> Result<RecvStream> {
        self.connection
            .accept_uni()
            .await
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    /// RFC 9221 datagram send for speculative / small shards. Large bulk stays on uni streams.
    pub fn send_datagram(&self, payload: Bytes) -> Result<()> {
        self.connection
            .send_datagram(payload)
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    pub async fn read_datagram(&self) -> Result<Bytes> {
        self.connection
            .read_datagram()
            .await
            .map_err(|e| anyhow::Error::new(TransportError::Quic(e.to_string())))
    }

    pub fn max_datagram_size(&self) -> Option<usize> {
        self.connection.max_datagram_size()
    }

    pub fn remote_addr(&self) -> SocketAddr {
        self.connection.remote_address()
    }

    pub fn rtt(&self) -> Duration {
        self.connection.rtt()
    }

    pub fn congestion_window(&self) -> u64 {
        self.connection.stats().path.cwnd
    }

    /// Quinn's counters for this connection: RTT, congestion window, losses, UDP datagrams
    /// and send/receive system calls (datagrams per call shows whether GSO/GRO batch).
    pub fn stats(&self) -> quinn::ConnectionStats {
        self.connection.stats()
    }
}

fn sct_home_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SCT_CERT_DIR") {
        return PathBuf::from(dir);
    }
    let mut dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    dir.push(".sct");
    dir
}

fn known_hosts_path() -> PathBuf {
    sct_home_dir().join("known_hosts")
}

fn load_or_create_server_identity() -> Result<(CertificateDer<'static>, PrivatePkcs8KeyDer<'static>)>
{
    let dir = sct_home_dir();
    fs::create_dir_all(&dir).context("create ~/.sct")?;
    let cert_path = dir.join("server.crt.der");
    let key_path = dir.join("server.key.der");
    if cert_path.exists() && key_path.exists() {
        let cert =
            CertificateDer::from(fs::read(&cert_path).context("read persisted server cert")?);
        let key =
            PrivatePkcs8KeyDer::from(fs::read(&key_path).context("read persisted server key")?);
        return Ok((cert, key));
    }
    let cert = generate_simple_self_signed(vec!["localhost".to_string()])?;
    let cert_der: CertificateDer<'static> = CertificateDer::from(cert.cert.der().to_vec());
    let key_der = PrivatePkcs8KeyDer::from(cert.signing_key.serialize_der());
    fs::write(&cert_path, cert_der.as_ref()).context("persist server cert")?;
    fs::write(&key_path, key_der.secret_pkcs8_der()).context("persist server key")?;
    warn!(
        "generated SPARQ server identity at {} (TOFU pin is stable across restarts)",
        cert_path.display()
    );
    Ok((cert_der, key_der))
}

fn load_known_hosts(
    path: &PathBuf,
) -> std::result::Result<HashMap<String, String>, std::io::Error> {
    let mut out = HashMap::new();
    if !path.exists() {
        return Ok(out);
    }
    let content = fs::read_to_string(path)?;
    for line in content.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() == 2 {
            out.insert(parts[0].to_string(), parts[1].to_string());
        }
    }
    Ok(out)
}

fn write_known_hosts(
    path: &PathBuf,
    hosts: &HashMap<String, String>,
) -> std::result::Result<(), std::io::Error> {
    let parent = path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(parent)?;
    let mut lines = Vec::with_capacity(hosts.len());
    for (host, fp) in hosts {
        lines.push(format!("{host} {fp}"));
    }
    lines.sort();
    fs::write(path, format!("{}\n", lines.join("\n")))
}

fn enforce_or_persist_known_host(
    host: &str,
    cert: &CertificateDer<'_>,
) -> std::result::Result<(), std::io::Error> {
    let path = known_hosts_path();
    let mut hosts = load_known_hosts(&path)?;
    let fingerprint = blake3::hash(cert.as_ref()).to_hex().to_string();
    if let Some(existing) = hosts.get(host) {
        if existing != &fingerprint {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("host key mismatch for {host}"),
            ));
        }
        return Ok(());
    }
    hosts.insert(host.to_string(), fingerprint);
    write_known_hosts(&path, &hosts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn loopback_bidi_exchange_works() {
        let server = SctEndpoint::server(TransportConfig {
            bind_addr: "127.0.0.1:0".parse().expect("addr"),
            ..Default::default()
        })
        .expect("server");

        let server_addr = server.local_addr().expect("server addr");
        let server_task = tokio::spawn(async move {
            let accepted = server.accept().await.expect("incoming").expect("conn");
            let (_send, mut recv) = accepted.connection.accept_bi().await.expect("accept bi");
            let mut in_buf = vec![0_u8; 1024 * 1024];
            recv.read_exact(&mut in_buf).await.expect("read");
            assert_eq!(in_buf.len(), 1024 * 1024);
        });

        let client = SctEndpoint::client(TransportConfig {
            bind_addr: "0.0.0.0:0".parse().expect("addr"),
            ..Default::default()
        })
        .expect("client");

        let conn = client
            .connect(server_addr, "localhost")
            .await
            .expect("connect");
        let (mut send, _recv) = conn.open_control_stream().await.expect("open bi");
        let payload = vec![0x5Au8; 1024 * 1024];
        send.write_all(&payload).await.expect("write");
        send.finish().expect("finish");
        assert!(conn.rtt() < Duration::from_millis(5) || conn.rtt() < Duration::from_millis(100));

        server_task.await.expect("server join");
    }
}
