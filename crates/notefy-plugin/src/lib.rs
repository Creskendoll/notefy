//! Notefy VST3 / CLAP / standalone audio plugin glue.

// Upstream nih-plug's VST3 export macro expands with a trailing semicolon.
#![allow(semicolon_in_expressions_from_non_local_macros)]

use nih_plug::prelude::*;
use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::{PitchFrame, MAX_VOICES};
use std::sync::Arc;

pub mod audition;
pub mod clip;
pub mod editor;
pub mod instruments;
pub mod params;
pub mod pipeline;
pub mod platform_drop;
pub mod settings;

use audition::AUDITION_RING_CAPACITY;
use params::NotefyParams;
use pipeline::{AudioShared, AUDIO_CAPTURE_RING_CAPACITY, RING_CAPACITY};

const INITIAL_SAMPLE_RATE: f32 = 48_000.0;

/// Linear ramp applied when the audition ring underruns or flushes, so the
/// last sample never steps straight to zero.
const AUDITION_FADE_SAMPLES: u32 = 64;

pub struct NotefyPlugin {
    params: Arc<NotefyParams>,
    shared: Arc<AudioShared>,
    detector: PitchDetector,
    producer: rtrb::Producer<PitchFrame>,
    consumer: Option<rtrb::Consumer<PitchFrame>>,
    audition_rx: rtrb::Consumer<f32>,
    audition_tx: Option<rtrb::Producer<f32>>,
    audio_capture_tx: rtrb::Producer<f32>,
    audio_capture_rx: Option<rtrb::Consumer<f32>>,
    last_audition_flush_epoch: u32,
    last_audition_sample: f32,
    audition_fade_remaining: u32,
    was_editor_open: bool,
}

impl Default for NotefyPlugin {
    fn default() -> Self {
        let (producer, consumer) = rtrb::RingBuffer::new(RING_CAPACITY);
        let (audition_tx, audition_rx) = rtrb::RingBuffer::new(AUDITION_RING_CAPACITY);
        let (audio_capture_tx, audio_capture_rx) =
            rtrb::RingBuffer::new(AUDIO_CAPTURE_RING_CAPACITY);
        Self {
            params: Arc::new(NotefyParams::default()),
            shared: Arc::new(AudioShared::new(INITIAL_SAMPLE_RATE)),
            detector: PitchDetector::new(),
            producer,
            consumer: Some(consumer),
            audition_rx,
            audition_tx: Some(audition_tx),
            audio_capture_tx,
            audio_capture_rx: Some(audio_capture_rx),
            last_audition_flush_epoch: 0,
            last_audition_sample: 0.0,
            audition_fade_remaining: 0,
            was_editor_open: false,
        }
    }
}

impl NotefyPlugin {
    /// Takes the UI-thread half of the audition ring so the editor can stream
    /// clicked-note samples to the audio thread.
    pub fn take_audition_tx(&mut self) -> Option<rtrb::Producer<f32>> {
        self.audition_tx.take()
    }

    /// Takes the UI-thread half of the live-audio capture ring (Wave 2 wiring).
    pub fn take_audio_capture_rx(&mut self) -> Option<rtrb::Consumer<f32>> {
        self.audio_capture_rx.take()
    }

    /// Called by `process()`. Runs analysis on the input, then mixes queued
    /// audition samples into the output (nih-plug has already copied input to output).
    fn process_buffer(&mut self, buffer: &mut Buffer) -> ProcessStatus {
        let is_open = self.params.editor_state.is_open();
        self.process_channels(buffer.as_slice(), is_open);
        if self.audition_rx.slots() > 0 || self.last_audition_sample.abs() > 1e-6 {
            ProcessStatus::KeepAlive
        } else {
            ProcessStatus::Normal
        }
    }

    /// Real-time-safe seam: capture first so the detector never hears the
    /// audition, then mix the ring regardless of editor/transport state.
    fn process_channels(&mut self, channels: &mut [&mut [f32]], editor_open: bool) {
        self.capture(channels, editor_open);
        self.mix_audition(channels);
    }

    /// Analysis step: skips when editor is closed or `Record` is disarmed, resets on
    /// reopen, and pushes estimates into the bounded ring without modifying samples.
    fn capture(&mut self, channels: &mut [&mut [f32]], editor_open: bool) {
        if self.shared.is_standalone() {
            return;
        }
        if !editor_open {
            self.was_editor_open = false;
            return;
        }

        if !self.was_editor_open {
            self.was_editor_open = true;
            self.detector.reset();
            self.shared.bump_epoch();
        }

        // Disarmed `Record` ignores all incoming audio; DAW transport state is irrelevant.
        // One lock-free atomic load per process() call.
        if !self.params.sync_transport.value() {
            return;
        }

        // Lock-free atomic reads once per process() call; never call ParamSetter on audio thread.
        self.detector
            .set_noise_gate_db(self.params.noise_gate_db.value());
        let voices = self.params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8;
        self.detector.set_max_voices(voices);

        let producer = &mut self.producer;
        let shared = &self.shared;
        let mut on_frame = |frame: PitchFrame| {
            if producer.push(frame).is_err() {
                shared.record_drop();
            }
        };

        match channels {
            [left, right, ..] => self.detector.push_stereo_poly(left, right, &mut on_frame),
            [mono] => self.detector.push_samples_poly(mono, &mut on_frame),
            [] => {}
        }

        // Lock-free mono downmix for live re-analysis; drop silently on full ring.
        match channels {
            [left, right, ..] => {
                for i in 0..left.len().min(right.len()) {
                    let _ = self.audio_capture_tx.push(0.5 * (left[i] + right[i]));
                }
            }
            [mono] => {
                for &s in mono.iter() {
                    let _ = self.audio_capture_tx.push(s);
                }
            }
            [] => {}
        }
    }

