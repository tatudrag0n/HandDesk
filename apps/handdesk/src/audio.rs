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
            enabled: AtomicBool::new(false),
            test_tone_samples: AtomicU32::new(0),
            test_tone_gain: AtomicU32::new(0.35f32.to_bits()),
            stream_failed: AtomicBool::new(false),
        }
    }

    fn store(&self, frequency_hz: f32, gain: f32, brightness: f32, vibrato: f32, portamento: f32) {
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
        // Theremin-leaning additive stack. Brightness raises upper
        // harmonics; normalization keeps loudness roughly constant.
        let harmonic_2 = 0.38 * b;
        let harmonic_3 = 0.18 * b * b;
        let harmonic_4 = 0.08 * b * b * b;
        let norm = 1.0 + harmonic_2 + harmonic_3 + harmonic_4;
        let sample = (angle.sin()
            + harmonic_2 * (angle * 2.0).sin()
            + harmonic_3 * (angle * 3.0).sin()
            + harmonic_4 * (angle * 4.0).sin())
            / norm;

        // Gentle ceiling; master gain is already <= 1, this only guards
        // against harmonic peaks.
        (sample * self.current_gain * 0.9).tanh()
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

    pub fn set_params(
        &self,
        frequency_hz: f32,
        gain: f32,
        brightness: f32,
        vibrato_depth_cents: f32,
        portamento_ms: f32,
    ) {
        self.params.store(
            frequency_hz,
            gain,
            brightness,
            vibrato_depth_cents,
            portamento_ms,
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
