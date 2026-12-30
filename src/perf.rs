//! Opt-in launch latency telemetry (`PALETTE_PERF_LOG=1` or `--perf-log`).
//! Uses a fixed 256-entry ring buffer in RAM so logging never distorts hot-path timing,
//! flushing numeric-only CSV rows on clean exit without storing sensitive titles or paths.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const RING_CAP: usize = 256;

static PERF_ENABLED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchSample {
    pub session_id: u64,
    pub t1_win32_send_us: u64,
    pub t2_ui_recv_us: u64,
    pub t3_reset_us: u64,
    pub t4_pos_us: u64,
    pub t5_show_focus_us: u64,
    pub t6_first_render_us: u64,
    pub target_dpi: u32,
    pub same_dpi: u8,
    pub skill_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct PendingTrace {
    pub session_id: u64,
    pub t0: Instant,
    pub t1_win32_send_us: u64,
    pub t2_ui_recv_us: u64,
    pub t3_reset_us: u64,
    pub t4_pos_us: u64,
    pub t5_show_focus_us: u64,
    pub target_dpi: u32,
    pub same_dpi: u8,
    pub skill_count: usize,
}

#[derive(Default)]
struct PerfState {
    ring: VecDeque<LaunchSample>,
    pending: Option<PendingTrace>,
}

fn state() -> &'static Mutex<PerfState> {
    static STATE: OnceLock<Mutex<PerfState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(PerfState::default()))
}

pub fn init(force_flag: bool) {
    let env_on = std::env::var("PALETTE_PERF_LOG")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes" | "on"))
        .unwrap_or(false);
    if force_flag || env_on {
        PERF_ENABLED.store(true, Ordering::Relaxed);
    }
}

#[inline]
pub fn is_enabled() -> bool {
    PERF_ENABLED.load(Ordering::Relaxed)
}

#[inline]
pub fn elapsed_us(t0: Instant) -> u64 {
    t0.elapsed().as_micros().min(u64::MAX as u128) as u64
}

pub fn begin_render_trace(trace: PendingTrace) {
    if !is_enabled() {
        return;
    }
    if let Ok(mut guard) = state().lock() {
        guard.pending = Some(trace);
    }
}

pub fn record_show_focus_done(session_id: u64, show_focus_us: u64) {
    if !is_enabled() {
        return;
    }
    if let Ok(mut guard) = state().lock() {
        if let Some(pending) = guard.pending.as_mut()
            && pending.session_id == session_id
        {
            pending.t5_show_focus_us = show_focus_us;
        } else if let Some(last) = guard.ring.back_mut()
            && last.session_id == session_id
        {
            last.t5_show_focus_us = show_focus_us;
        }
    }
}

pub fn mark_first_render_done() {
    if !is_enabled() {
        return;
    }
    let Ok(mut guard) = state().lock() else {
        return;
    };
    let Some(pending) = guard.pending.take() else {
        return;
    };
    let sample = LaunchSample {
        session_id: pending.session_id,
        t1_win32_send_us: pending.t1_win32_send_us,
        t2_ui_recv_us: pending.t2_ui_recv_us,
        t3_reset_us: pending.t3_reset_us,
        t4_pos_us: pending.t4_pos_us,
        t5_show_focus_us: pending.t5_show_focus_us,
        t6_first_render_us: elapsed_us(pending.t0),
        target_dpi: pending.target_dpi,
        same_dpi: pending.same_dpi,
        skill_count: pending.skill_count,
    };
    push_sample(&mut guard.ring, sample);
}

fn push_sample(ring: &mut VecDeque<LaunchSample>, sample: LaunchSample) {
    if ring.len() >= RING_CAP {
        ring.pop_front();
    }
    ring.push_back(sample);
}

fn format_csv(samples: &[LaunchSample]) -> String {
    let mut out = String::from(
        "session_id,t1_win32_send_us,t2_ui_recv_us,t3_reset_us,t4_pos_us,t5_show_focus_us,t6_first_render_us,target_dpi,same_dpi,skill_count\n",
    );
    for s in samples {
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{}",
            s.session_id,
            s.t1_win32_send_us,
            s.t2_ui_recv_us,
            s.t3_reset_us,
            s.t4_pos_us,
            s.t5_show_focus_us,
            s.t6_first_render_us,
            s.target_dpi,
            s.same_dpi,
            s.skill_count
        );
    }
    out
}

fn default_perf_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local_app)
            .join("agent-skill-palette")
            .join("perf");
    }
    std::env::temp_dir()
}

pub fn flush_to_dir(dir: &Path) -> Option<PathBuf> {
    if !is_enabled() {
        return None;
    }
    let samples: Vec<LaunchSample> = {
        let mut guard = state().lock().ok()?;
        if guard.ring.is_empty() {
            return None;
        }
        guard.ring.drain(..).collect()
    };

    let _ = fs::create_dir_all(dir);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = dir.join(format!("asp-latency-{}-{stamp}.csv", std::process::id()));
    let csv = format_csv(&samples);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .ok()?;
    file.write_all(csv.as_bytes()).ok()?;
    Some(path)
}

pub fn flush_to_disk() -> Option<PathBuf> {
    flush_to_dir(&default_perf_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_retains_latest_256_and_formats_csv() {
        let mut ring = VecDeque::new();
        for i in 1..=300u64 {
            push_sample(
                &mut ring,
                LaunchSample {
                    session_id: i,
                    t1_win32_send_us: 100,
                    t2_ui_recv_us: 250,
                    t3_reset_us: 600,
                    t4_pos_us: 900,
                    t5_show_focus_us: 3200,
                    t6_first_render_us: 6100,
                    target_dpi: 96,
                    same_dpi: 1,
                    skill_count: 1955,
                },
            );
        }
        assert_eq!(ring.len(), 256);
        assert_eq!(ring.front().map(|s| s.session_id), Some(45));
        assert_eq!(ring.back().map(|s| s.session_id), Some(300));

        let slice: Vec<LaunchSample> = ring.iter().take(2).copied().collect();
        let csv = format_csv(&slice);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[0],
            "session_id,t1_win32_send_us,t2_ui_recv_us,t3_reset_us,t4_pos_us,t5_show_focus_us,t6_first_render_us,target_dpi,same_dpi,skill_count"
        );
        assert_eq!(lines[1], "45,100,250,600,900,3200,6100,96,1,1955");
    }
}