    /// Sum one queued audition sample per frame into every output channel.
    fn mix_audition(&mut self, channels: &mut [&mut [f32]]) {
        let epoch = self.shared.audition_flush_epoch();
        if epoch != self.last_audition_flush_epoch {
            self.last_audition_flush_epoch = epoch;
            while self.audition_rx.pop().is_ok() {}
            self.shared.acknowledge_audition_flush(epoch);
        }
        let n = channels.first().map_or(0, |channel| channel.len());
        for i in 0..n {
            let Ok(sample) = self.audition_rx.pop() else {
                if self.audition_fade_remaining == 0 && self.last_audition_sample.abs() > 1e-6 {
                    self.audition_fade_remaining = AUDITION_FADE_SAMPLES;
                }
                if self.audition_fade_remaining == 0 {
                    break;
                }
                // First fade sample repeats `last`, the last one is exactly zero.
                let gain =
                    (self.audition_fade_remaining - 1) as f32 / (AUDITION_FADE_SAMPLES - 1) as f32;
                self.audition_fade_remaining -= 1;
                let sample = self.last_audition_sample * gain;
                if self.audition_fade_remaining == 0 {
                    self.last_audition_sample = 0.0;
                }
                for channel in channels.iter_mut() {
                    if let Some(out) = channel.get_mut(i) {
                        *out += sample;
                    }
                }
                continue;
            };
            self.audition_fade_remaining = 0;
            self.last_audition_sample = sample;
            for channel in channels.iter_mut() {
                if let Some(out) = channel.get_mut(i) {
                    *out += sample;
                }
            }
        }
    }

    /// Shared by `Plugin::initialize()` and unit tests. Re-applies `noise_gate_db`
    /// and `max_voices` right after `prepare()` because `prepare()` resets the detector.
    fn prepare_detector(&mut self, sample_rate: f32) {
        self.detector.prepare(sample_rate);
        self.detector
            .set_noise_gate_db(self.params.noise_gate_db.value());
        let voices = self.params.max_voices.value().clamp(1, MAX_VOICES as i32) as u8;
        self.detector.set_max_voices(voices);
        self.shared.set_sample_rate(sample_rate);
        self.shared.bump_epoch();
    }

    #[cfg(test)]
    pub(crate) fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.process_channels(&mut [l, r], true);
    }
}

impl Plugin for NotefyPlugin {
    const NAME: &'static str = "Notefy";
    const VENDOR: &'static str = "Notefy";
    const URL: &'static str = "https://github.com/Creskendoll/notefy";
    const EMAIL: &'static str = "info@example.com";

    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        let consumer = self.consumer.take()?;
        let audition_tx = self.take_audition_tx()?;
        let audio_capture_rx = self.take_audio_capture_rx()?;
        editor::create(
            self.params.clone(),
            self.shared.clone(),
            consumer,
            audition_tx,
            audio_capture_rx,
        )
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.shared
            .set_standalone(context.plugin_api() == PluginApi::Standalone);
        self.prepare_detector(buffer_config.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.detector.reset();
        self.shared.bump_epoch();
    }

    /// Capture the input, then mix queued audition samples into the output.
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.process_buffer(buffer)
    }
}

impl ClapPlugin for NotefyPlugin {
    const CLAP_ID: &'static str = "dev.notefy.notefy";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Real-time monophonic & polyphonic note visualizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Analyzer,
        ClapFeature::Utility,
    ];
}

impl Vst3Plugin for NotefyPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"NotefyNotePlugin";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Tools,
        Vst3SubCategory::Analyzer,
    ];
}

