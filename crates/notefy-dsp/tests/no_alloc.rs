//! Real-time allocation-freedom proof for `PitchDetector::push_samples`, `push_stereo`, and `reset`.

use assert_no_alloc::assert_no_alloc;
#[cfg(debug_assertions)]
use assert_no_alloc::AllocDisabler;
use notefy_dsp::pitch::PitchDetector;
use std::f64::consts::PI;

#[cfg(debug_assertions)]
#[global_allocator]
static A: AllocDisabler = AllocDisabler;

fn make_sine(freq: f64, dur_sec: f64, rate: f32) -> Vec<f32> {
    let n = (dur_sec * rate as f64).round() as usize;
    let step = 2.0 * PI * freq / rate as f64;
    (0..n)
        .map(|i| (0.5 * (step * i as f64).sin()) as f32)
        .collect()
}

#[test]
fn push_samples_and_stereo_allocate_nothing() {
    let sr = 48_000.0;
    let a0 = make_sine(27.5, 5.0, sr);
    let a4 = make_sine(440.0, 5.0, sr);

    let mut detector = PitchDetector::new();
    detector.prepare(sr);

    let mut a0_voiced = 0u64;
    let mut a4_voiced = 0u64;

    assert_no_alloc(|| {
        // Exercise long-window mode over 5 s of A0 with mixed block sizes.
        let block_sizes = [0usize, 1, 64, 128, 256, 512, 1024];
        let mut offset = 0usize;
        let mut b = 0usize;
        while offset < a0.len() {
            let take = block_sizes[b % block_sizes.len()].min(a0.len() - offset);
            detector.push_samples(&a0[offset..offset + take], |est| {
                if est.is_voiced {
                    a0_voiced += 1;
                }
            });
            offset += take;
            b += 1;
        }

        // `reset()` must also never allocate.
        detector.reset();

        // Exercise short-window mode and stereo downmix over 5 s of A4.
        for chunk in a4.chunks(512) {
            detector.push_stereo(chunk, chunk, |est| {
                if est.is_voiced {
                    a4_voiced += 1;
                }
            });
        }
    });

    assert!(
        a0_voiced > 500,
        "expected voiced A0 frames, got {a0_voiced}"
    );
    assert!(
        a4_voiced > 500,
        "expected voiced A4 frames, got {a4_voiced}"
    );
}
