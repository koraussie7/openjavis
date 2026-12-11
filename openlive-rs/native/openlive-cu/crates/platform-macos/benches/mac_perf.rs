//! Phase 1.4 benchmarks: input event latency, keycode lookup, and optional
//! window-capture latency (gated on screen-recording permission).
use criterion::{black_box, criterion_group, criterion_main, Criterion};
use openlive_cu_macos::input;
use openlive_cu_macos::capture;
use openlive_cu_core::protocol::Rect;

fn bench_input(c: &mut Criterion) {
    let mut g = c.benchmark_group("input");
    g.bench_function("keycode_lookup", |b| {
        b.iter(|| black_box(input::keycode(black_box("a"))));
    });
    // Pointer move does not require accessibility trust to *compute* a target,
    // but issuing events does; keep this a lookup/move bench only.
    g.bench_function("move_to", |b| {
        b.iter(|| { let _ = input::move_to(black_box((10.0, 10.0)), None); });
    });
    g.finish();
}

fn bench_capture(c: &mut Criterion) {
    // Requires Screen Recording permission; if not granted this is a no-op error.
    let frame = Rect { x: 0.0, y: 0.0, width: 800.0, height: 600.0 };
    c.bench_function("capture_window_800x600", |b| {
        b.iter(|| { let _ = capture::window(black_box(0), black_box(frame), black_box(1280)); });
    });
}

criterion_group!(benches, bench_input, bench_capture);
criterion_main!(benches);