nih_export_vst3!(NotefyPlugin);
nih_export_clap!(NotefyPlugin);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::UiPipeline;
    use assert_no_alloc::assert_no_alloc;
    use std::f32::consts::TAU;

    #[test]
    fn default_constructs() {
        let _plugin = NotefyPlugin::default();
    }

    #[test]
    fn params_are_exposed() {
        let plugin = NotefyPlugin::default();
        let _params: Arc<dyn Params> = plugin.params();
    }

    #[test]
    fn plugin_categories_map_to_fl_studio_misc() {
        // FL Studio groups VST3 Tools as Misc (like Tuner/Edison); Analyzer alone is
        // "not selectable as insert". Tools first so hosts pick the Misc folder.
        assert!(NotefyPlugin::VST3_SUBCATEGORIES.contains(&Vst3SubCategory::Fx));
        assert!(NotefyPlugin::VST3_SUBCATEGORIES.contains(&Vst3SubCategory::Tools));
        assert!(NotefyPlugin::VST3_SUBCATEGORIES.contains(&Vst3SubCategory::Analyzer));
        assert_eq!(
            NotefyPlugin::VST3_SUBCATEGORIES[1],
            Vst3SubCategory::Tools,
            "Tools must precede Analyzer for Misc folder priority"
        );
        assert!(NotefyPlugin::CLAP_FEATURES.contains(&ClapFeature::AudioEffect));
        assert!(NotefyPlugin::CLAP_FEATURES.contains(&ClapFeature::Analyzer));
        assert!(NotefyPlugin::CLAP_FEATURES.contains(&ClapFeature::Utility));
    }

    #[test]
    fn audio_io_layouts_are_stereo_and_mono() {
        let layouts = NotefyPlugin::AUDIO_IO_LAYOUTS;
        assert_eq!(layouts.len(), 2);
        assert_eq!(layouts[0].main_input_channels.unwrap().get(), 2);
        assert_eq!(layouts[0].main_output_channels.unwrap().get(), 2);
        assert_eq!(layouts[1].main_input_channels.unwrap().get(), 1);
        assert_eq!(layouts[1].main_output_channels.unwrap().get(), 1);
    }

    #[test]
    fn editor_closed_skips_detection_and_reopen_bumps_epoch() {
        let mut plugin = NotefyPlugin::default();
        plugin.detector.prepare(48_000.0);
        let mut l = vec![0.5f32; 512];
        let mut r = vec![0.5f32; 512];
        let epoch0 = plugin.shared.epoch();

        // Editor closed: detector does not run and samples stay bit-identical.
        plugin.process_channels(&mut [&mut l, &mut r], false);
        assert_eq!(plugin.detector.samples_processed(), 0);
        assert_eq!(plugin.shared.epoch(), epoch0);

        // Editor opens: epoch bumps once and detector runs.
        plugin.process_channels(&mut [&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 1);
        assert_eq!(plugin.detector.samples_processed(), 512);

        // Staying open does not bump epoch again.
        plugin.process_channels(&mut [&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 1);
        assert_eq!(plugin.detector.samples_processed(), 1024);

        // Close then reopen resets detector and bumps epoch.
        plugin.process_channels(&mut [&mut l, &mut r], false);
        plugin.process_channels(&mut [&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 2);
        assert_eq!(plugin.detector.samples_processed(), 512);
    }

    #[test]
    fn process_channels_armed_record_captures() {
        let mut plugin = NotefyPlugin {
            params: Arc::new(NotefyParams::default().with_sync_transport(true)),
            ..Default::default()
        };
        plugin.detector.prepare(48_000.0);
        let mut l = vec![0.5f32; 512];
        let mut r = vec![0.5f32; 512];
        let epoch0 = plugin.shared.epoch();

        // Armed `Record`: the paused transport no longer gates capture.
        plugin.process_channels(&mut [&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 1);
        assert_eq!(plugin.detector.samples_processed(), 512);

        plugin.process_channels(&mut [&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 1);
        assert_eq!(plugin.detector.samples_processed(), 1024);
    }

    #[test]
    fn process_channels_disarmed_record_skips_capture() {
        let mut plugin = NotefyPlugin {
            params: Arc::new(NotefyParams::default().with_sync_transport(false)),
            ..Default::default()
        };
        plugin.detector.prepare(48_000.0);
        let mut rx = plugin.take_audio_capture_rx().unwrap();
        let mut l = vec![0.5f32; 512];
        let mut r = vec![0.5f32; 512];
        let epoch0 = plugin.shared.epoch();

        plugin.process_channels(&mut [&mut l, &mut r], true);
        plugin.process_channels(&mut [&mut l, &mut r], true);

        assert_eq!(plugin.shared.epoch(), epoch0 + 1, "open still bumps once");
        assert_eq!(plugin.detector.samples_processed(), 0);
        assert!(rx.pop().is_err(), "disarmed Record must not capture audio");
    }

    #[test]
    fn process_block_10s_passthrough_and_rt_safe() {
        let sample_rate = 48_000.0f32;
        let mut plugin = NotefyPlugin {
            params: Arc::new(NotefyParams::default().with_sync_transport(true)),
            ..Default::default()
        };
        plugin.detector.prepare(sample_rate);
        plugin.shared.set_sample_rate(sample_rate);
        let mut consumer = plugin.consumer.take().unwrap();

        let total_samples = 48_000 * 10;
        let block_size = 512;
        let mut l = vec![0.0f32; block_size];
        let mut r = vec![0.0f32; block_size];
        let mut orig_l = vec![0.0f32; block_size];
        let mut orig_r = vec![0.0f32; block_size];

        let mut received = 0usize;
        let mut captured = 0usize;
        let mut capture_rx = plugin.take_audio_capture_rx().unwrap();
        let mut audition_tx = plugin.take_audition_tx().unwrap();
        let mut flushed = false;
        let mut sample_idx = 0usize;
        let mut passthrough_mismatch = false;
        // Preallocated; wrap the whole block loop so any allocation (in nih_plug's
        // installed global allocator) aborts here in debug builds.
        assert_no_alloc(|| {
            while sample_idx < total_samples {
                let n = (total_samples - sample_idx).min(block_size);
                // Switch between A0 (long window) and A4 (short window) mid-way.
                let freq = if sample_idx < total_samples / 2 {
                    27.5
                } else {
                    440.0
                };
                for i in 0..n {
                    let t = (sample_idx + i) as f32 / sample_rate;
                    let s = 0.6 * (TAU * freq * t).sin();
                    l[i] = s;
                    r[i] = s * 0.9;
                    orig_l[i] = l[i];
                    orig_r[i] = r[i];
                }
                if sample_idx >= 24_000 && !flushed {
                    // Queue audition then bump: next mix flushes it, output stays bit-identical.
                    for _ in 0..32 {
                        let _ = audition_tx.push(0.2f32);
                    }
                    plugin.shared.bump_audition_flush();
                    flushed = true;
                }
                plugin.process_channels(&mut [&mut l[..n], &mut r[..n]], true);

                // Audio output must stay bit-identical to input.
                for i in 0..n {
                    if l[i].to_bits() != orig_l[i].to_bits()
                        || r[i].to_bits() != orig_r[i].to_bits()
                    {
                        passthrough_mismatch = true;
                    }
                }

                // Drain ring for the first 8 s; leave undrained for the last 2 s to exercise drop counting.
                if sample_idx < 48_000 * 8 {
                    while consumer.pop().is_ok() {
                        received += 1;
                    }
                }
                while capture_rx.pop().is_ok() {
                    captured += 1;
                }
                sample_idx += n;
            }
        });

        assert!(!passthrough_mismatch, "processed audio differs from input");
        assert!(received > 1000, "expected >1000 estimates, got {received}");
        assert!(
            captured > 1000,
            "expected >1000 captured samples, got {captured}"
        );
        assert!(flushed, "audition flush never exercised");
        assert_eq!(
            plugin.last_audition_flush_epoch,
            plugin.shared.audition_flush_epoch()
        );
        assert!(
            plugin.shared.dropped_frames() > 0,
            "expected ring overflow drop count when consumer stops draining"
        );
    }

    #[test]
    fn capture_pushes_mono_samples_and_skips_when_standalone_or_closed() {
        let mut plugin = NotefyPlugin::default();
        plugin.prepare_detector(48_000.0);
        let mut rx = plugin.take_audio_capture_rx().unwrap();
        assert!(plugin.take_audio_capture_rx().is_none());

        // Stereo: mono downmix 0.5 * (L + R).
        let mut l = vec![0.2f32, -0.4, 1.0, 0.0];
        let mut r = vec![0.6f32, 0.4, -1.0, 0.5];
        plugin.process_channels(&mut [&mut l, &mut r], true);
        let got: Vec<f32> = std::iter::from_fn(|| rx.pop().ok()).collect();
        assert_eq!(got, vec![0.4, 0.0, 0.0, 0.25]);

        // Mono: sample pushed verbatim.
        let mut mono = vec![0.1f32, -0.2, 0.3];
        plugin.process_channels(&mut [&mut mono], true);
        let got: Vec<f32> = std::iter::from_fn(|| rx.pop().ok()).collect();
        assert_eq!(got, vec![0.1, -0.2, 0.3]);

        // Editor closed: nothing captured.
        let mut l = vec![0.5f32; 4];
        let mut r = vec![0.5f32; 4];
        plugin.process_channels(&mut [&mut l, &mut r], false);
        assert!(rx.pop().is_err(), "closed editor must not capture");

        // Standalone: nothing captured.
        plugin.shared.set_standalone(true);
        plugin.process_channels(&mut [&mut l, &mut r], true);
        assert!(rx.pop().is_err(), "standalone must not capture");
    }

    #[test]
    fn mix_audition_flushes_ring_on_epoch_bump() {
        let mut plugin = NotefyPlugin::default();
        let mut tx = plugin.take_audition_tx().unwrap();
        let queued = [0.5f32, -0.5, 0.25, -0.25];
        for &s in &queued {
            tx.push(s).unwrap();
        }

        // No bump yet: queued samples mix normally (editor closed, mix still runs).
        let mut l = vec![0.0f32; queued.len()];
        let mut r = vec![0.0f32; queued.len()];
        plugin.process_channels(&mut [&mut l, &mut r], false);
        assert_eq!(l, queued);
        assert_eq!(r, queued);

        // Bump: queued samples are drained, then the last sample fades out
        // instead of stepping straight to zero.
        for &s in &queued {
            tx.push(s).unwrap();
        }
        plugin.shared.bump_audition_flush();
        let mut l = vec![0.0f32; queued.len()];
        let mut r = vec![0.0f32; queued.len()];
        plugin.process_channels(&mut [&mut l, &mut r], false);
        assert_eq!(l[0], queued[3], "flush must not step hard to zero");
        assert!(l.iter().all(|sample| sample.abs() <= queued[3].abs()));
        assert!(l.windows(2).all(|pair| pair[1].abs() <= pair[0].abs()));
        assert_eq!(l, r);

        // After flush, new samples mix again.
        for &s in &queued {
            tx.push(s).unwrap();
        }
        let mut l = vec![0.0f32; queued.len()];
        let mut r = vec![0.0f32; queued.len()];
        plugin.process_channels(&mut [&mut l, &mut r], false);
        assert_eq!(l, queued);
        assert_eq!(r, queued);
    }

    #[test]
    fn mix_audition_fades_out_on_underrun_without_a_step() {
        let mut plugin = NotefyPlugin::default();
        let mut tx = plugin.take_audition_tx().unwrap();
        let queued = [0.5f32, -0.5, 0.25];
        for &s in &queued {
            tx.push(s).unwrap();
        }
        let mut l = vec![0.0f32; 128];
        let mut r = vec![0.0f32; 128];

        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], false));

        assert_eq!(&l[..queued.len()], &queued);
        assert_eq!(l[3], queued[2], "underrun must continue the last sample");
        let fade_end = 3 + AUDITION_FADE_SAMPLES as usize;
        assert!(l[3..fade_end]
            .windows(2)
            .all(|pair| pair[1].abs() <= pair[0].abs()));
        assert_eq!(l[fade_end - 1], 0.0);
        assert!(l[fade_end..].iter().all(|sample| *sample == 0.0));
        assert_eq!(l, r);
        assert_eq!(plugin.last_audition_sample, 0.0);
    }

    #[test]
    fn process_buffer_keeps_alive_while_audition_queued_or_fading() {
        let mut plugin = NotefyPlugin::default();
        let mut tx = plugin.take_audition_tx().unwrap();
        for sample in [0.5f32, -0.5, 0.25, -0.25] {
            tx.push(sample).unwrap();
        }

        let mut channels = vec![vec![0.0f32; 4]; 2];
        let mut buffer = buffer_from(&mut channels);
        assert_eq!(plugin.process_buffer(&mut buffer), ProcessStatus::KeepAlive);

        // Ring is empty, but the fade tail is still audible.
        let mut channels = vec![vec![0.0f32; 8]; 2];
        let mut buffer = buffer_from(&mut channels);
        assert_eq!(plugin.process_buffer(&mut buffer), ProcessStatus::KeepAlive);

        let mut channels = vec![vec![0.0f32; AUDITION_FADE_SAMPLES as usize]; 2];
        let mut buffer = buffer_from(&mut channels);
        assert_eq!(plugin.process_buffer(&mut buffer), ProcessStatus::Normal);

        let mut channels = vec![vec![0.0f32; 4]; 2];
        let mut buffer = buffer_from(&mut channels);
        assert_eq!(plugin.process_buffer(&mut buffer), ProcessStatus::Normal);
    }

    #[test]
    fn editor_closed_process_allocates_nothing() {
        let mut plugin = NotefyPlugin::default();
        let mut channels: Vec<Vec<f32>> = vec![vec![0.3; 512], vec![0.3; 512]];
        let mut buffer = buffer_from(&mut channels);

        let status = assert_no_alloc(|| plugin.process_buffer(&mut buffer));

        assert_eq!(status, ProcessStatus::Normal);
        assert_eq!(plugin.detector.samples_processed(), 0);
    }

    #[test]
    fn standalone_skips_live_capture_and_allocates_nothing() {
        let mut plugin = NotefyPlugin::default();
        plugin.prepare_detector(48_000.0);
        plugin.shared.set_standalone(true);
        let mut consumer = plugin.consumer.take().unwrap();
        let mut l = vec![0.5f32; 512];
        let mut r = vec![0.5f32; 512];

        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], true));

        assert_eq!(plugin.detector.samples_processed(), 0);
        assert!(consumer.pop().is_err(), "standalone must not emit frames");
    }

    #[test]
    fn standalone_still_mixes_audition_alloc_free() {
        let mut plugin = NotefyPlugin::default();
        plugin.shared.set_standalone(true);
        let mut tx = plugin.take_audition_tx().unwrap();
        let audition = [0.1f32, -0.2, 0.3, -0.4];
        for sample in audition {
            tx.push(sample).unwrap();
        }
        let mut l = vec![0.0f32; audition.len()];
        let mut r = vec![0.0f32; audition.len()];

        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], true));

        assert_eq!(l, audition);
        assert_eq!(r, audition);
        assert_eq!(plugin.detector.samples_processed(), 0);
    }

    #[test]
    fn armed_record_paused_process_allocates_nothing() {
        let mut plugin = NotefyPlugin {
            params: Arc::new(NotefyParams::default().with_sync_transport(true)),
            ..Default::default()
        };
        plugin.prepare_detector(48_000.0);
        let mut l = vec![0.3f32; 512];
        let mut r = vec![0.3f32; 512];

        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], true));

        assert_eq!(plugin.detector.samples_processed(), 512);
    }

    #[test]
    fn disarmed_record_process_allocates_nothing() {
        let mut plugin = NotefyPlugin {
            params: Arc::new(NotefyParams::default().with_sync_transport(false)),
            ..Default::default()
        };
        plugin.prepare_detector(48_000.0);
        let mut l = vec![0.3f32; 512];
        let mut r = vec![0.3f32; 512];

        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], true));

        assert_eq!(plugin.detector.samples_processed(), 0);
    }

    #[test]
    fn audition_audio_thread_mix_is_alloc_free() {
        let mut plugin = NotefyPlugin::default();
        plugin.detector.prepare(48_000.0);
        let mut tx = plugin.take_audition_tx().unwrap();

        const N: usize = 1024;
        let mut l = vec![0.5f32; N];
        let mut r = vec![-0.25f32; N];
        // Build the audition buffer before entering the real-time section.
        let audition: Vec<f32> = (0..N).map(|i| (i as f32 * 0.01).sin() * 0.2).collect();
        for &sample in &audition {
            tx.push(sample).unwrap();
        }

        // Editor closed and transport paused: queued audio must still mix in.
        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], false));

        for (i, &sample) in audition.iter().enumerate() {
            assert!((l[i] - (0.5 + sample)).abs() < 1e-6, "left[{i}] = {}", l[i]);
            assert!(
                (r[i] - (-0.25 + sample)).abs() < 1e-6,
                "right[{i}] = {}",
                r[i]
            );
        }
    }

    #[test]
    fn clicking_note_triggers_audition_through_process_channels() {
        use crate::clip::{AnalyzedClip, LoadedClip};
        use notefy_dsp::NoteEvent;

        const BLOCK: usize = 1024;

        /// Full click path: `UiPipeline` renders -> ring -> `process_channels` output.
        fn render(event: NoteEvent, clip: Option<LoadedClip>) -> (Vec<f32>, Vec<f32>) {
            let mut plugin = NotefyPlugin::default();
            plugin.detector.prepare(48_000.0);
            let mut pipe = UiPipeline::new(plugin.consumer.take().unwrap(), &plugin.shared);
            pipe.set_audition_tx(plugin.take_audition_tx().unwrap());
            if let Some(clip) = clip {
                pipe.load_analyzed_clip(AnalyzedClip {
                    clip: clip.into(),
                    events: vec![event],
                    duration_sec: 1.0,
                });
            }
            pipe.trigger_audition(event, &plugin.shared);
            assert!(pipe.pump_audition(&plugin.shared));

            let mut l = vec![0.0f32; BLOCK];
            let mut r = vec![0.0f32; BLOCK];
            // Audio thread acknowledges stale-ring drain before new samples are queued.
            plugin.process_channels(&mut [&mut l, &mut r], false);
            assert_eq!(l, vec![0.0; BLOCK]);
            pipe.pump_audition(&plugin.shared);
            l.fill(0.0);
            r.fill(0.0);
            // Editor closed and transport paused: audition audio still mixes in.
            plugin.process_channels(&mut [&mut l, &mut r], false);
            (l, r)
        }

        let event = NoteEvent {
            id: 1,
            midi: 69,
            start_sec: 0.0,
            end_sec: 0.5,
            avg_cents: 3.0,
            confidence: 0.9,
            is_active: false,
        };

        // No clip: the synthesized reference tone reaches the output.
        let (l, r) = render(event, None);
        assert!(
            l.iter().any(|s| s.abs() > 0.01),
            "no synthesized audition audio"
        );
        assert_eq!(l, r, "audition must be mixed into every channel");

        // Loaded clip: the note still plays as an isolated synthesized tone.
        let clip = LoadedClip {
            name: "clip.wav".to_owned(),
            sample_rate: 48_000.0,
            samples: vec![1.0; 48_000],
        };
        let (l, r) = render(event, Some(clip));
        assert!(l.iter().any(|s| *s < -0.05));
        assert!(l.iter().any(|s| *s > 0.05));
        assert!(l.iter().all(|s| s.abs() <= 0.2 + 1e-6));
        assert_eq!(l, r, "audition must be mixed into every channel");
    }

    #[test]
    fn reset_bumps_epoch_and_restarts_detector() {
        let mut plugin = NotefyPlugin::default();
        plugin.detector.prepare(48_000.0);
        let mut l = vec![0.5f32; 256];
        let mut r = vec![0.5f32; 256];
        plugin.process_block(&mut l, &mut r);
        assert_eq!(plugin.detector.samples_processed(), 256);

        let epoch = plugin.shared.epoch();
        plugin.reset();
        assert_eq!(plugin.shared.epoch(), epoch + 1);
        assert_eq!(plugin.detector.samples_processed(), 0);
    }

    #[test]
    fn sample_rate_change_reinitializes_pipeline() {
        const BLOCK: usize = 512;
        let mut plugin = NotefyPlugin::default();
        let consumer = plugin.consumer.take().unwrap();
        let mut pipe = UiPipeline::new(consumer, &plugin.shared);
        let mut l = vec![0.0f32; BLOCK];
        let mut r = vec![0.0f32; BLOCK];

        let mut expected_now = 0.0f64;
        for rate in [48_000.0f32, 96_000.0] {
            plugin.detector.prepare(rate);
            plugin.shared.set_sample_rate(rate);
            plugin.shared.bump_epoch();
            pipe.pump(&plugin.shared);

            for block in 0..(rate as usize / BLOCK) {
                for i in 0..BLOCK {
                    let t = (block * BLOCK + i) as f32 / rate;
                    let s = 0.6 * (TAU * 440.0 * t).sin();
                    l[i] = s;
                    r[i] = s;
                }
                plugin.process_block(&mut l, &mut r);
                pipe.pump(&plugin.shared);
            }

            // Each rate contributes ~1 s; epoch bumps continue from the playhead.
            expected_now += 1.0;
            let snap = pipe.snapshot();
            assert!(snap.active_note.is_some(), "no note detected at {rate} Hz");
            assert!(!snap.events.is_empty());
            assert!(
                (expected_now - 0.15..=expected_now + 0.15).contains(&snap.now_sec),
                "stale playhead at {rate} Hz: {}",
                snap.now_sec
            );
        }
    }

    fn buffer_from(channels: &mut [Vec<f32>]) -> Buffer<'_> {
        let num_samples = channels.first().map_or(0, Vec::len);
        let mut buffer = Buffer::default();
        unsafe {
            buffer.set_slices(num_samples, |slices| {
                *slices = channels.iter_mut().map(|c| c.as_mut_slice()).collect();
            });
        }
        buffer
    }

    fn assert_passthrough(channels: &mut [Vec<f32>]) {
        let expected: Vec<Vec<u32>> = channels
            .iter()
            .map(|channel| channel.iter().map(|s| s.to_bits()).collect())
            .collect();
        let mut plugin = NotefyPlugin::default();
        plugin.detector.prepare(48_000.0);
        // Editor open so the detector actually runs; passthrough must still be bit-exact.
        let mut slices: Vec<&mut [f32]> = channels.iter_mut().map(Vec::as_mut_slice).collect();
        plugin.process_channels(&mut slices, true);
        drop(slices);

        for (channel, expected_bits) in channels.iter().zip(expected) {
            let actual: Vec<u32> = channel.iter().map(|s| s.to_bits()).collect();
            assert_eq!(actual, expected_bits);
        }
    }

    #[test]
    fn stereo_passthrough_is_bit_exact() {
        let mut channels: Vec<Vec<f32>> = vec![
            (0..128).map(|i| i as f32 * 0.01 - 0.64).collect(),
            (0..128).map(|i| 0.25 - i as f32 * 0.003).collect(),
        ];
        assert_passthrough(&mut channels);
    }

    #[test]
    fn mono_passthrough_is_bit_exact() {
        let mut channels: Vec<Vec<f32>> = vec![(0..128).map(|i| i as f32 * -0.02 + 0.5).collect()];
        assert_passthrough(&mut channels);
    }

    #[test]
    fn empty_block_is_noop() {
        let mut channels: Vec<Vec<f32>> = vec![Vec::new(), Vec::new()];
        let mut plugin = NotefyPlugin::default();
        let mut buffer = buffer_from(&mut channels);
        assert!(buffer.is_empty());
        assert_eq!(plugin.process_buffer(&mut buffer), ProcessStatus::Normal);
        assert!(buffer.is_empty());
    }

    #[test]
    fn empty_block_with_editor_open_is_noop() {
        let mut channels: Vec<Vec<f32>> = vec![Vec::new(), Vec::new()];
        assert_passthrough(&mut channels);
    }

    #[test]
    fn large_block_is_noop() {
        let mut channels: Vec<Vec<f32>> = vec![
            (0..4096).map(|i| i as f32 * 0.0001 - 0.2).collect(),
            (0..4096).map(|i| 0.9 - i as f32 * 0.0002).collect(),
        ];
        assert_passthrough(&mut channels);
    }

    #[test]
    fn large_buffer_process_is_allocation_free() {
        let mut plugin = NotefyPlugin::default();
        plugin.prepare_detector(48_000.0);
        let mut l = vec![0.0f32; 4096];
        let mut r = vec![0.0f32; 4096];

        assert_no_alloc(|| plugin.process_channels(&mut [&mut l, &mut r], true));

        assert_eq!(plugin.detector.samples_processed(), 4096);
        assert!(l.iter().all(|sample| *sample == 0.0));
        assert!(r.iter().all(|sample| *sample == 0.0));
    }

    #[test]
    fn initialize_preserves_noise_gate_param() {
        use crate::params::AccidentalStyleParam;

        let sample_rate = 48_000.0f32;
        let mut plugin = NotefyPlugin::default();
        let mut consumer = plugin.consumer.take().unwrap();

        // Set Noise Gate to -30 dB before initialize (prepare() resets detector gate to -50 dB).
        plugin.params = Arc::new(NotefyParams::with_test_values(
            -30.0,
            0.60,
            440.0,
            40.0,
            AccidentalStyleParam::Sharps,
        ));
        plugin.prepare_detector(sample_rate);
        assert!(plugin.shared.epoch() >= 1);

        // Feed ~100 ms of a -40 dBFS (RMS) 440 Hz sine: amplitude = 10^(-40/20) * sqrt(2) ~= 0.01414.
        let amp = 10.0f32.powf(-40.0 / 20.0) * std::f32::consts::SQRT_2;
        let n = 4800;
        let mut l: Vec<f32> = (0..n)
            .map(|i| amp * (TAU * 440.0 * i as f32 / sample_rate).sin())
            .collect();
        let mut r = l.clone();

        // Push directly through detector first (before process_channels re-applies gate) to prove
        // prepare_detector() itself re-applied -30 dB right after prepare().
        let mut init_voiced = 0usize;
        plugin.detector.push_stereo(&l, &r, |est| {
            if est.is_voiced {
                init_voiced += 1;
            }
        });
        assert_eq!(
            init_voiced, 0,
            "gate -30 dB must survive prepare_detector() on a -40 dBFS tone"
        );

        // Now lower gate to -50 dB and feed through process_block: tone must become voiced.
        plugin.params = Arc::new(NotefyParams::with_test_values(
            -50.0,
            0.60,
            440.0,
            40.0,
            AccidentalStyleParam::Sharps,
        ));
        plugin.process_block(&mut l, &mut r);
        let mut voiced_after = 0usize;
        while let Ok(frame) = consumer.pop() {
            if frame.voice_count > 0 {
                voiced_after += 1;
            }
        }
        assert!(
            voiced_after > 0,
            "lowering noise_gate to -50 dB must allow -40 dBFS tone to be voiced"
        );
    }

    #[test]
    fn buffer_size_sweep_produces_continuous_estimates() {
        let sample_rate = 48_000.0f32;
        let mut plugin = NotefyPlugin::default();
        plugin.prepare_detector(sample_rate);
        let mut consumer = plugin.consumer.take().unwrap();

        let sizes = [0usize, 64, 256, 1024, 4096, 64, 256, 1024, 4096];
        let mut sample_idx = 0usize;
        let mut last_ts = 0u64;
        let mut voiced = 0usize;

        for &sz in &sizes {
            let mut l: Vec<f32> = (0..sz)
                .map(|i| 0.5 * (TAU * 440.0 * (sample_idx + i) as f32 / sample_rate).sin())
                .collect();
            let mut r = l.clone();
            let orig_l: Vec<u32> = l.iter().map(|s| s.to_bits()).collect();
            let orig_r: Vec<u32> = r.iter().map(|s| s.to_bits()).collect();

            plugin.process_block(&mut l, &mut r);

            assert_eq!(l.iter().map(|s| s.to_bits()).collect::<Vec<_>>(), orig_l);
            assert_eq!(r.iter().map(|s| s.to_bits()).collect::<Vec<_>>(), orig_r);

            while let Ok(frame) = consumer.pop() {
                assert!(frame.timestamp_samples > last_ts);
                last_ts = frame.timestamp_samples;
                if frame.voice_count > 0 {
                    voiced += 1;
                }
            }
            sample_idx += sz;
        }

        assert!(
            voiced > 20,
            "expected continuous voiced estimates, got {voiced}"
        );
    }

    #[test]
    fn app_icon_is_valid_multi_size_ico() {
        // Committed derived icon for assets/logos/app-logo.svg; guards against a stale
        // or truncated binary being embedded by build.rs.
        const ICON: &[u8] = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/logos/app-logo.ico"
        ));
        assert!(ICON.len() > 6);
        let read_u16 = |off: usize| u16::from_le_bytes([ICON[off], ICON[off + 1]]);
        let read_u32 = |off: usize| {
            u32::from_le_bytes([ICON[off], ICON[off + 1], ICON[off + 2], ICON[off + 3]])
        };
        assert_eq!(read_u16(0), 0, "ICONDIR reserved");
        assert_eq!(read_u16(2), 1, "ICONDIR type (0=CUR)");
        let count = read_u16(4) as usize;
        assert!(count >= 1, "entry count {count}");
        let mut sizes = Vec::new();
        for i in 0..count {
            let entry = 6 + i * 16;
            assert!(ICON.len() >= entry + 16);
            let width = if ICON[entry] == 0 {
                256
            } else {
                ICON[entry] as usize
            };
            let height = if ICON[entry + 1] == 0 {
                256
            } else {
                ICON[entry + 1] as usize
            };
            assert_eq!(width, height);
            // ICONDIRENTRY: 0=w,1=h,2=colors,3=reserved,4=planes,6=bits,8=size,12=off.
            assert_eq!(read_u16(entry + 6), 32, "32bpp RGBA");
            let size = read_u32(entry + 8) as usize;
            let offset = read_u32(entry + 12) as usize;
            assert!(size > 0 && offset >= 6 + count * 16);
            assert!(offset + size <= ICON.len(), "entry {i} out of bounds");
            // PNG-compressed entries (Vista+) start with the PNG signature.
            assert_eq!(&ICON[offset..offset + 4], b"\x89PNG");
            sizes.push(width);
        }
        assert!(sizes.contains(&16), "small size for title bar");
        assert!(sizes.contains(&256), "large size for taskbar");
    }
}
