//! Lightweight startup, FPS, redraw-count, and process RSS memory telemetry.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Tracks startup milestones, rolling frame times, idle redraw proofs, and RAM RSS.
#[derive(Debug)]
pub struct Telemetry {
    process_start: Instant,
    window_ready_ms: Option<f64>,
    gpu_ready_ms: Option<f64>,
    first_frame_ms: Option<f64>,
    frame_times_ms: VecDeque<f32>,
    last_frame: Option<Instant>,
    pub total_frames: u64,
    pub redraw_requests: u64,
    pub last_draw_calls: u32,
    pub last_triangles: u64,
    pub adapter_label: String,
}

impl Telemetry {
    pub fn new(process_start: Instant) -> Self {
        Self {
            process_start,
            window_ready_ms: None,
            gpu_ready_ms: None,
            first_frame_ms: None,
            frame_times_ms: VecDeque::with_capacity(64),
            last_frame: None,
            total_frames: 0,
            redraw_requests: 0,
            last_draw_calls: 0,
            last_triangles: 0,
            adapter_label: "initializing...".to_string(),
        }
    }

    pub fn mark_window_ready(&mut self) {
        if self.window_ready_ms.is_none() {
            self.window_ready_ms = Some(self.elapsed_ms());
        }
    }

    pub fn mark_gpu_ready(&mut self, adapter_label: String) {
        self.adapter_label = adapter_label;
        if self.gpu_ready_ms.is_none() {
            self.gpu_ready_ms = Some(self.elapsed_ms());
        }
    }

    pub fn mark_frame_rendered(&mut self, frame_duration: Duration) {
        if self.first_frame_ms.is_none() {
            self.first_frame_ms = Some(self.elapsed_ms());
        }
        self.total_frames += 1;
        let ms = frame_duration.as_secs_f32() * 1000.0;
        if self.frame_times_ms.len() >= 60 {
            self.frame_times_ms.pop_front();
        }
        self.frame_times_ms.push_back(ms);
        self.last_frame = Some(Instant::now());
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.process_start.elapsed().as_secs_f64() * 1000.0
    }

    pub fn first_frame_ms(&self) -> Option<f64> {
        self.first_frame_ms
    }

    pub fn gpu_ready_ms(&self) -> Option<f64> {
        self.gpu_ready_ms
    }

    pub fn avg_frame_ms(&self) -> f32 {
        if self.frame_times_ms.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.frame_times_ms.iter().sum();
        sum / self.frame_times_ms.len() as f32
    }

    pub fn approx_fps(&self) -> f32 {
        let avg = self.avg_frame_ms();
        if avg > 0.001 { 1000.0 / avg } else { 0.0 }
    }
}

/// Returns the current process resident set size (working set) in MiB with zero crate dependencies.
#[cfg(windows)]
pub fn process_rss_mb() -> f64 {
    #[repr(C)]
    #[allow(non_snake_case)]
    struct ProcessMemoryCounters {
        cb: u32,
        PageFaultCount: u32,
        PeakWorkingSetSize: usize,
        WorkingSetSize: usize,
        QuotaPeakPagedPoolUsage: usize,
        QuotaPagedPoolUsage: usize,
        QuotaPeakNonPagedPoolUsage: usize,
        QuotaNonPagedPoolUsage: usize,
        PagefileUsage: usize,
        PeakPagefileUsage: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    let mut counters = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        PageFaultCount: 0,
        PeakWorkingSetSize: 0,
        WorkingSetSize: 0,
        QuotaPeakPagedPoolUsage: 0,
        QuotaPagedPoolUsage: 0,
        QuotaPeakNonPagedPoolUsage: 0,
        QuotaNonPagedPoolUsage: 0,
        PagefileUsage: 0,
        PeakPagefileUsage: 0,
    };

    // SAFETY: `GetCurrentProcess` returns the pseudo-handle for this process.
    let proc_handle = unsafe { GetCurrentProcess() };
    // SAFETY: `proc_handle` is valid and `counters` is a properly sized output buffer.
    let ok = unsafe { K32GetProcessMemoryInfo(proc_handle, &mut counters, counters.cb) };
    if ok != 0 {
        counters.WorkingSetSize as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

#[cfg(target_os = "linux")]
pub fn process_rss_mb() -> f64 {
    let Ok(text) = std::fs::read_to_string("/proc/self/statm") else {
        return 0.0;
    };
    let Some(pages) = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return 0.0;
    };
    (pages as f64 * 4096.0) / (1024.0 * 1024.0)
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn process_rss_mb() -> f64 {
    0.0
}
