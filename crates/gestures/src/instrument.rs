//! Continuous theremin-style instrument mapping.
//!
//! Discrete gesture classification is deliberately not used for pitch or
//! volume here: hand height and finger openness are continuous signals, so
//! small tracking errors become small musical changes instead of misfires.

use crate::extract_hand_features;
use tracker::{Hand, Handedness};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScaleKind {
    Major,
    NaturalMinor,
    MajorPentatonic,
    MinorPentatonic,
    Chromatic,
}

impl ScaleKind {
    pub fn all() -> &'static [Self] {
        &[
            Self::Major,
            Self::NaturalMinor,
            Self::MajorPentatonic,
            Self::MinorPentatonic,
            Self::Chromatic,
        ]
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Major => "メジャー",
            Self::NaturalMinor => "ナチュラルマイナー",
            Self::MajorPentatonic => "メジャーペンタトニック",
            Self::MinorPentatonic => "マイナーペンタトニック",
            Self::Chromatic => "クロマチック（半音）",
        }
    }

    pub fn intervals(self) -> &'static [i32] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::NaturalMinor => &[0, 2, 3, 5, 7, 8, 10],
            Self::MajorPentatonic => &[0, 2, 4, 7, 9],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
            Self::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        }
    }

    pub fn contains(self, key_semitone: u8, midi_note: i32) -> bool {
        let pitch_class = (midi_note - i32::from(key_semitone)).rem_euclid(12);
        self.intervals().contains(&pitch_class)
    }
}

impl Default for ScaleKind {
    fn default() -> Self {
        Self::MajorPentatonic
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum InstrumentGateMode {
    /// Sound while the pitch hand is visible (fist still mutes).
    Always,
    /// Sound only while thumb and index finger pinch.
    PinchHold,
    /// Each pinch toggles sounding on/off.
    PinchToggle,
}

impl InstrumentGateMode {
    pub fn all() -> &'static [Self] {
        &[Self::Always, Self::PinchHold, Self::PinchToggle]
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Always => "常時発音（右手が見えている間）",
            Self::PinchHold => "ピンチしている間だけ発音",
            Self::PinchToggle => "ピンチで発音を切り替え",
        }
    }
}

impl Default for InstrumentGateMode {
    fn default() -> Self {
        // Default to sounding whenever the pitch hand is visible.
        // Pinch-hold as the default made the instrument silent unless
        // the player pinched continuously, which read as "no sound".
        Self::Always
    }
}

/// Pinch engages below this thumb-index distance (palm-scale units)
/// and releases above `PINCH_RELEASE_DISTANCE`. The old 0.30 engage
/// threshold was strict enough that a relaxed pinch never opened.
pub const PINCH_ENGAGE_DISTANCE: f32 = 0.38;
pub const PINCH_RELEASE_DISTANCE: f32 = 0.48;
/// Mean finger extension below this is a fist. The old 0.58 also
/// matched a pinch (middle/ring/pinky curl while pinching), so the
/// fist mute fought the pinch gate and silenced the instrument.
/// A real fist folds every finger back toward the wrist and lands
/// well under 0.40.
pub const FIST_OPENNESS_THRESHOLD: f32 = 0.40;

/// Timbre preset: harmonic stack character of the synth voice.
/// Brightness (left-hand openness) still scales upper harmonics
/// within each preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum InstrumentPreset {
    Theremin,
    Sine,
    SoftLead,
    Reed,
}

impl InstrumentPreset {
    pub fn all() -> &'static [Self] {
        &[Self::Theremin, Self::Sine, Self::SoftLead, Self::Reed]
    }
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Theremin => "テルミン",
            Self::Sine => "サイン",
            Self::SoftLead => "柔らかいリード",
            Self::Reed => "リード（奇数倍音）",
        }
    }
    /// Stable index shared with the audio engine.
    pub fn index(self) -> u32 {
        match self {
            Self::Theremin => 0,
            Self::Sine => 1,
            Self::SoftLead => 2,
            Self::Reed => 3,
        }
    }
}

