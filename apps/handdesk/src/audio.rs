//! Low-latency additive synth for instrument mode.
//!
//! The audio callback only reads atomic parameters and advances oscillator
//! state: no locks, no allocation, no logging on the realtime path. Pitch
//! and gain are smoothed per sample, which gives portamento and click-free
//! attack/release (including when the hand leaves the frame).

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Debug)]
struct SharedParams {
    frequency_hz: AtomicU32,
    gain: AtomicU32,
    brightness: AtomicU32,
    vibrato_depth_cents: AtomicU32,
    portamento_ms: AtomicU32,
    /// Timbre preset index (gestures::InstrumentPreset::index).
    preset: AtomicU32,
    /// Delay wet mix 0..0.8; 0 disables the delay.
    delay_mix: AtomicU32,
    enabled: AtomicBool,
    /// Remaining test-tone samples. The test tone bypasses the gate
    /// and hand tracking so the user can tell whether the audio path
    /// itself works.
    test_tone_samples: AtomicU32,
    test_tone_gain: AtomicU32,
    stream_failed: AtomicBool,
}

impl SharedParams {
    fn new() -> Self {
        Self {
            frequency_hz: AtomicU32::new(440.0f32.to_bits()),
            gain: AtomicU32::new(0.0f32.to_bits()),
            brightness: AtomicU32::new(0.55f32.to_bits()),
            vibrato_depth_cents: AtomicU32::new(8.0f32.to_bits()),
            portamento_ms: AtomicU32::new(45.0f32.to_bits()),
            preset: AtomicU32::new(0),
            delay_mix: AtomicU32::new(0.0f32.to_bits()),
            enabled: AtomicBool::new(false),
            test_tone_samples: AtomicU32::new(0),
            test_tone_gain: AtomicU32::new(0.35f32.to_bits()),
            stream_failed: AtomicBool::new(false),
        }
    }

