//! Notefy VST3 / CLAP / standalone audio plugin glue.

// Upstream nih-plug's VST3 export macro expands with a trailing semicolon.
#![allow(semicolon_in_expressions_from_non_local_macros)]

use nih_plug::prelude::*;
use notefy_dsp::pitch::PitchDetector;
use notefy_dsp::PitchEstimate;
use std::sync::Arc;

pub mod editor;
pub mod params;
pub mod pipeline;

use params::NotefyParams;
use pipeline::{AudioShared, RING_CAPACITY};

const INITIAL_SAMPLE_RATE: f32 = 48_000.0;

pub struct NotefyPlugin {
    params: Arc<NotefyParams>,
    shared: Arc<AudioShared>,
    detector: PitchDetector,
    producer: rtrb::Producer<PitchEstimate>,
    consumer: Option<rtrb::Consumer<PitchEstimate>>,
    was_editor_open: bool,
}

impl Default for NotefyPlugin {
    fn default() -> Self {
        let (producer, consumer) = rtrb::RingBuffer::new(RING_CAPACITY);
        Self {
            params: Arc::new(NotefyParams::default()),
            shared: Arc::new(AudioShared::new(INITIAL_SAMPLE_RATE)),
            detector: PitchDetector::new(),
            producer,
            consumer: Some(consumer),
            was_editor_open: false,
        }
    }
}

impl NotefyPlugin {
    /// Called by `process()`. p2 extends the body with analysis; it must only read
    /// `buffer` and never write to it (nih-plug has already copied input to output).
    fn process_buffer(&mut self, buffer: &mut Buffer) -> ProcessStatus {
        let is_open = self.params.editor_state.is_open();
        self.process_channels(buffer.as_slice_immutable(), is_open);
        ProcessStatus::Normal
    }

    /// Real-time-safe analysis step: skips when editor is closed, resets on reopen,
    /// and pushes estimates into the bounded ring without modifying samples.
    fn process_channels(&mut self, channels: &[&mut [f32]], editor_open: bool) {
        if !editor_open {
            self.was_editor_open = false;
            return;
        }

        if !self.was_editor_open {
            self.was_editor_open = true;
            self.detector.reset();
            self.shared.bump_epoch();
        }

        let producer = &mut self.producer;
        let shared = &self.shared;
        let mut on_estimate = |est: PitchEstimate| {
            if producer.push(est).is_err() {
                shared.record_drop();
            }
        };

        match channels {
            [left, right, ..] => self.detector.push_stereo(left, right, &mut on_estimate),
            [mono] => self.detector.push_samples(mono, &mut on_estimate),
            [] => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn process_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        self.process_channels(&[l, r], true);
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
        editor::create(
            self.params.editor_state.clone(),
            self.shared.clone(),
            consumer,
        )
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl InitContext<Self>,
    ) -> bool {
        self.detector.prepare(buffer_config.sample_rate);
        self.shared.set_sample_rate(buffer_config.sample_rate);
        self.shared.bump_epoch();
        true
    }

    fn reset(&mut self) {
        self.detector.reset();
        self.shared.bump_epoch();
    }

    /// Transparent passthrough: analyzes audio in place without modifying samples.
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
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Real-time monophonic note visualizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Analyzer];
}

impl Vst3Plugin for NotefyPlugin {
    const VST3_CLASS_ID: [u8; 16] = *b"NotefyNotePlugin";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Analyzer];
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
    fn audio_io_layouts_are_stereo_and_mono() {
        let layouts = NotefyPlugin::AUDIO_IO_LAYOUTS;
        assert_eq!(layouts.len(), 2);
        assert_eq!(layouts[0].main_input_channels.unwrap().get(), 2);
        assert_eq!(layouts[0].main_output_channels.unwrap().get(), 2);
        assert_eq!(layouts[1].main_input_channels.unwrap().get(), 1);
        assert_eq!(layouts[1].main_output_channels.unwrap().get(), 1);
    }

    #[test]
    fn vst3_class_id_is_16_bytes() {
        assert_eq!(NotefyPlugin::VST3_CLASS_ID.len(), 16);
    }

    #[test]
    fn editor_closed_skips_detection_and_reopen_bumps_epoch() {
        let mut plugin = NotefyPlugin::default();
        plugin.detector.prepare(48_000.0);
        let mut l = vec![0.5f32; 512];
        let mut r = vec![0.5f32; 512];
        let epoch0 = plugin.shared.epoch();

        // Editor closed: detector does not run and samples stay bit-identical.
        plugin.process_channels(&[&mut l, &mut r], false);
        assert_eq!(plugin.detector.samples_processed(), 0);
        assert_eq!(plugin.shared.epoch(), epoch0);

        // Editor opens: epoch bumps once and detector runs.
        plugin.process_channels(&[&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 1);
        assert_eq!(plugin.detector.samples_processed(), 512);

        // Staying open does not bump epoch again.
        plugin.process_channels(&[&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 1);
        assert_eq!(plugin.detector.samples_processed(), 1024);

        // Close then reopen resets detector and bumps epoch.
        plugin.process_channels(&[&mut l, &mut r], false);
        plugin.process_channels(&[&mut l, &mut r], true);
        assert_eq!(plugin.shared.epoch(), epoch0 + 2);
        assert_eq!(plugin.detector.samples_processed(), 512);
    }

    #[test]
    fn process_block_10s_passthrough_and_rt_safe() {
        let sample_rate = 48_000.0f32;
        let mut plugin = NotefyPlugin::default();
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

                plugin.process_block(&mut l[..n], &mut r[..n]);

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
                sample_idx += n;
            }
        });

        assert!(!passthrough_mismatch, "processed audio differs from input");
        assert!(received > 1000, "expected >1000 estimates, got {received}");
        assert!(
            plugin.shared.dropped_frames() > 0,
            "expected ring overflow drop count when consumer stops draining"
        );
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
    fn sample_rate_change_reinitializes_snapshot() {
        const BLOCK: usize = 512;
        let mut plugin = NotefyPlugin::default();
        let consumer = plugin.consumer.take().unwrap();
        let mut pipe = UiPipeline::new(consumer, &plugin.shared);
        let mut l = vec![0.0f32; BLOCK];
        let mut r = vec![0.0f32; BLOCK];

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

            let snap = pipe.snapshot();
            assert_eq!(snap.sample_rate, rate);
            assert!(snap.active_note.is_some(), "no note detected at {rate} Hz");
            assert!(!snap.events.is_empty());
            assert!(
                (0.9..=1.1).contains(&snap.now_sec),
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
        let mut buffer = buffer_from(channels);
        assert_eq!(plugin.process_buffer(&mut buffer), ProcessStatus::Normal);
        drop(buffer);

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
    fn large_block_is_noop() {
        let mut channels: Vec<Vec<f32>> = vec![
            (0..4096).map(|i| i as f32 * 0.0001 - 0.2).collect(),
            (0..4096).map(|i| 0.9 - i as f32 * 0.0002).collect(),
        ];
        assert_passthrough(&mut channels);
    }
}
