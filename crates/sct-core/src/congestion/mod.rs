use quinn::congestion::{Controller, ControllerFactory, ControllerMetrics};
use quinn_proto::RttEstimator;
use std::any::Any;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct SciBbrConfig {
    pub startup_gain: f64,
    pub drain_gain: f64,
    pub cwnd_gain: f64,
    pub probe_rtt_cwnd_gain: f64,
    pub initial_cwnd_packets: u64,
    pub target_cwnd_headroom: f64,
    /// Loss share of a round above which the window gets an upper bound (BBRv2/v3
    /// `inflight_hi`, loss threshold 2 %). 0 = off: loss does not limit the window.
    pub loss_threshold: f64,
    /// Upper bound after such a round: this share of the window at the time (BBR beta 0.7).
    pub loss_beta: f64,
    /// Rounds without excess loss raise the bound by this share.
    pub loss_probe_up: f64,
    /// Smallest window in packets. 2 by default. With the ACK frequency extension the peer
    /// acknowledges only every N packets (or after its ACK delay), so a window below ~2N
    /// packets waits for the delay timer each round and BBR's rate sample then keeps the
    /// window small: a self-sustaining stall. `SCT_ACK_FREQ=N` raises this to 2N + 2.
    pub min_window_packets: u64,
}

impl Default for SciBbrConfig {
    fn default() -> Self {
        Self {
            startup_gain: 2.0,
            drain_gain: 0.35,
            // quinn paces at 1.25 * cwnd / RTT, not at the controller's rate. A larger window
            // would therefore push the bottleneck queue into constant tail drop.
            cwnd_gain: 1.25,
            probe_rtt_cwnd_gain: 0.5,
            initial_cwnd_packets: 10,
            target_cwnd_headroom: 1.0,
            loss_threshold: 0.0,
            loss_beta: 0.7,
            loss_probe_up: 0.02,
            min_window_packets: 2,
        }
    }
}

/// Window bound shared by all connections of one process ("lanes" of one transfer), for the
/// loss-aware mode with `SCT_CC_COUPLED=1`. Independent bounds cut together when the lanes
/// share a limit (all see loss at once) and leave the path idle; the shared bound is cut at
/// most once per round trip and split evenly.
#[derive(Debug, Default)]
struct LaneGroup {
    windows: std::collections::HashMap<u64, u64>,
    hi_total: Option<u64>,
    last_cut: Option<Instant>,
}

fn lane_group() -> Option<&'static std::sync::Mutex<LaneGroup>> {
    static GROUP: std::sync::OnceLock<Option<std::sync::Mutex<LaneGroup>>> =
        std::sync::OnceLock::new();
    GROUP
        .get_or_init(|| {
            (std::env::var("SCT_CC_COUPLED").ok().as_deref() == Some("1"))
                .then(|| std::sync::Mutex::new(LaneGroup::default()))
        })
        .as_ref()
}

static NEXT_LANE_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq)]
pub enum BbrState {
    Startup,
    Drain,
    ProbeBw,
    ProbeRtt,
}

/// Bandwidth is sampled once per round trip. A sample is bytes acknowledged per elapsed time;
/// measuring between single ACKs instead would report the burst rate of the ACK clock, which is
/// orders of magnitude too high and overruns the bottleneck queue.
#[derive(Debug, Clone)]
pub struct ScientificBbrController {
    /// Windowed maximum of the per-round delivery rate.
    pub max_bandwidth_bps: f64,
    /// Samples with strictly decreasing rates, so the front is the maximum (O(1) per sample).
    bandwidth_samples: VecDeque<(Instant, f64)>,
    pub min_rtt: Duration,
    /// EWMA of squared RTT deviation from `min_rtt` (seconds²).
    pub rtt_variance: f64,
    min_rtt_stamp: Instant,
    min_rtt_filter_window: Duration,
    pub state: BbrState,
    cwnd: u64,
    bdp: u64,
    config: Arc<SciBbrConfig>,
    mtu: u64,
    /// Bandwidth that Startup must beat by 25 % to count as still growing.
    full_bandwidth_bps: f64,
    startup_rounds_without_growth: u32,
    probe_bw_cycle_idx: usize,
    probe_rtt_done: Instant,
    round_start: Instant,
    round_acked_bytes: u64,
    round_lost_bytes: u64,
    round_app_limited: bool,
    app_limited_samples: u64,
    /// Upper bound on the window after a round with loss above `loss_threshold`.
    inflight_hi: Option<u64>,
    /// Key in the shared lane group (coupled mode).
    lane_id: u64,
}