    fn store(&self, frequency_hz: f32, gain: f32, brightness: f32, vibrato: f32, portamento: f32) {
        self.store_full(frequency_hz, gain, brightness, vibrato, portamento, 0, 0.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn store_full(&self, frequency_hz: f32, gain: f32, brightness: f32, vibrato: f32, portamento: f32, preset: u32, delay_mix: f32) {
        self.frequency_hz
            .store(frequency_hz.clamp(20.0, 8_000.0).to_bits(), Ordering::Relaxed);
        self.gain
            .store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.brightness
            .store(brightness.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.vibrato_depth_cents
            .store(vibrato.clamp(0.0, 50.0).to_bits(), Ordering::Relaxed);
        self.portamento_ms
            .store(portamento.clamp(0.0, 300.0).to_bits(), Ordering::Relaxed);
        self.preset.store(preset.min(3), Ordering::Relaxed);
        self.delay_mix
            .store(delay_mix.clamp(0.0, 0.8).to_bits(), Ordering::Relaxed);
    }
}

fn load_f32(value: &AtomicU32) -> f32 {
    f32::from_bits(value.load(Ordering::Relaxed))
}

struct SynthState {
    sample_rate: f32,
    phase: f32,
    vibrato_phase: f32,
    // f64: in f32 the per-sample increment falls below float spacing
    // near the target and pitch stalls a couple of cents short.
    current_log_frequency: f64,
    current_gain: f32,
    current_brightness: f32,
    /// Preallocated feedback-delay line (0.28 s). Allocated once at
    /// stream start; the callback only reads/writes samples.
    delay_buffer: Vec<f32>,
    delay_pos: usize,
}

impl SynthState {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            phase: 0.0,
            vibrato_phase: 0.0,
            current_log_frequency: 440.0f64.ln(),
            current_gain: 0.0,
            current_brightness: 0.55,
            delay_buffer: vec![0.0; (sample_rate * 0.28) as usize + 1],
            delay_pos: 0,
        }
    }

    fn next_sample(&mut self, params: &SharedParams) -> f32 {
        // Test tone overrides everything (including the paused /
        // gate-closed silence) for its remaining duration.
        let test_remaining = params.test_tone_samples.load(Ordering::Relaxed);
        let test_active = test_remaining > 0;
        if test_active {
            params
                .test_tone_samples
                .store(test_remaining - 1, Ordering::Relaxed);
        }
        let target_frequency = if test_active {
            440.0
        } else {
            load_f32(&params.frequency_hz)
        };
        let target_gain = if test_active {
            load_f32(&params.test_tone_gain)
        } else if params.enabled.load(Ordering::Relaxed) {
            load_f32(&params.gain)
        } else {
            0.0
        };
        let target_brightness = if test_active {
            0.55
        } else {
            load_f32(&params.brightness)
        };
        let vibrato_cents = if test_active {
            0.0
        } else {
            load_f32(&params.vibrato_depth_cents)
        };
        let portamento_ms = if test_active {
            10.0
        } else {
            load_f32(&params.portamento_ms)
        };

        // Pitch smoothing in log domain = constant musical glide rate.
        // A 45 ms time constant feels like theremin portamento without
        // turning fast hand movement into a siren.
        let pitch_tau = (portamento_ms / 1000.0).max(0.004);
        let pitch_coeff = 1.0 - (-1.0f64 / (f64::from(self.sample_rate) * f64::from(pitch_tau))).exp();
        self.current_log_frequency +=
            (f64::from(target_frequency).ln() - self.current_log_frequency) * pitch_coeff;

        // Fast attack, slower release: hand disappearance decays over
        // roughly 180 ms instead of clicking off.
        let gain_tau = if target_gain > self.current_gain {
            0.008
        } else {
            0.180
        };
        let gain_coeff = 1.0 - (-1.0 / (self.sample_rate * gain_tau)).exp();
        self.current_gain += (target_gain - self.current_gain) * gain_coeff;
        if target_gain == 0.0 && self.current_gain < 0.001 {
            self.current_gain = 0.0;
        }

        let brightness_coeff = 1.0 - (-1.0 / (self.sample_rate * 0.030)).exp();
        self.current_brightness +=
            (target_brightness - self.current_brightness) * brightness_coeff;

        self.vibrato_phase =
            (self.vibrato_phase + 5.5 / self.sample_rate).rem_euclid(1.0);
        let vibrato = (self.vibrato_phase * std::f32::consts::TAU).sin()
            * vibrato_cents
            / 1200.0;
        let frequency = (self.current_log_frequency + f64::from(vibrato) * std::f64::consts::LN_2).exp() as f32;

        self.phase = (self.phase + frequency / self.sample_rate).rem_euclid(1.0);
        let angle = self.phase * std::f32::consts::TAU;
        let b = self.current_brightness;
        // Additive stack per timbre preset. Brightness (left-hand
        // openness) raises upper harmonics within each preset;
        // normalization keeps loudness roughly constant.
        let (h2, h3, h4, h5) = match params.preset.load(Ordering::Relaxed) {
            // Sine: almost pure, a trace of 2nd harmonic at full open.
            1 => (0.06 * b, 0.0, 0.0, 0.0),
            // Soft lead: rounder, stronger low harmonics.
            2 => (0.55 * b, 0.30 * b * b, 0.10 * b * b * b, 0.0),
            // Reed: odd harmonics only, hollow/clarinet-leaning.
            3 => (0.0, 0.45 * b, 0.0, 0.18 * b * b),
            // Theremin (default).
            _ => (0.38 * b, 0.18 * b * b, 0.08 * b * b * b, 0.0),
        };
        let norm = 1.0 + h2 + h3 + h4 + h5;
        let sample = (angle.sin()
            + h2 * (angle * 2.0).sin()
            + h3 * (angle * 3.0).sin()
            + h4 * (angle * 4.0).sin()
            + h5 * (angle * 5.0).sin())
            / norm;

        // Gentle ceiling; master gain is already <= 1, this only guards
        // against harmonic peaks.
        let dry = (sample * self.current_gain * 0.9).tanh();

        // Feedback delay (0.28 s, feedback 0.35). The buffer keeps
        // running even at mix 0 so enabling it mid-note does not
        // replay stale audio from long ago.
        let delayed = self.delay_buffer[self.delay_pos];
        self.delay_buffer[self.delay_pos] = dry + delayed * 0.35;
        self.delay_pos = (self.delay_pos + 1) % self.delay_buffer.len();
        let mix = load_f32(&params.delay_mix);
        if mix > 0.001 {
            (dry + delayed * mix).clamp(-1.0, 1.0)
        } else {
            dry
        }
    }
}

pub struct AudioEngine {
    params: Arc<SharedParams>,
    _stream: cpal::Stream,
    pub device_name: String,
    pub sample_rate: u32,
    pub buffer_frames: Option<u32>,
}

impl AudioEngine {
    pub fn start() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "出力オーディオデバイスが見つかりません".to_string())?;
        let device_name = device.name().unwrap_or_else(|_| "既定の出力".into());
        let supported = device
            .default_output_config()
            .map_err(|e| format!("オーディオ設定を取得できません: {e}"))?;

