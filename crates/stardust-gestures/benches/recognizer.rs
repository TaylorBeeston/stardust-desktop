//! Per-frame cost and allocations of recognition (no server needed; SYNTHETIC hands).
//!
//! `cargo bench --offline -p stardust-gestures --bench recognizer`
//!
//! A "frame" is what a consumer does once per display frame: one `Observed` sample per
//! tracked hand plus one `Tick`, pushed through `RecognizerCore` (kernel engine + profile
//! state), plus the rate-limited shared-profile poll. Allocations are counted by a global
//! allocator wrapper. The SUIS adapter is timed separately in the real renderer (the lab logs
//! `perf` events) because it needs live SUIS proxies.

use hand_gestures::synthetic::{self, PoseParams};
use hand_gestures::*;
use stardust_gestures::RecognizerCore;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

struct Counting;
static ALLOCS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(l.size() as u64, Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n as u64, Relaxed);
        unsafe { System.realloc(p, l, n) }
    }
}
#[global_allocator]
static A: Counting = Counting;

fn key(h: u64) -> TrackKey {
    TrackKey {
        stream: StreamId(1),
        epoch: SourceEpoch(1),
        hand: HandId(h),
    }
}

/// Pose for frame `i`: 0.5 s relaxed, 0.3 s pinch, 0.5 s relaxed, 1 s palm-up, repeating.
fn pose(i: u64) -> PoseParams {
    match i % 207 {
        0..45 => PoseParams::RELAXED,
        45..72 => PoseParams::PINCH,
        72..117 => PoseParams::RELAXED,
        _ => PoseParams::PALM_UP_OPEN,
    }
}

struct Result {
    name: &'static str,
    frames: u64,
    p50: Duration,
    p99: Duration,
    max: Duration,
    allocs_per_frame: f64,
    bytes_per_frame: f64,
    events: u64,
}

fn run(name: &'static str, hands: u64, frames: u64) -> Result {
    let dir = std::env::temp_dir().join(format!(
        "stardust-gestures-bench-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("revisions")).unwrap();
    let mut core = RecognizerCore::new(dir.clone());
    // pre-build inputs so sample construction is not measured
    let inputs: Vec<Vec<EngineInput>> = (0..frames)
        .map(|i| {
            let t = i as f64 * 1000.0 / 90.0; // 90 Hz
            let mut v: Vec<EngineInput> = (0..hands)
                .map(|h| {
                    EngineInput::Observed(synthetic::sample(
                        key(h + 1),
                        if h == 0 { Side::Right } else { Side::Left },
                        i + 1,
                        t,
                        SpaceEpoch(1),
                        pose(i + h * 50),
                    ))
                })
                .collect();
            v.push(EngineInput::Tick(SampleTime((t * 1e6) as u64)));
            v
        })
        .collect();
    let mut times = Vec::with_capacity(frames as usize);
    let mut events = 0u64;
    let warm = frames / 10;
    let (mut a0, mut b0) = (0, 0);
    let start = Instant::now();
    for (i, frame) in inputs.iter().enumerate() {
        if i as u64 == warm {
            a0 = ALLOCS.load(Relaxed);
            b0 = BYTES.load(Relaxed);
        }
        let t0 = Instant::now();
        let mut ev = core.poll_shared(start + Duration::from_secs_f64(i as f64 / 90.0));
        for f in core.push(frame) {
            ev.extend(f.gestures);
        }
        let dt = t0.elapsed();
        events += ev
            .iter()
            .filter(|e| e.transition == GestureTransition::Completed)
            .count() as u64;
        if i as u64 >= warm {
            times.push(dt);
        }
    }
    let measured = frames - warm;
    let allocs = ALLOCS.load(Relaxed) - a0;
    let bytes = BYTES.load(Relaxed) - b0;
    times.sort();
    let pct = |p: f64| times[((times.len() as f64 - 1.0) * p) as usize];
    std::fs::remove_dir_all(dir).ok();
    assert_eq!(core.rejected_inputs(), 0);
    Result {
        name,
        frames: measured,
        p50: pct(0.5),
        p99: pct(0.99),
        max: *times.last().unwrap(),
        allocs_per_frame: allocs as f64 / measured as f64,
        bytes_per_frame: bytes as f64 / measured as f64,
        events,
    }
}

fn main() {
    if std::env::var_os("ATTRIBUTION").is_some() {
        attribution();
        return;
    }
    let frames = std::env::var("FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(90 * 120); // 2 min at 90 Hz
    println!(
        "{:<26} {:>7} {:>9} {:>9} {:>9} {:>12} {:>12} {:>8}",
        "scenario", "frames", "p50", "p99", "max", "allocs/frame", "bytes/frame", "completed"
    );
    for (name, hands) in [("idle (Tick only)", 0), ("one hand", 1), ("two hands", 2)] {
        let r = run(name, hands, frames);
        println!(
            "{:<26} {:>7} {:>9.2?} {:>9.2?} {:>9.2?} {:>12.1} {:>12.0} {:>8}",
            r.name, r.frames, r.p50, r.p99, r.max, r.allocs_per_frame, r.bytes_per_frame, r.events
        );
        println!(
            "BENCH_JSON {{\"scenario\":\"{}\",\"frames\":{},\"p50_ns\":{},\"p99_ns\":{},\"max_ns\":{},\"allocs_per_frame\":{:.2},\"bytes_per_frame\":{:.0},\"completed\":{}}}",
            r.name,
            r.frames,
            r.p50.as_nanos(),
            r.p99.as_nanos(),
            r.max.as_nanos(),
            r.allocs_per_frame,
            r.bytes_per_frame,
            r.events
        );
    }
}

/// `ATTRIBUTION=1`: allocations of each step, to find where a frame's allocations come from.
fn attribution() {
    let s = EngineInput::Observed(synthetic::sample(
        key(1),
        Side::Right,
        1,
        0.0,
        SpaceEpoch(1),
        PoseParams::RELAXED,
    ));
    let a = ALLOCS.load(Relaxed);
    let c = s.clone();
    println!(
        "ATTR clone of one Observed input: {} allocs",
        ALLOCS.load(Relaxed) - a
    );
    drop(c);
    let mut e = Engine::new(Profile::starter());
    e.push(EngineInput::Observed(synthetic::sample(
        key(1),
        Side::Right,
        1,
        0.0,
        SpaceEpoch(1),
        PoseParams::RELAXED,
    )))
    .unwrap();
    let s2 = EngineInput::Observed(synthetic::sample(
        key(1),
        Side::Right,
        2,
        11.0,
        SpaceEpoch(1),
        PoseParams::RELAXED,
    ));
    let a = ALLOCS.load(Relaxed);
    let f = e.push(s2).unwrap();
    println!(
        "ATTR engine.push(Observed) incl. frame: {} allocs (poses {}, latches {}, why {})",
        ALLOCS.load(Relaxed) - a,
        f.poses.len(),
        f.latches.len(),
        f.why.len()
    );
    drop(f);
    let ad = stardust_gestures::adapter::SuisAdapter::new();
    let a = ALLOCS.load(Relaxed);
    let fp = ad.observed_fingerprint();
    println!(
        "ATTR adapter.observed_fingerprint(): {} allocs",
        ALLOCS.load(Relaxed) - a
    );
    drop(fp);
    let a = ALLOCS.load(Relaxed);
    let f = e.push(EngineInput::Tick(SampleTime(12_000_000))).unwrap();
    println!(
        "ATTR engine.push(Tick): {} allocs",
        ALLOCS.load(Relaxed) - a
    );
    drop(f);
}
