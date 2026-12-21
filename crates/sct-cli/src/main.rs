use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use indicatif::{ProgressBar, ProgressStyle};
use sct_core::congestion::{CongestionOracle, LinkType};
use sct_core::protocol::CompressionType;
use sct_core::receiver::{FileReceiver, ReceiverConfig};
use sct_core::sender::{FileSender, SenderConfig};
use sct_core::transport::{SctEndpoint, TransportConfig};
use serde_json::json;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Parser)]
#[command(name = "sct")]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Send {
        file_or_dir: PathBuf,
        endpoint: String,
        #[arg(long, value_enum, default_value_t = CompressionArg::Auto)]
        compression: CompressionArg,
        /// Streams in flight per lane. Default: $SCT_PARALLEL, else 16.
        #[arg(long)]
        parallel: Option<usize>,
        /// Chunk size in MiB (one stream per chunk). Default: $SCT_CHUNK_MB, else 4.
        #[arg(long)]
        chunk_mb: Option<usize>,
        #[arg(long)]
        bandwidth: Option<u64>,
        /// QUIC connections ("lanes") to spread the chunks over, each its own UDP flow.
        /// Default: $SCT_LANES, else 1.
        #[arg(long)]
        lanes: Option<usize>,
        /// Research: add Reed-Solomon parity and duplicates (25 % or more extra traffic)
        #[arg(long, default_value_t = false)]
        redundancy: bool,
        /// Honor receiver ManifestAck bitmap/hashes. Pair with `sct recv --resume`.
        #[arg(long, default_value_t = false)]
        resume: bool,
        #[arg(long, default_value_t = true)]
        verify: bool,
        #[arg(long, default_value_t = false)]
        json: bool,
        #[arg(long, default_value_t = false)]
        quiet: bool,
    },
    Recv {
        #[arg(long, default_value_t = 7272)]
        port: u16,
        #[arg(long, default_value = ".")]
        output_dir: PathBuf,
        #[arg(long, default_value_t = false)]
        once: bool,
        #[arg(long, default_value_t = false)]
        daemon: bool,
        /// Persist partial files and advertise received chunk hashes on ManifestAck.
        #[arg(long, default_value_t = false)]
        resume: bool,
        #[arg(long, default_value_t = true)]
        verify: bool,
    },
    Bench {
        endpoint: String,
        #[arg(long, default_value_t = 5)]
        samples: u32,
    },
    Probe {
        endpoint: String,
        #[arg(long, default_value_t = 5)]
        samples: u32,
        #[arg(long, default_value_t = false)]
        json: bool,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CompressionArg {
    None,
    Zstd,
    Auto,
}

#[derive(Debug, Clone)]
struct ParsedEndpoint {
    addr: SocketAddr,
    server_name: String,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let cli = Cli::parse();
    match cli.cmd {
        Command::Send {
            file_or_dir,
            endpoint,
            compression,
            parallel,
            chunk_mb,
            bandwidth,
            lanes,
            redundancy,
            resume,
            verify,
            json: as_json,
            quiet,
        } => {
            if file_or_dir.is_dir() {
                anyhow::bail!(
                    "sct send transfers a single file; got directory {}",
                    file_or_dir.display()
                );
            }
            let env_usize = |name: &str| {
                std::env::var(name)
                    .ok()
                    .and_then(|v| v.parse::<usize>().ok())
            };
            let parallel = parallel
                .or_else(|| env_usize("SCT_PARALLEL"))
                .unwrap_or(16)
                .clamp(1, 1024);
            let chunk_mb = chunk_mb
                .or_else(|| env_usize("SCT_CHUNK_MB"))
                .unwrap_or(4)
                .clamp(1, 64);
            let parsed = parse_endpoint(&endpoint)?;
            let bar = ProgressBar::new_spinner();
            if !quiet && !as_json {
                bar.set_style(ProgressStyle::default_spinner().template("{spinner:.green} {msg}")?);
                bar.enable_steady_tick(std::time::Duration::from_millis(120));
                bar.set_message("connecting and sending...");
            }
            let ep = SctEndpoint::client(TransportConfig {
                bind_addr: "0.0.0.0:0".parse()?,
                target_bandwidth_mbps: bandwidth,
                ..Default::default()
            })?;
            let conn = ep.connect(parsed.addr, &parsed.server_name).await?;
            let lanes = lanes
                .or_else(|| std::env::var("SCT_LANES").ok().and_then(|v| v.parse().ok()))
                .unwrap_or(1)
                .clamp(1, 64);
            // Each extra lane gets its own socket, so the network sees a separate UDP flow.
            let mut lane_eps = Vec::new();
            for _ in 1..lanes {
                lane_eps.push(SctEndpoint::client(TransportConfig {
                    bind_addr: "0.0.0.0:0".parse()?,
                    target_bandwidth_mbps: bandwidth,
                    ..Default::default()
                })?);
            }
            let main_conn = conn.clone();
            let selected = select_compression(&file_or_dir, compression)?;
            let sender = FileSender::new(
                conn,
                SenderConfig {
                    max_parallel_chunks: parallel,
                    chunk_size: chunk_mb * 1024 * 1024,
                    redundancy,
                    compression: selected,
                    require_final_ack: verify,
                    progress_callback: Some(Arc::new(move |p| {
                        if as_json {
                            println!(
                                "{}",
                                json!({
                                    "bytes_sent": p.bytes_sent,
                                    "bytes_total": p.bytes_total,
                                    "throughput_mbps": p.throughput_mbps,
                                    "elapsed_ms": p.elapsed.as_millis()
                                })
                            );
                        }
                    })),
                    ..Default::default()
                },
            )
            .with_lanes(lane_eps, parsed.addr, &parsed.server_name);
            let _ = resume; // sender always honors ManifestAck; pair with `sct recv --resume`
            sender.send(&file_or_dir).await?;
            if as_json {
                // Final line: connection counters, for diagnosing throughput (see infra/bench).
                // Counters are summed over the lanes; RTT is the first lane's, cwnd the sum.
                let all: Vec<_> = std::iter::once(main_conn.clone())
                    .chain(sender.lane_connections())
                    .map(|c| c.stats())
                    .collect();
                let st = &all[0];
                macro_rules! sum {
                    ($($f:tt)+) => {
                        all.iter().map(|s| s.$($f)+).sum::<u64>()
                    };
                }
                println!(
                    "{}",
                    json!({
                        "final": true,
                        "rtt_ms": st.path.rtt.as_secs_f64() * 1000.0,
                        "cwnd_bytes": sum!(path.cwnd),
                        "congestion_events": sum!(path.congestion_events),
                        "sent_packets": sum!(path.sent_packets),
                        "lost_packets": sum!(path.lost_packets),
                        "lost_bytes": sum!(path.lost_bytes),
                        "mtu": st.path.current_mtu,
                        "udp_tx_datagrams": sum!(udp_tx.datagrams),
                        "udp_tx_bytes": sum!(udp_tx.bytes),
                        "udp_tx_ios": sum!(udp_tx.ios),
                        "udp_rx_datagrams": sum!(udp_rx.datagrams),
                        "udp_rx_ios": sum!(udp_rx.ios),
                        "parallel": parallel,
                        "chunk_mb": chunk_mb,
                        "lanes": lanes,
                        "per_lane": all.iter().map(|s| json!({
                            "sent_packets": s.path.sent_packets,
                            "lost_packets": s.path.lost_packets,
                            "cwnd_bytes": s.path.cwnd,
                            "rtt_ms": s.path.rtt.as_secs_f64() * 1000.0
                        })).collect::<Vec<_>>()
                    })
                );
            }
            drop(sender);
            if !quiet && !as_json {
                bar.finish_with_message("transfer completed");
            }
        }
        Command::Recv {
            port,
            output_dir,
            once,
            daemon,
            resume,
            verify,
        } => {
            if daemon {
                eprintln!("daemon mode active; running receive loop");
            }
            let ep = SctEndpoint::server(TransportConfig {
                bind_addr: SocketAddr::from(([0, 0, 0, 0], port)),
                ..Default::default()
            })?;
            let receiver = FileReceiver::new(
                ep,
                output_dir,
                ReceiverConfig {
                    resume_partial: resume,
                    verify_checksums: verify,
                    ..Default::default()
                },
            );
            if once || !daemon {
                let out = receiver.accept_transfer().await?;
                println!("received: {}", out.display());
            } else {
                loop {
                    // One bad or aborted transfer must not stop the service.
                    match receiver.accept_transfer().await {
                        Ok(out) => println!("received: {}", out.display()),
                        Err(err) => {
                            eprintln!("transfer failed: {err:#}");
                            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                        }
                    }
                }
            }
        }
        Command::Bench { endpoint, samples } => {
            let parsed = parse_endpoint(&endpoint)?;
            let ep = SctEndpoint::client(TransportConfig {
                bind_addr: "0.0.0.0:0".parse()?,
                ..Default::default()
            })?;
            let mut throughput_estimates_mbps = Vec::new();
            for _ in 0..samples {
                let conn = ep.connect(parsed.addr, &parsed.server_name).await?;
                let rtt_s = conn.rtt().as_secs_f64();
                let cwnd_bytes = conn.congestion_window() as f64;
                if rtt_s > 0.0 {
                    let est_mbps = (cwnd_bytes * 8.0 / 1_000_000.0) / rtt_s;
                    throughput_estimates_mbps.push(est_mbps);
                }
            }
            let avg = if throughput_estimates_mbps.is_empty() {
                0.0
            } else {
                throughput_estimates_mbps.iter().sum::<f64>()
                    / throughput_estimates_mbps.len() as f64
            };
            println!(
                "bench summary: target={}, samples={}, est_throughput_mbps={:.2}",
                parsed.addr,
                throughput_estimates_mbps.len(),
                avg
            );
        }
        Command::Probe {
            endpoint,
            samples,
            json: as_json,
        } => {
            let parsed = parse_endpoint(&endpoint)?;
            let ep = SctEndpoint::client(TransportConfig {
                bind_addr: "0.0.0.0:0".parse()?,
                ..Default::default()
            })?;
            let mut samples_ms = Vec::new();
            for _ in 0..samples {
                let started = Instant::now();
                let conn = ep.connect(parsed.addr, &parsed.server_name).await?;
                let elapsed = started.elapsed();
                let rtt = conn.rtt();
                samples_ms.push(rtt.as_secs_f64() * 1000.0);
                println!(
                    "probe sample: connect_ms={:.2}, rtt_ms={:.2}, cwnd_bytes={}",
                    elapsed.as_secs_f64() * 1000.0,
                    rtt.as_secs_f64() * 1000.0,
                    conn.congestion_window()
                );
            }
            samples_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let min = samples_ms.first().copied().unwrap_or_default();
            let avg = if samples_ms.is_empty() {
                0.0
            } else {
                samples_ms.iter().sum::<f64>() / samples_ms.len() as f64
            };
            println!(
                "network profile estimate: min_rtt_ms={:.2}, avg_rtt_ms={:.2}, samples={}",
                min,
                avg,
                samples_ms.len()
            );
            let profile = CongestionOracle::probe(&ep, parsed.addr).await;
            let link_type = match profile.link_type {
                LinkType::Datacenter => "datacenter",
                LinkType::Continental => "continental",
                LinkType::Intercontinental => "intercontinental",
            };
            if as_json {
                println!(
                    "{}",
                    json!({
                        "target": parsed.addr,
                        "samples": samples_ms.len(),
                        "min_rtt_ms": profile.min_rtt.as_secs_f64() * 1000.0,
                        "avg_rtt_ms": profile.avg_rtt.as_secs_f64() * 1000.0,
                        "jitter_ms": profile.jitter.as_secs_f64() * 1000.0,
                        "estimated_bandwidth_mbps": profile.estimated_bandwidth_mbps,
                        "loss_rate": profile.loss_rate,
                        "suggested_initial_cwnd": profile.suggested_initial_cwnd,
                        "link_type": link_type
                    })
                );
            } else {
                println!(
                    "oracle profile: link_type={}, min_rtt_ms={:.2}, avg_rtt_ms={:.2}, jitter_ms={:.2}, est_bw_mbps={:.2}, loss_rate={:.2}",
                    link_type,
                    profile.min_rtt.as_secs_f64() * 1000.0,
                    profile.avg_rtt.as_secs_f64() * 1000.0,
                    profile.jitter.as_secs_f64() * 1000.0,
                    profile.estimated_bandwidth_mbps,
                    profile.loss_rate
                );
            }
            eprintln!(
                "note: `sct probe` uses SPARQ CongestionOracle (QUIC RTT/cwnd), not the telemetry crate sc-transport-probe::NetworkProbe"
            );
        }
    }
    Ok(())
}

fn parse_endpoint(value: &str) -> Result<ParsedEndpoint> {
    let trimmed = value.strip_prefix("sct://").unwrap_or(value);
    let addr: SocketAddr = trimmed.parse()?;
    let server_name = if addr.ip().is_loopback() {
        "localhost".to_string()
    } else {
        addr.ip().to_string()
    };
    Ok(ParsedEndpoint { addr, server_name })
}

fn select_compression(path: &PathBuf, mode: CompressionArg) -> Result<CompressionType> {
    let selected = match mode {
        CompressionArg::None => CompressionType::None,
        CompressionArg::Zstd => CompressionType::Zstd { level: 3 },
        CompressionArg::Auto => {
            let size = fs::metadata(path)?.len();
            if size > 8 * 1024 * 1024 {
                CompressionType::Zstd { level: 1 }
            } else {
                CompressionType::None
            }
        }
    };
    Ok(selected)
}