        let mut config: cpal::StreamConfig = supported.config();
        // Ask for a small buffer when the device allows it. At 48 kHz,
        // 256 frames is about 5.3 ms; the driver may still round up.
        let mut buffer_frames = None;
        if let cpal::SupportedBufferSize::Range { min, max } = supported.buffer_size() {
            let requested = 256.clamp(*min, *max);
            config.buffer_size = cpal::BufferSize::Fixed(requested);
            buffer_frames = Some(requested);
        }
        let sample_rate = config.sample_rate.0;
        let channels = usize::from(config.channels);
        let params = Arc::new(SharedParams::new());

        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => {
                build_stream::<f32>(&device, &config, channels, params.clone())?
            }
            cpal::SampleFormat::I16 => {
                build_stream::<i16>(&device, &config, channels, params.clone())?
            }
            cpal::SampleFormat::U16 => {
                build_stream::<u16>(&device, &config, channels, params.clone())?
            }
            other => return Err(format!("未対応のオーディオ形式です: {other:?}")),
        };
        stream
            .play()
            .map_err(|e| format!("オーディオストリームを開始できません: {e}"))?;

        Ok(Self {
            params,
            _stream: stream,
            device_name,
            sample_rate,
            buffer_frames,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_params(
        &self,
        frequency_hz: f32,
        gain: f32,
        brightness: f32,
        vibrato_depth_cents: f32,
        portamento_ms: f32,
        preset: u32,
        delay_mix: f32,
    ) {
        self.params.store_full(
            frequency_hz,
            gain,
            brightness,
            vibrato_depth_cents,
            portamento_ms,
            preset,
            delay_mix,
        );
        self.params.enabled.store(true, Ordering::Relaxed);
    }

    pub fn silence(&self) {
        self.params.enabled.store(false, Ordering::Relaxed);
    }

    /// Play a short 440 Hz tone independent of hand tracking and the
    /// gate, to isolate "audio path broken" from "gate never opened".
    pub fn play_test_tone(&self, gain: f32) {
        self.params
            .test_tone_gain
            .store(gain.clamp(0.05, 0.8).to_bits(), Ordering::Relaxed);
        let samples = (self.sample_rate as f32 * 0.9) as u32;
        self.params
            .test_tone_samples
            .store(samples, Ordering::Relaxed);
    }

    pub fn stream_failed(&self) -> bool {
        self.params.stream_failed.load(Ordering::Relaxed)
    }
}

/// One recorded performance frame: synth parameters at a point in
/// time. Recording stores the parameter timeline (tens of frames per
/// second) instead of raw audio, then renders offline through the
/// same SynthState, so the WAV matches what was played including
/// preset and delay, with no capture work on the audio thread.
#[derive(Debug, Clone, Copy)]
pub struct RecordedFrame {
    pub at_secs: f64,
    pub frequency_hz: f32,
    pub gain: f32,
    pub brightness: f32,
    pub vibrato_depth_cents: f32,
    pub portamento_ms: f32,
    pub preset: u32,
    pub delay_mix: f32,
}

/// Render a recorded timeline to mono samples at `sample_rate`,
/// with a short silent tail so release and delay can decay.
pub fn render_recording(frames: &[RecordedFrame], sample_rate: u32) -> Vec<f32> {
    if frames.is_empty() || sample_rate == 0 {
        return Vec::new();
    }
    let tail_secs = 0.8;
    let total_secs = frames.last().map(|f| f.at_secs).unwrap_or(0.0) + tail_secs;
    let total_samples = (total_secs * f64::from(sample_rate)).ceil() as usize;
    let params = SharedParams::new();
    params.enabled.store(true, Ordering::Relaxed);
    let mut synth = SynthState::new(sample_rate as f32);
    let mut out = Vec::with_capacity(total_samples);
    let mut frame_idx = 0usize;
    for n in 0..total_samples {
        let t = n as f64 / f64::from(sample_rate);
        while frame_idx + 1 < frames.len() && frames[frame_idx + 1].at_secs <= t {
            frame_idx += 1;
        }
        let f = &frames[frame_idx];
        // Past the last frame: release to silence for the tail.
        let gain = if t > frames.last().map(|l| l.at_secs).unwrap_or(0.0) {
            0.0
        } else {
            f.gain
        };
        params.store_full(
            f.frequency_hz,
            gain,
            f.brightness,
            f.vibrato_depth_cents,
            f.portamento_ms,
            f.preset,
            f.delay_mix,
        );
        out.push(synth.next_sample(&params));
    }
    out
}

/// Write mono f32 samples as a 16-bit PCM WAV. Returns sample count.
pub fn write_wav(path: &std::path::Path, samples: &[f32], sample_rate: u32) -> Result<usize, String> {
    use std::io::Write;
    let data_len = (samples.len() * 2) as u32;
    let mut buf: Vec<u8> = Vec::with_capacity(44 + samples.len() * 2);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len).to_le_bytes());
    buf.extend_from_slice(b"WAVEfmt ");
    buf.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    buf.extend_from_slice(&2u16.to_le_bytes()); // block align
    buf.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        buf.extend_from_slice(&v.to_le_bytes());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("保存先フォルダを作成できません: {e}"))?;
    }
    let mut file = std::fs::File::create(path)
        .map_err(|e| format!("WAVファイルを作成できません: {e}"))?;
    file.write_all(&buf)
        .map_err(|e| format!("WAVファイルを書き込めません: {e}"))?;
    Ok(samples.len())
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    params: Arc<SharedParams>,
) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    let mut synth = SynthState::new(config.sample_rate.0 as f32);
    let error_params = params.clone();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                for frame in data.chunks_mut(channels.max(1)) {
                    let sample = T::from_sample(synth.next_sample(&params));
                    for channel in frame {
                        *channel = sample;
                    }
                }
            },
            move |err| {
                error_params.stream_failed.store(true, Ordering::Relaxed);
                tracing::warn!("オーディオストリームエラー: {err}");
            },
            None,
        )
        .map_err(|e| format!("オーディオストリームを作成できません: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gain_ramps_instead_of_clicking_and_releases_smoothly() {
        let params = SharedParams::new();
        params.store(440.0, 1.0, 0.5, 0.0, 10.0);
        params.enabled.store(true, Ordering::Relaxed);
        let mut synth = SynthState::new(48_000.0);

        let first = synth.next_sample(&params).abs();
        assert!(first < 0.01, "attack must ramp, got {first}");
        for _ in 0..4_800 {
            let _ = synth.next_sample(&params);
        }
        assert!(synth.current_gain > 0.99);

        params.enabled.store(false, Ordering::Relaxed);
        let before_release = synth.current_gain;
        let _ = synth.next_sample(&params);
        assert!(synth.current_gain < before_release);
        assert!(synth.current_gain > 0.99, "release must decay, not cut");
        for _ in 0..96_000 {
            let _ = synth.next_sample(&params);
        }
        assert_eq!(synth.current_gain, 0.0);
    }

    #[test]
    fn test_tone_bypasses_disabled_gate() {
        let params = SharedParams::new();
        params.store(220.0, 0.0, 0.5, 0.0, 10.0);
        params.enabled.store(false, Ordering::Relaxed);
        params
            .test_tone_samples
            .store(48_000, Ordering::Relaxed);
        let mut synth = SynthState::new(48_000.0);
        let mut peak = 0.0f32;
        for _ in 0..24_000 {
            peak = peak.max(synth.next_sample(&params).abs());
        }
        assert!(peak > 0.1, "test tone must sound, peak {peak}");
        // After the countdown ends the disabled gate is silent again.
        for _ in 0..96_000 {
            let _ = synth.next_sample(&params);
        }
        assert_eq!(synth.current_gain, 0.0);
    }

    #[test]
    fn presets_change_harmonic_content() {
        let render = |preset: u32| {
            let params = SharedParams::new();
            params.store_full(220.0, 0.8, 1.0, 0.0, 1.0, preset, 0.0);
            params.enabled.store(true, Ordering::Relaxed);
            let mut synth = SynthState::new(48_000.0);
            let mut samples = Vec::new();
            for _ in 0..48_000 {
                samples.push(synth.next_sample(&params));
            }
            samples
        };
        let sine = render(1);
        let reed = render(3);
        // Same fundamental, different waveform: samples must differ
        // well beyond float noise once the gain has ramped up.
        let max_diff = sine[24_000..]
            .iter()
            .zip(&reed[24_000..])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_diff > 0.05, "presets must differ, max diff {max_diff}");
        let peak = sine.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.3 && peak <= 1.0);
    }

    #[test]
    fn delay_repeats_after_note_stops() {
        let params = SharedParams::new();
        params.store_full(440.0, 0.8, 0.5, 0.0, 1.0, 0, 0.6);
        params.enabled.store(true, Ordering::Relaxed);
        let mut synth = SynthState::new(48_000.0);
        for _ in 0..9_600 {
            let _ = synth.next_sample(&params);
        }
        params.enabled.store(false, Ordering::Relaxed);
        // 0.28 s delay: energy must still be present around the first
        // repeat even though the dry voice has released.
        let mut repeat_peak = 0.0f32;
        for n in 0..28_800 {
            let s = synth.next_sample(&params).abs();
            if n > 9_600 {
                repeat_peak = repeat_peak.max(s);
            }
        }
        assert!(repeat_peak > 0.01, "delay tail missing, peak {repeat_peak}");
    }

    #[test]
    fn recording_renders_and_writes_wav() {
        let frames: Vec<RecordedFrame> = (0..=30)
            .map(|i| RecordedFrame {
                at_secs: f64::from(i) / 30.0,
                frequency_hz: 440.0,
                gain: 0.7,
                brightness: 0.5,
                vibrato_depth_cents: 0.0,
                portamento_ms: 10.0,
                preset: 0,
                delay_mix: 0.0,
            })
            .collect();
        let samples = render_recording(&frames, 48_000);
        // 1.0 s of frames + 0.8 s tail.
        assert_eq!(samples.len(), 86_400);
        let peak = samples.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.2, "rendered recording must sound, peak {peak}");

        let path = std::env::temp_dir().join("hand-theremin-test-recording.wav");
        let written = write_wav(&path, &samples, 48_000).expect("wav write");
        assert_eq!(written, samples.len());
        let bytes = std::fs::read(&path).expect("wav read");
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(bytes.len(), 44 + samples.len() * 2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pitch_glides_in_log_domain() {
        let params = SharedParams::new();
        params.store(880.0, 0.0, 0.5, 0.0, 100.0);
        params.enabled.store(true, Ordering::Relaxed);
        let mut synth = SynthState::new(48_000.0);
        let _ = synth.next_sample(&params);
        let after_one = synth.current_log_frequency.exp() as f32;
        assert!(after_one > 440.0 && after_one < 450.0);
        for _ in 0..48_000 {
            let _ = synth.next_sample(&params);
        }
        assert!((synth.current_log_frequency.exp() - 880.0).abs() < 0.1);
    }
}