impl ScientificBbrController {
    pub fn new(config: Arc<SciBbrConfig>, now: Instant, current_mtu: u16) -> Self {
        let initial_cwnd = config.initial_cwnd_packets * current_mtu as u64;
        Self {
            max_bandwidth_bps: 0.0,
            bandwidth_samples: VecDeque::new(),
            min_rtt: Duration::MAX,
            rtt_variance: 0.0,
            min_rtt_stamp: now,
            min_rtt_filter_window: Duration::from_secs(10),
            state: BbrState::Startup,
            cwnd: initial_cwnd,
            bdp: initial_cwnd,
            config,
            mtu: current_mtu as u64,
            full_bandwidth_bps: 0.0,
            startup_rounds_without_growth: 0,
            probe_bw_cycle_idx: 0,
            probe_rtt_done: now,
            round_start: now,
            round_acked_bytes: 0,
            round_lost_bytes: 0,
            round_app_limited: false,
            app_limited_samples: 0,
            inflight_hi: None,
            lane_id: NEXT_LANE_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }

    pub fn on_acked(&mut self, bytes: u64, rtt: Duration, now: Instant, app_limited: bool) {
        self.round_acked_bytes = self.round_acked_bytes.saturating_add(bytes);
        self.round_app_limited |= app_limited;
        self.update_min_rtt(rtt, now);

        if self.state == BbrState::Startup && !app_limited {
            // Classic slow start until the first samples are in; exits on flat bandwidth.
            self.cwnd = self.cwnd.saturating_add(bytes);
        }

        let elapsed = now.saturating_duration_since(self.round_start);
        if elapsed < rtt.max(Duration::from_millis(1)) {
            return;
        }
        self.end_round(elapsed, now);
    }

    fn update_min_rtt(&mut self, rtt: Duration, now: Instant) {
        if rtt <= self.min_rtt {
            self.min_rtt = rtt;
            self.min_rtt_stamp = now;
        } else if self.state != BbrState::ProbeRtt
            && now.saturating_duration_since(self.min_rtt_stamp) > self.min_rtt_filter_window
        {
            // Drain the queue briefly so the path RTT becomes visible again.
            self.min_rtt = rtt;
            self.min_rtt_stamp = now;
            self.state = BbrState::ProbeRtt;
            self.probe_rtt_done = now + Duration::from_millis(200).max(rtt);
        }
        // RTT-Varianz für den PredictiveStabilizer: EWMA der quadratischen Abweichung vom Minimum.
        let deviation = rtt.as_secs_f64() - self.min_rtt.as_secs_f64();
        self.rtt_variance = 0.9 * self.rtt_variance + 0.1 * deviation.powi(2);
    }

    fn end_round(&mut self, elapsed: Duration, now: Instant) {
        let rate_bps = self.round_acked_bytes as f64 * 8.0 / elapsed.as_secs_f64();
        let app_limited = std::mem::take(&mut self.round_app_limited);
        let lost = std::mem::take(&mut self.round_lost_bytes);
        // Far above random path loss: the bottleneck queue is full. The floor keeps a few early
        // losses on a still small window from ending Startup.
        let overrun = lost > self.mtu * 32 && lost * 10 > self.round_acked_bytes;
        // The window that was in flight when the loss happened (BBR's inflight at loss).
        let cwnd_at_loss = self.cwnd;
        let round_total = self.round_acked_bytes.saturating_add(lost);
        let loss_share = if round_total > 0 {
            lost as f64 / round_total as f64
        } else {
            0.0
        };
        let excess_loss = self.config.loss_threshold > 0.0
            && lost > self.mtu * 4
            && loss_share > self.config.loss_threshold;
        self.round_acked_bytes = 0;
        self.round_start = now;

        // An app-limited round shows what we sent, not what the path can carry: it may raise the
        // estimate but never replace a better one.
        if app_limited {
            self.app_limited_samples = self.app_limited_samples.saturating_add(1);
        }
        if !app_limited || rate_bps >= self.max_bandwidth_bps {
            let window = (self.min_rtt * 10).max(Duration::from_secs(2));
            while self
                .bandwidth_samples
                .front()
                .is_some_and(|(t, _)| now.saturating_duration_since(*t) > window)
            {
                self.bandwidth_samples.pop_front();
            }
            while self
                .bandwidth_samples
                .back()
                .is_some_and(|(_, bw)| *bw <= rate_bps)
            {
                self.bandwidth_samples.pop_back();
            }
            self.bandwidth_samples.push_back((now, rate_bps));
            self.max_bandwidth_bps = self.bandwidth_samples[0].1;
        }
        self.bdp = ((self.max_bandwidth_bps / 8.0) * self.min_rtt.as_secs_f64()) as u64;
        self.bdp = self.bdp.max(self.mtu * 4);
        let bdp = self.bdp as f64 * self.config.target_cwnd_headroom;

        match self.state {
            BbrState::Startup => {
                if self.max_bandwidth_bps >= self.full_bandwidth_bps * 1.25 {
                    self.full_bandwidth_bps = self.max_bandwidth_bps;
                    self.startup_rounds_without_growth = 0;
                } else if !app_limited {
                    self.startup_rounds_without_growth += 1;
                }
                if overrun || self.startup_rounds_without_growth >= 3 {
                    self.state = BbrState::Drain;
                    self.cwnd = (self.config.drain_gain * bdp) as u64;
                } else {
                    self.cwnd = self.cwnd.min((self.config.startup_gain * bdp) as u64);
                }
            }
            BbrState::Drain => {
                self.state = BbrState::ProbeBw;
                self.cwnd = (self.config.cwnd_gain * bdp) as u64;
            }
            BbrState::ProbeBw => {
                const GAINS: [f64; 8] = [1.25, 0.75, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
                self.probe_bw_cycle_idx = (self.probe_bw_cycle_idx + 1) % GAINS.len();
                let gain = GAINS[self.probe_bw_cycle_idx];
                self.cwnd = (self.config.cwnd_gain * bdp * gain) as u64;
            }
            BbrState::ProbeRtt => {
                self.cwnd = (self.config.probe_rtt_cwnd_gain * bdp) as u64;
                if now >= self.probe_rtt_done {
                    self.state = BbrState::ProbeBw;
                    self.cwnd = (self.config.cwnd_gain * bdp) as u64;
                }
            }
        }
        let group = if self.config.loss_threshold > 0.0 {
            lane_group()
        } else {
            None
        };
        if let Some(group) = group {
            if let Ok(mut g) = group.lock() {
                g.windows.insert(self.lane_id, self.cwnd);
                let lanes = g.windows.len().max(1) as u64;
                let rtt = self.min_rtt.min(Duration::from_secs(1));
                if excess_loss
                    && g.last_cut
                        .is_none_or(|t| now.saturating_duration_since(t) > rtt)
                {
                    g.windows.insert(self.lane_id, cwnd_at_loss);
                    let total: u64 = g.windows.values().sum();
                    let bound = (total as f64 * self.config.loss_beta) as u64;
                    g.hi_total = Some(g.hi_total.map_or(bound, |hi| hi.min(bound)));
                    g.last_cut = Some(now);
                } else if !excess_loss {
                    if let Some(hi) = g.hi_total {
                        let up = ((hi as f64 * self.config.loss_probe_up / lanes as f64) as u64)
                            .max(self.mtu);
                        g.hi_total = Some(hi.saturating_add(up));
                    }
                }
                if let Some(hi) = g.hi_total {
                    self.cwnd = self.cwnd.min(hi / lanes);
                }
            }
        } else if self.config.loss_threshold > 0.0 {
            if excess_loss {
                let bound = (cwnd_at_loss as f64 * self.config.loss_beta) as u64;
                self.inflight_hi = Some(match self.inflight_hi {
                    Some(hi) => hi.min(bound).max(bound / 2),
                    None => bound,
                });
            } else if let Some(hi) = self.inflight_hi {
                // Probe upward again while the loss stays below the threshold.
                let up = ((hi as f64 * self.config.loss_probe_up) as u64).max(self.mtu);
                self.inflight_hi = Some(hi.saturating_add(up));
            }
            if let Some(hi) = self.inflight_hi {
                self.cwnd = self.cwnd.min(hi);
            }
        }
        self.cwnd = self.cwnd.max(self.mtu * 4);
    }
}

impl Controller for ScientificBbrController {
    fn on_sent(&mut self, _now: Instant, _bytes: u64, _last_packet_number: u64) {}

    fn on_ack(
        &mut self,
        now: Instant,
        _sent: Instant,
        bytes: u64,
        app_limited: bool,
        rtt: &RttEstimator,
    ) {
        self.on_acked(bytes, rtt.get(), now, app_limited);
    }

    fn on_congestion_event(
        &mut self,
        _now: Instant,
        _sent: Instant,
        _is_persistent_congestion: bool,
        lost_bytes: u64,
    ) {
        // BBR-style: loss does not shrink the window. It only ends Startup (see `end_round`).
        self.round_lost_bytes = self.round_lost_bytes.saturating_add(lost_bytes);
    }

    fn on_mtu_update(&mut self, new_mtu: u16) {
        self.mtu = new_mtu as u64;
        self.cwnd = self.cwnd.max(self.mtu * 4);
    }

    fn window(&self) -> u64 {
        self.cwnd
            .max(self.mtu * self.config.min_window_packets.max(2))
    }

    fn metrics(&self) -> ControllerMetrics {
        let mut m = ControllerMetrics::default();
        m.congestion_window = self.window();
        m.pacing_rate = Some(self.max_bandwidth_bps as u64);
        m
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(self.clone())
    }

    fn initial_window(&self) -> u64 {
        self.config.initial_cwnd_packets * self.mtu
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

impl ControllerFactory for SciBbrConfig {
    fn build(self: Arc<Self>, now: Instant, current_mtu: u16) -> Box<dyn Controller> {
        Box::new(ScientificBbrController::new(self, now, current_mtu))
    }
}

#[derive(Debug, Clone)]
pub enum LinkType {
    Datacenter,
    Continental,
    Intercontinental,
}

#[derive(Debug, Clone)]
pub struct NetworkProfile {
    pub min_rtt: Duration,
    pub avg_rtt: Duration,
    pub jitter: Duration,
    pub estimated_bandwidth_mbps: f64,
    pub loss_rate: f64,
    pub suggested_initial_cwnd: u64,
    pub link_type: LinkType,
}

pub struct CongestionOracle;

impl CongestionOracle {
    pub async fn probe(
        endpoint: &crate::transport::SctEndpoint,
        target: SocketAddr,
    ) -> NetworkProfile {
        let mut samples = Vec::new();
        let mut bw_samples = Vec::new();
        let mut failures = 0_u32;
        for _ in 0..5_u32 {
            let server_name = if target.ip().is_loopback() {
                "localhost".to_string()
            } else {
                target.ip().to_string()
            };
            match endpoint.connect(target, &server_name).await {
                Ok(conn) => {
                    let rtt = conn.rtt();
                    samples.push(rtt);
                    let rtt_s = rtt.as_secs_f64().max(0.000_001);
                    let est_mbps = (conn.congestion_window() as f64 * 8.0 / 1_000_000.0) / rtt_s;
                    bw_samples.push(est_mbps);
                }
                Err(_) => failures += 1,
            }
        }
        let min_rtt = samples
            .iter()
            .copied()
            .min()
            .unwrap_or(Duration::from_millis(200));
        let avg_rtt = if samples.is_empty() {
            min_rtt
        } else {
            Duration::from_secs_f64(
                samples.iter().map(|d| d.as_secs_f64()).sum::<f64>() / samples.len() as f64,
            )
        };
        let jitter = if samples.len() < 2 {
            Duration::from_millis(0)
        } else {
            let mut diffs = Vec::new();
            for w in samples.windows(2) {
                let a = w[0].as_secs_f64();
                let b = w[1].as_secs_f64();
                diffs.push((a - b).abs());
            }
            Duration::from_secs_f64(diffs.iter().sum::<f64>() / diffs.len() as f64)
        };
        let estimated_bandwidth_mbps = if bw_samples.is_empty() {
            (1500.0 * 8.0 / 1_000_000.0) / avg_rtt.as_secs_f64().max(0.001) * 1024.0
        } else {
            bw_samples.iter().sum::<f64>() / bw_samples.len() as f64
        };
        let loss_rate = failures as f64 / 5.0;
        let suggested_initial_cwnd = 10 * 1200;
        let link_type = if avg_rtt < Duration::from_millis(10) {
            LinkType::Datacenter
        } else if avg_rtt < Duration::from_millis(80) {
            LinkType::Continental
        } else {
            LinkType::Intercontinental
        };
        NetworkProfile {
            min_rtt,
            avg_rtt,
            jitter,
            estimated_bandwidth_mbps,
            loss_rate,
            suggested_initial_cwnd,
            link_type,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_transitions_to_drain_and_probebw() {
        let cfg = Arc::new(SciBbrConfig::default());
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        assert_eq!(c.state, BbrState::Startup);
        let base = c.window();
        let now = Instant::now();
        for i in 0..8 {
            c.on_acked(
                1200 * 10,
                Duration::from_millis(80),
                now + Duration::from_millis(80 * (i + 1)),
                false,
            );
        }
        assert!(matches!(c.state, BbrState::Drain | BbrState::ProbeBw));
        assert!(c.window() >= base);
    }

    /// Many ACKs arrive back to back in one burst; the estimate must stay near the path rate.
    #[test]
    fn ack_bursts_do_not_inflate_bandwidth() {
        let cfg = Arc::new(SciBbrConfig::default());
        let start = Instant::now();
        let mut c = ScientificBbrController::new(cfg, start, 1200);
        let path_bps = 300_000_000_f64;
        let rtt = Duration::from_millis(50);
        for burst in 1..=100_u64 {
            let at = start + Duration::from_millis(10 * burst);
            let packets = (path_bps / 8.0 * 0.010 / 1200.0) as u64;
            for _ in 0..packets {
                c.on_acked(1200, rtt, at, false);
            }
        }
        let ratio = c.max_bandwidth_bps / path_bps;
        assert!((0.8..1.3).contains(&ratio), "ratio={ratio}");
        let bdp = path_bps / 8.0 * rtt.as_secs_f64();
        assert!((c.window() as f64) < bdp * 3.0, "window={}", c.window());
    }

    #[test]
    fn loss_threshold_bounds_the_window_after_a_lossy_round() {
        let cfg = Arc::new(SciBbrConfig {
            loss_threshold: 0.02,
            ..SciBbrConfig::default()
        });
        let t0 = Instant::now();
        let mut c = ScientificBbrController::new(cfg, t0, 1200);
        let rtt = Duration::from_millis(50);
        // Grow for a few rounds without loss.
        for r in 1..=6u32 {
            c.on_acked(1200 * 200, rtt, t0 + rtt * r, false);
        }
        let before = c.window();
        // A round with 20 % loss.
        c.on_congestion_event(t0, t0, false, 1200 * 50);
        c.on_acked(1200 * 200, rtt, t0 + rtt * 7, false);
        assert!(
            c.window() <= (before as f64 * 0.7) as u64 + 1200,
            "{} vs {}",
            c.window(),
            before
        );
    }

    #[test]
    fn min_window_packets_is_a_floor() {
        let cfg = Arc::new(SciBbrConfig {
            min_window_packets: 34,
            ..SciBbrConfig::default()
        });
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        c.cwnd = 1200 * 4;
        assert_eq!(c.window(), 1200 * 34);
        let mut d =
            ScientificBbrController::new(Arc::new(SciBbrConfig::default()), Instant::now(), 1200);
        d.cwnd = 1200;
        assert_eq!(d.window(), 1200 * 2);
    }

    #[test]
    fn loss_does_not_reduce_cwnd() {
        let cfg = Arc::new(SciBbrConfig::default());
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        c.on_acked(
            1200 * 20,
            Duration::from_millis(50),
            Instant::now() + Duration::from_millis(1),
            false,
        );
        let before = c.window();
        c.on_congestion_event(Instant::now(), Instant::now(), false, 64 * 1024);
        assert_eq!(before, c.window());
    }

    #[test]
    fn probe_benchmark_reaches_utilization_target_shape() {
        let cfg = Arc::new(SciBbrConfig::default());
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        let target_bps = 10_000_000_000_f64;
        let rtt = Duration::from_millis(100);
        let mut now = Instant::now();
        for _ in 0..40 {
            let bytes = ((target_bps / 8.0) * 0.1) as u64;
            now += Duration::from_millis(100);
            c.on_acked(bytes, rtt, now, false);
        }
        let utilization = c.max_bandwidth_bps / target_bps;
        assert!(utilization > 0.8, "utilization={utilization}");
        assert!(c.metrics().pacing_rate.unwrap_or_default() > 0);
    }

    #[test]
    fn app_limited_samples_do_not_stall_controller() {
        let cfg = Arc::new(SciBbrConfig::default());
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        let now = Instant::now();
        c.on_acked(1200 * 10, Duration::from_millis(80), now, true);
        c.on_acked(
            1200 * 10,
            Duration::from_millis(80),
            now + Duration::from_millis(100),
            false,
        );
        assert!(c.window() >= 1200 * 4);
        assert!(c.app_limited_samples >= 1);
    }

    #[test]
    fn rtt_variance_ewma_tracks_rtt_jitter() {
        let cfg = Arc::new(SciBbrConfig::default());
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        let mut now = Instant::now();
        for _ in 0..20 {
            c.on_acked(1200 * 8, Duration::from_millis(40), now, false);
            now += Duration::from_millis(50);
        }
        let low_var = c.rtt_variance;
        for _ in 0..20 {
            c.on_acked(1200 * 8, Duration::from_millis(120), now, false);
            now += Duration::from_millis(50);
        }
        assert!(
            c.rtt_variance > low_var,
            "variance should grow under RTT jitter: {} vs {}",
            c.rtt_variance,
            low_var
        );
    }

    #[test]
    fn time_window_evicts_stale_samples() {
        let cfg = Arc::new(SciBbrConfig::default());
        let mut c = ScientificBbrController::new(cfg, Instant::now(), 1200);
        let rtt = Duration::from_millis(50);

        // Schritt 1: 5 alte Samples mit hoher Bandwidth einspeisen (t=0)
        let t0 = Instant::now();
        for i in 0..5 {
            c.on_acked(
                125_000 * 100, // 100 MB/s — absichtlich hoch
                rtt,
                t0 + Duration::from_millis(i * 50),
                false,
            );
        }
        let stale_bw = c.max_bandwidth_bps;
        assert!(stale_bw > 0.0);

        // Schritt 2: Samples die älter als 10×rtt + 2s sind einfrieren lassen
        // Dann ein neues Sample mit sehr niedriger Bandwidth einspeisen
        let t_new = t0 + Duration::from_secs(3); // > 2s window
        c.on_acked(
            100, // winzige Bandwidth
            rtt, t_new, false,
        );

        // Der alte Hochspitzen-Wert muss jetzt aus dem Fenster gefallen sein
        assert!(
            c.max_bandwidth_bps < stale_bw,
            "Stale sample wurde nicht evicted: {} >= {}",
            c.max_bandwidth_bps,
            stale_bw
        );
    }
}