impl Default for InstrumentPreset {
    fn default() -> Self { Self::Theremin }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InstrumentSettings {
    pub snap_enabled: bool,
    pub scale: ScaleKind,
    /// 0 = C, 1 = C#, ... 11 = B.
    pub key_semitone: u8,
    pub low_midi: u8,
    pub high_midi: u8,
    pub master_volume: f32,
    /// Used when the left (volume) hand is not visible.
    pub default_volume: f32,
    pub gate_mode: InstrumentGateMode,
    pub vibrato_depth_cents: f32,
    pub portamento_ms: f32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub preset: InstrumentPreset,
    #[cfg_attr(feature = "serde", serde(default))]
    pub delay_enabled: bool,
    #[cfg_attr(feature = "serde", serde(default = "default_delay_mix"))]
    pub delay_mix: f32,
}

fn default_delay_mix() -> f32 { 0.25 }

impl Default for InstrumentSettings {
    fn default() -> Self {
        Self {
            snap_enabled: true,
            scale: ScaleKind::MajorPentatonic,
            key_semitone: 0,
            // C3..C6: three octaves, wide enough to play a melody without
            // making adjacent scale steps impossibly close on screen.
            low_midi: 48,
            high_midi: 84,
            master_volume: 0.8,
            default_volume: 0.55,
            gate_mode: InstrumentGateMode::Always,
            vibrato_depth_cents: 8.0,
            portamento_ms: 45.0,
            preset: InstrumentPreset::Theremin,
            delay_enabled: false,
            delay_mix: default_delay_mix(),
        }
    }
}

impl InstrumentSettings {
    pub fn normalized(mut self) -> Self {
        self.key_semitone %= 12;
        self.low_midi = self.low_midi.clamp(24, 96);
        self.high_midi = self.high_midi.clamp(36, 108);
        if self.high_midi < self.low_midi + 12 {
            self.high_midi = (self.low_midi + 12).min(108);
            if self.high_midi < self.low_midi + 12 {
                self.low_midi = self.high_midi - 12;
            }
        }
        self.master_volume = self.master_volume.clamp(0.0, 1.0);
        self.default_volume = self.default_volume.clamp(0.0, 1.0);
        self.vibrato_depth_cents = self.vibrato_depth_cents.clamp(0.0, 50.0);
        self.portamento_ms = self.portamento_ms.clamp(0.0, 300.0);
        self.delay_mix = self.delay_mix.clamp(0.0, 0.8);
        self
    }

    pub fn scale_notes(&self) -> Vec<i32> {
        (i32::from(self.low_midi)..=i32::from(self.high_midi))
            .filter(|note| self.scale.contains(self.key_semitone, *note))
            .collect()
    }
}

/// Continuous measurements extracted from one hand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstrumentHandMetrics {
    /// Normalized image Y of a stable palm point (0 top, 1 bottom).
    pub y: f32,
    /// Thumb-tip to index-tip distance normalized by palm scale.
    pub pinch_distance: f32,
    /// Mean non-thumb finger extension, roughly 0 (fist) to 1 (open).
    pub openness: f32,
    pub is_fist: bool,
}

impl InstrumentHandMetrics {
    pub fn from_hand(hand: &Hand) -> Self {
        let features = extract_hand_features(&hand.landmarks);
        // Wrist + middle MCP average: less jitter than a fingertip and
        // does not move much when fingers open or pinch.
        let y = (hand.landmarks[0].y + hand.landmarks[9].y) * 0.5;
        let openness = features.reach_ratios[1..]
            .iter()
            .zip(&features.curl_ratios[1..])
            .map(|(reach, curl)| (reach * curl).sqrt())
            .sum::<f32>()
            / 4.0;
        Self {
            y,
            pinch_distance: features.thumb_to_fingertip_dists[0],
            openness: openness.clamp(0.0, 1.0),
            // A fist folds every non-thumb finger back toward the wrist.
            // Reach is the signal that separates that from straight fingers
            // merely pointing down.
            is_fist: openness < FIST_OPENNESS_THRESHOLD,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InstrumentState {
    pub pitch_hand_present: bool,
    pub volume_hand_present: bool,
    pub continuous_midi: f32,
    pub output_midi: f32,
    pub frequency_hz: f32,
    /// Target gain before master volume is applied by the audio engine.
    pub volume: f32,
    pub brightness: f32,
    pub gate_open: bool,
    pub muted_by_fist: bool,
    pub pinching: bool,
    /// Raw pitch-hand measurements for the diagnostic readout.
    pub pinch_distance: Option<f32>,
    pub openness: Option<f32>,
    /// Volume requested by the volume hand / default, before the gate
    /// and master volume. `volume` is zero whenever the gate is shut,
    /// so diagnosis needs this to tell "gate shut" from "volume zero".
    pub hand_volume: f32,
}

impl Default for InstrumentState {
    fn default() -> Self {
        Self {
            pitch_hand_present: false,
            volume_hand_present: false,
            continuous_midi: 60.0,
            output_midi: 60.0,
            frequency_hz: midi_to_frequency(60.0),
            volume: 0.0,
            brightness: 0.55,
            gate_open: false,
            muted_by_fist: false,
            pinching: false,
            pinch_distance: None,
            openness: None,
            hand_volume: 0.0,
        }
    }
}

/// Why the instrument is (or is not) sounding, in priority order.
/// The panel shows this verbatim so silence is never a mystery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstrumentSilenceReason {
    Sounding,
    Paused,
    AudioError,
    AudioNotStarted,
    NoPitchHand,
    FistMuted,
    GateClosed,
    VolumeZero,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InstrumentDiagnosis {
    pub reason: InstrumentSilenceReason,
    pub message: String,
}

pub fn diagnose_instrument(
    state: &InstrumentState,
    settings: &InstrumentSettings,
    is_paused: bool,
    audio_error: Option<&str>,
    audio_started: bool,
) -> InstrumentDiagnosis {
    let make = |reason, message: String| InstrumentDiagnosis { reason, message };
    if is_paused {
        return make(
            InstrumentSilenceReason::Paused,
            "一時停止中：上の「一時停止中」ボタンを押して有効化してください".into(),
        );
    }
    if let Some(error) = audio_error {
        return make(
            InstrumentSilenceReason::AudioError,
            format!("オーディオエラー: {error}"),
        );
    }
    if !audio_started {
        return make(
            InstrumentSilenceReason::AudioNotStarted,
            "オーディオ未開始：テスト音ボタンで開始と確認ができます".into(),
        );
    }
    if !state.pitch_hand_present {
        return make(
            InstrumentSilenceReason::NoPitchHand,
            "手が検出されていません：右手をカメラにかざしてください".into(),
        );
    }
    if state.muted_by_fist {
        return make(
            InstrumentSilenceReason::FistMuted,
            format!(
                "グーミュート中（開き具合 {:.2}、グー判定は {:.2} 未満）：指を開いてください",
                state.openness.unwrap_or(0.0),
                FIST_OPENNESS_THRESHOLD
            ),
        );
    }
    if !state.gate_open {
        let distance = state.pinch_distance.unwrap_or(f32::NAN);
        let message = match settings.gate_mode {
            InstrumentGateMode::PinchHold => format!(
                "ゲートが閉じています：ピンチ距離 {distance:.2}（発音は {PINCH_ENGAGE_DISTANCE:.2} 未満、解除は {PINCH_RELEASE_DISTANCE:.2} 以上）"
            ),
            InstrumentGateMode::PinchToggle => format!(
                "ゲートが閉じています：ピンチして発音に切り替えてください（ピンチ距離 {distance:.2}、切替は {PINCH_ENGAGE_DISTANCE:.2} 未満）"
            ),
            InstrumentGateMode::Always => {
                "ゲートが閉じています".into()
            }
        };
        return make(InstrumentSilenceReason::GateClosed, message);
    }
    if state.hand_volume * settings.master_volume < 0.005 {
        let message = if settings.master_volume < 0.005 {
            "音量ゼロ：設定のマスター音量が 0 になっています".into()
        } else if state.volume_hand_present {
            "音量ゼロ：左手が低い位置にあります。左手を上げてください".into()
        } else {
            "音量ゼロ：左手が無いときの音量が 0 になっています".into()
        };
        return make(InstrumentSilenceReason::VolumeZero, message);
    }
    make(InstrumentSilenceReason::Sounding, "● 発音中".into())
}

#[derive(Debug, Clone, Default)]
pub struct InstrumentEngine {
    snapped_midi: Option<f32>,
    pinching: bool,
    toggle_gate_open: bool,
    state: InstrumentState,
}

impl InstrumentEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> InstrumentState {
        self.state
    }

    pub fn silence(&mut self) {
        self.snapped_midi = None;
        self.pinching = false;
        self.toggle_gate_open = false;
        self.state = InstrumentState {
            continuous_midi: self.state.continuous_midi,
            output_midi: self.state.output_midi,
            frequency_hz: self.state.frequency_hz,
            ..InstrumentState::default()
        };
    }

    pub fn update(&mut self, hands: &[Hand], settings: InstrumentSettings) -> InstrumentState {
        let (pitch, volume) = select_hands(hands);
        self.update_metrics(
            pitch.map(InstrumentHandMetrics::from_hand),
            volume.map(InstrumentHandMetrics::from_hand),
            settings,
        )
    }

    pub fn update_metrics(
        &mut self,
        pitch: Option<InstrumentHandMetrics>,
        volume: Option<InstrumentHandMetrics>,
        settings: InstrumentSettings,
    ) -> InstrumentState {
        let settings = settings.normalized();
        let Some(pitch) = pitch else {
            // Keep the last pitch for display, but close the gate. The
            // audio engine ramps gain down, so disappearance is a smooth
            // release rather than a click.
            self.snapped_midi = None;
            self.pinching = false;
            self.toggle_gate_open = false;
            self.state.pitch_hand_present = false;
            self.state.volume_hand_present = volume.is_some();
            self.state.volume = 0.0;
            self.state.gate_open = false;
            self.state.muted_by_fist = false;
            self.state.pinching = false;
            self.state.pinch_distance = None;
            self.state.openness = None;
            self.state.hand_volume = 0.0;
            return self.state;
        };

        // Pinch hysteresis: engage on contact, release only after the
        // fingers have clearly separated.
        let was_pinching = self.pinching;
        self.pinching = if self.pinching {
            pitch.pinch_distance < PINCH_RELEASE_DISTANCE
        } else {
            pitch.pinch_distance < PINCH_ENGAGE_DISTANCE
        };
        if self.pinching && !was_pinching && settings.gate_mode == InstrumentGateMode::PinchToggle {
            self.toggle_gate_open = !self.toggle_gate_open;
        }

        let continuous_midi = height_to_midi(pitch.y, &settings);
        let output_midi = if settings.snap_enabled {
            let snapped = snap_with_hysteresis(continuous_midi, self.snapped_midi, &settings);
            self.snapped_midi = Some(snapped);
            snapped
        } else {
            self.snapped_midi = None;
            continuous_midi
        };

        let (volume_value, brightness) = if let Some(volume) = volume {
            (
                height_to_unit(volume.y),
                ((volume.openness - 0.35) / 0.60).clamp(0.0, 1.0),
            )
        } else {
            (settings.default_volume, 0.55)
        };

        // A pinch curls the remaining fingers, which can look like a
        // fist to the openness metric. Never let the fist mute fight
        // an active pinch: pinching is an explicit "play" signal.
        let muted_by_fist = pitch.is_fist && !self.pinching;
        let gate_open = !muted_by_fist
            && match settings.gate_mode {
                InstrumentGateMode::Always => true,
                InstrumentGateMode::PinchHold => self.pinching,
                InstrumentGateMode::PinchToggle => self.toggle_gate_open,
            };

        self.state = InstrumentState {
            pitch_hand_present: true,
            volume_hand_present: volume.is_some(),
            continuous_midi,
            output_midi,
            frequency_hz: midi_to_frequency(output_midi),
            volume: if gate_open { volume_value } else { 0.0 },
            brightness,
            gate_open,
            muted_by_fist,
            pinching: self.pinching,
            pinch_distance: Some(pitch.pinch_distance),
            openness: Some(pitch.openness),
            hand_volume: volume_value,
        };
        self.state
    }
}

fn select_hands(hands: &[Hand]) -> (Option<&Hand>, Option<&Hand>) {
    if hands.is_empty() {
        return (None, None);
    }
    if hands.len() == 1 {
        // One visible hand is always the pitch hand, regardless of the
        // handedness estimate. Otherwise a flipped estimate would make
        // the instrument silent for no visible reason.
        return (Some(&hands[0]), None);
    }
    let right = hands.iter().find(|h| h.handedness == Handedness::Right);
    let left = hands.iter().find(|h| h.handedness == Handedness::Left);
    if let (Some(right), Some(left)) = (right, left) {
        return (Some(right), Some(left));
    }
    // Duplicate handedness estimates: in the raw camera image the user's
    // right hand is on the left side (small x), left hand on the right.
    let mut sorted: Vec<&Hand> = hands.iter().collect();
    sorted.sort_by(|a, b| a.landmarks[9].x.total_cmp(&b.landmarks[9].x));
    (Some(sorted[0]), Some(sorted[sorted.len() - 1]))
}

/// Map palm Y to 0 at the bottom of the playing area, 1 at the top.
/// The margins keep the extremes reachable without leaving the frame.
pub fn height_to_unit(y: f32) -> f32 {
    ((0.88 - y) / (0.88 - 0.12)).clamp(0.0, 1.0)
}

pub fn height_to_midi(y: f32, settings: &InstrumentSettings) -> f32 {
    let settings = settings.normalized();
    f32::from(settings.low_midi)
        + height_to_unit(y) * f32::from(settings.high_midi - settings.low_midi)
}

pub fn midi_to_frequency(midi: f32) -> f32 {
    440.0 * ((midi - 69.0) / 12.0).exp2()
}

pub fn nearest_scale_note(continuous_midi: f32, settings: &InstrumentSettings) -> f32 {
    let settings = settings.normalized();
    settings
        .scale_notes()
        .into_iter()
        .min_by(|a, b| {
            (*a as f32 - continuous_midi)
                .abs()
                .total_cmp(&(*b as f32 - continuous_midi).abs())
        })
        .unwrap_or_else(|| continuous_midi.round() as i32) as f32
}

/// Snap to the scale, but require crossing the midpoint by an extra
/// margin before changing notes. Without this, landmark jitter exactly
/// on a boundary makes the note trill between two scale steps.
pub fn snap_with_hysteresis(
    continuous_midi: f32,
    current: Option<f32>,
    settings: &InstrumentSettings,
) -> f32 {
    const HYSTERESIS_SEMITONES: f32 = 0.16;
    let candidate = nearest_scale_note(continuous_midi, settings);
    let Some(current) = current else {
        return candidate;
    };
    if (candidate - current).abs() < f32::EPSILON {
        return current;
    }
    let boundary = (candidate + current) * 0.5;
    let crossed = if candidate > current {
        continuous_midi > boundary + HYSTERESIS_SEMITONES
    } else {
        continuous_midi < boundary - HYSTERESIS_SEMITONES
    };
    if crossed {
        candidate
    } else {
        current
    }
}

pub fn note_name(midi: f32) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    const SOLFEGE: [&str; 12] = [
        "ド", "ド#", "レ", "レ#", "ミ", "ファ", "ファ#", "ソ", "ソ#", "ラ", "ラ#", "シ",
    ];
    let rounded = midi.round() as i32;
    let pitch_class = rounded.rem_euclid(12) as usize;
    let octave = rounded.div_euclid(12) - 1;
    format!("{}{}（{}{}）", SOLFEGE[pitch_class], octave, NAMES[pitch_class], octave)
}

pub fn key_name(key_semitone: u8) -> &'static str {
    const NAMES: [&str; 12] = [
        "C（ド）", "C#（ド#）", "D（レ）", "D#（レ#）", "E（ミ）", "F（ファ）",
        "F#（ファ#）", "G（ソ）", "G#（ソ#）", "A（ラ）", "A#（ラ#）", "B（シ）",
    ];
    NAMES[usize::from(key_semitone % 12)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(y: f32, pinch_distance: f32, openness: f32) -> InstrumentHandMetrics {
        InstrumentHandMetrics {
            y,
            pinch_distance,
            openness,
            is_fist: openness < FIST_OPENNESS_THRESHOLD,
        }
    }

    #[test]
    fn height_maps_bottom_to_low_and_top_to_high() {
        let settings = InstrumentSettings::default();
        assert!((height_to_midi(0.88, &settings) - 48.0).abs() < 0.001);
        assert!((height_to_midi(0.12, &settings) - 84.0).abs() < 0.001);
        assert!((height_to_midi(0.50, &settings) - 66.0).abs() < 0.001);
        // Outside the playing area clamps instead of running away.
        assert_eq!(height_to_midi(1.2, &settings), 48.0);
        assert_eq!(height_to_midi(-0.2, &settings), 84.0);
    }

    #[test]
    fn frequency_and_note_name_follow_midi() {
        assert!((midi_to_frequency(69.0) - 440.0).abs() < 0.001);
        assert!((midi_to_frequency(60.0) - 261.626).abs() < 0.01);
        assert_eq!(note_name(60.0), "ド4（C4）");
        assert_eq!(note_name(69.0), "ラ4（A4）");
    }

    #[test]
    fn snap_picks_scale_notes_only() {
        let settings = InstrumentSettings::default(); // C major pentatonic
        assert_eq!(nearest_scale_note(61.0, &settings), 60.0);
        assert_eq!(nearest_scale_note(63.0, &settings), 62.0);
        assert_eq!(nearest_scale_note(66.0, &settings), 67.0);
        for note in settings.scale_notes() {
            assert!(matches!(note.rem_euclid(12), 0 | 2 | 4 | 7 | 9));
        }
    }

    #[test]
    fn snap_hysteresis_prevents_boundary_trill() {
        let settings = InstrumentSettings {
            scale: ScaleKind::Chromatic,
            ..InstrumentSettings::default()
        };
        // Sitting on C4, drifting just past the C4/C#4 midpoint (60.5)
        // must not switch yet.
        assert_eq!(snap_with_hysteresis(60.55, Some(60.0), &settings), 60.0);
        assert_eq!(snap_with_hysteresis(60.45, Some(60.0), &settings), 60.0);
        // Clearly crossing switches.
        assert_eq!(snap_with_hysteresis(60.75, Some(60.0), &settings), 61.0);
        // And coming back needs the same clear crossing.
        assert_eq!(snap_with_hysteresis(60.45, Some(61.0), &settings), 61.0);
        assert_eq!(snap_with_hysteresis(60.25, Some(61.0), &settings), 60.0);
    }

    #[test]
    fn pinch_gate_opens_and_hand_loss_releases() {
        let settings = InstrumentSettings {
            gate_mode: InstrumentGateMode::PinchHold,
            ..InstrumentSettings::default()
        };
        let mut engine = InstrumentEngine::new();

        let open = engine.update_metrics(Some(metrics(0.5, 0.8, 0.9)), None, settings);
        assert!(!open.gate_open);
        assert_eq!(open.volume, 0.0);

        let pinched = engine.update_metrics(Some(metrics(0.5, 0.1, 0.9)), None, settings);
        assert!(pinched.gate_open);
        assert!(pinched.volume > 0.0);

        // Slight separation inside the hysteresis band keeps the gate.
        let held = engine.update_metrics(Some(metrics(0.5, 0.44, 0.9)), None, settings);
        assert!(held.gate_open);

        let released = engine.update_metrics(Some(metrics(0.5, 0.6, 0.9)), None, settings);
        assert!(!released.gate_open);

        let _ = engine.update_metrics(Some(metrics(0.5, 0.1, 0.9)), None, settings);
        let gone = engine.update_metrics(None, None, settings);
        assert!(!gone.pitch_hand_present);
        assert!(!gone.gate_open);
        assert_eq!(gone.volume, 0.0);
    }

    #[test]
    fn fist_mutes_even_in_always_mode() {
        let settings = InstrumentSettings {
            gate_mode: InstrumentGateMode::Always,
            ..InstrumentSettings::default()
        };
        let mut engine = InstrumentEngine::new();
        let sounding = engine.update_metrics(Some(metrics(0.5, 0.8, 0.9)), None, settings);
        assert!(sounding.gate_open);
        let fist = engine.update_metrics(Some(metrics(0.5, 0.8, 0.3)), None, settings);
        assert!(fist.muted_by_fist);
        assert!(!fist.gate_open);
        assert_eq!(fist.volume, 0.0);
    }

    #[test]
    fn pinch_toggle_latches() {
        let settings = InstrumentSettings {
            gate_mode: InstrumentGateMode::PinchToggle,
            ..InstrumentSettings::default()
        };
        let mut engine = InstrumentEngine::new();
        let on = engine.update_metrics(Some(metrics(0.5, 0.1, 0.9)), None, settings);
        assert!(on.gate_open);
        let still_on = engine.update_metrics(Some(metrics(0.5, 0.8, 0.9)), None, settings);
        assert!(still_on.gate_open);
        let off = engine.update_metrics(Some(metrics(0.5, 0.1, 0.9)), None, settings);
        assert!(!off.gate_open);
    }

    #[test]
    fn default_gate_sounds_when_hand_is_visible() {
        // Regression: pinch-hold used to be the default, so simply
        // raising a hand produced silence.
        assert_eq!(
            InstrumentSettings::default().gate_mode,
            InstrumentGateMode::Always
        );
        let mut engine = InstrumentEngine::new();
        let state = engine.update_metrics(
            Some(metrics(0.5, 0.8, 0.9)),
            None,
            InstrumentSettings::default(),
        );
        assert!(state.gate_open);
        assert!(state.volume > 0.0);
    }

    #[test]
    fn pinch_shape_is_not_fist_muted() {
        // Pinching curls middle/ring/pinky, dropping openness into
        // what used to be fist territory (old threshold 0.58). That
        // must neither count as a fist nor mute while pinching.
        let settings = InstrumentSettings {
            gate_mode: InstrumentGateMode::PinchHold,
            ..InstrumentSettings::default()
        };
        let mut engine = InstrumentEngine::new();
        let pinched = engine.update_metrics(Some(metrics(0.5, 0.15, 0.50)), None, settings);
        assert!(!pinched.muted_by_fist);
        assert!(pinched.gate_open);
        assert!(pinched.volume > 0.0);

        // Even a very curled pinch shape is an explicit play signal.
        let curled_pinch =
            engine.update_metrics(Some(metrics(0.5, 0.15, 0.30)), None, settings);
        assert!(!curled_pinch.muted_by_fist);
        assert!(curled_pinch.gate_open);

        // A real fist (fingers folded, no pinch) still mutes.
        let fist = engine.update_metrics(Some(metrics(0.5, 0.8, 0.30)), None, settings);
        assert!(fist.muted_by_fist);
        assert!(!fist.gate_open);
    }

    #[test]
    fn diagnosis_explains_silence() {
        let settings = InstrumentSettings::default();
        let mut engine = InstrumentEngine::new();

        let no_hand = engine.update_metrics(None, None, settings);
        let d = diagnose_instrument(&no_hand, &settings, false, None, true);
        assert_eq!(d.reason, InstrumentSilenceReason::NoPitchHand);

        let d = diagnose_instrument(&no_hand, &settings, true, None, true);
        assert_eq!(d.reason, InstrumentSilenceReason::Paused);

        let d = diagnose_instrument(&no_hand, &settings, false, Some("device gone"), false);
        assert_eq!(d.reason, InstrumentSilenceReason::AudioError);
        assert!(d.message.contains("device gone"));

        let pinch_settings = InstrumentSettings {
            gate_mode: InstrumentGateMode::PinchHold,
            ..settings
        };
        let gate_closed =
            engine.update_metrics(Some(metrics(0.5, 0.62, 0.9)), None, pinch_settings);
        let d = diagnose_instrument(&gate_closed, &pinch_settings, false, None, true);
        assert_eq!(d.reason, InstrumentSilenceReason::GateClosed);
        assert!(d.message.contains("0.62"));

        let fist = engine.update_metrics(Some(metrics(0.5, 0.8, 0.3)), None, settings);
        let d = diagnose_instrument(&fist, &settings, false, None, true);
        assert_eq!(d.reason, InstrumentSilenceReason::FistMuted);

        let silent_volume = InstrumentSettings {
            master_volume: 0.0,
            ..settings
        };
        let sounding_shape =
            engine.update_metrics(Some(metrics(0.5, 0.8, 0.9)), None, silent_volume);
        let d = diagnose_instrument(&sounding_shape, &silent_volume, false, None, true);
        assert_eq!(d.reason, InstrumentSilenceReason::VolumeZero);

        let sounding = engine.update_metrics(Some(metrics(0.5, 0.8, 0.9)), None, settings);
        let d = diagnose_instrument(&sounding, &settings, false, None, true);
        assert_eq!(d.reason, InstrumentSilenceReason::Sounding);
    }

    #[test]
    fn left_hand_controls_volume_and_brightness() {
        let settings = InstrumentSettings {
            gate_mode: InstrumentGateMode::Always,
            ..InstrumentSettings::default()
        };
        let mut engine = InstrumentEngine::new();
        let loud_bright = engine.update_metrics(
            Some(metrics(0.5, 0.8, 0.9)),
            Some(metrics(0.12, 0.8, 0.95)),
            settings,
        );
        assert!(loud_bright.volume > 0.99);
        assert!(loud_bright.brightness > 0.99);

        let quiet_dark = engine.update_metrics(
            Some(metrics(0.5, 0.8, 0.9)),
            Some(metrics(0.88, 0.8, 0.35)),
            settings,
        );
        assert!(quiet_dark.volume < 0.01);
        assert!(quiet_dark.brightness < 0.01);
    }
}
