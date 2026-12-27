//! Built-in rule-based gesture classification.

use crate::features::HandFeatures;
use tracker::Point3;

/// Core built-in discrete gesture poses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BuiltinGesture {
    // Static Poses
    Fist,
    OpenPalm,
    Point,
    Pinch,
    Peace,
    ThumbsUp,
    ThumbsDown,
    OkSign,
    TwoFingers,
    ThreeFingers,
    FourFingers,
    ThumbPinky,
    // Dynamic Gestures
    SwipeLeft,
    SwipeRight,
    SwipeUp,
    SwipeDown,
    HandWave,
    MoveCloser,
    MoveFarther,
}

impl BuiltinGesture {
    pub fn all() -> &'static [BuiltinGesture] {
        &[
            BuiltinGesture::Fist,
            BuiltinGesture::OpenPalm,
            BuiltinGesture::Point,
            BuiltinGesture::Pinch,
            BuiltinGesture::Peace,
            BuiltinGesture::ThumbsUp,
            BuiltinGesture::ThumbsDown,
            BuiltinGesture::OkSign,
            BuiltinGesture::TwoFingers,
            BuiltinGesture::ThreeFingers,
            BuiltinGesture::FourFingers,
            BuiltinGesture::ThumbPinky,
            BuiltinGesture::SwipeLeft,
            BuiltinGesture::SwipeRight,
            BuiltinGesture::SwipeUp,
            BuiltinGesture::SwipeDown,
            BuiltinGesture::HandWave,
            BuiltinGesture::MoveCloser,
            BuiltinGesture::MoveFarther,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            BuiltinGesture::Fist => "グー ✊",
            BuiltinGesture::OpenPalm => "パー 🖐",
            BuiltinGesture::Point => "ポイント ☝",
            BuiltinGesture::Pinch => "ピンチ 🤏",
            BuiltinGesture::Peace => "ピース ✌",
            BuiltinGesture::ThumbsUp => "親指立て 👍",
            BuiltinGesture::ThumbsDown => "親指下げ 👎",
            BuiltinGesture::OkSign => "OKサイン 👌",
            BuiltinGesture::TwoFingers => "2本指 ✌",
            BuiltinGesture::ThreeFingers => "3本指 🤟",
            BuiltinGesture::FourFingers => "4本指 🖐",
            BuiltinGesture::ThumbPinky => "親指と小指 🤙",
            BuiltinGesture::SwipeLeft => "左スワイプ 👈",
            BuiltinGesture::SwipeRight => "右スワイプ 👉",
            BuiltinGesture::SwipeUp => "上スワイプ 👆",
            BuiltinGesture::SwipeDown => "下スワイプ 👇",
            BuiltinGesture::HandWave => "手を振る 👋",
            BuiltinGesture::MoveCloser => "前に押し出す 🫸",
            BuiltinGesture::MoveFarther => "手前に引く 🫷",
        }
    }

    pub fn is_dynamic(&self) -> bool {
        matches!(
            self,
            BuiltinGesture::SwipeLeft
                | BuiltinGesture::SwipeRight
                | BuiltinGesture::SwipeUp
                | BuiltinGesture::SwipeDown
                | BuiltinGesture::HandWave
                | BuiltinGesture::MoveCloser
                | BuiltinGesture::MoveFarther
        )
    }
}

/// Minimum top score for a pose to be accepted at all. A clearly held
/// pose scores 0.85-1.0 (see pattern scoring below); a relaxed or
/// half-formed pose sits around 0.6-0.75. 0.72 keeps relaxed-but-real
/// poses while rejecting mush. Deliberately biased toward "unknown":
/// a missed gesture costs one retry, a wrong gesture fires a shortcut.
pub const MIN_ACCEPT_SCORE: f32 = 0.72;

/// Minimum gap between the best and second-best pose scores. When two
/// poses explain the hand almost equally well (e.g. ring/pinky halfway
/// between Peace and OpenPalm), the frame is ambiguous and must not
/// fire either one. Landmark jitter moves pattern scores by roughly
/// 0.02-0.04 per frame after smoothing, so 0.10 sits above jitter but
/// below the natural margin of a clear pose (0.15-0.25).
pub const MIN_ACCEPT_MARGIN: f32 = 0.10;

/// Result of scored classification: every candidate pose with its fit
/// score (best first), plus the accepted pose if it clears both the
/// score floor and the margin over the runner-up.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoredClassification {
    pub ranked: Vec<(BuiltinGesture, f32)>,
    pub accepted: Option<(BuiltinGesture, f32)>,
}

impl ScoredClassification {
    pub fn top(&self) -> Option<(BuiltinGesture, f32)> {
        self.ranked.first().copied()
    }
    pub fn runner_up(&self) -> Option<(BuiltinGesture, f32)> {
        self.ranked.get(1).copied()
    }
    pub fn margin(&self) -> f32 {
        match (self.top(), self.runner_up()) {
            (Some((_, a)), Some((_, b))) => a - b,
            (Some((_, a)), None) => a,
            _ => 0.0,
        }
    }
}

/// Smoothstep ramp: 0 at/below `lo`, 1 at/above `hi`.
fn ramp(x: f32, lo: f32, hi: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Per-finger extension score in [0, 1]: 1 = clearly extended,
/// 0 = clearly folded, ~0.5 = halfway (ambiguous on purpose).
///
/// Combines chain straightness (curl ratio) with wrist reach as a
/// geometric mean, so either signal collapsing (bent finger, or
/// straight finger folded at the knuckle as in a Peace sign) pulls the
/// score to ~0. Ramps are deliberately wide (0.50-0.95): a narrow ramp
/// saturates and makes the Peace/OpenPalm boundary a cliff that jitter
/// flips across, while a wide ramp gives half-curled fingers a real
/// ~0.5 score so the margin rule can call the frame ambiguous.
fn extension_scores(features: &HandFeatures) -> [f32; 5] {
    let mut e = [0.0f32; 5];
    for i in 1..5 {
        let straight = ramp(features.curl_ratios[i], 0.50, 0.95);
        let reach = ramp(features.reach_ratios[i], 0.50, 0.95);
        e[i] = (straight * reach).sqrt();
    }
    // Thumb mechanics differ: it extends sideways, so reach is a weaker
    // signal; weight straightness more.
    let straight = ramp(features.curl_ratios[0], 0.55, 0.95);
    let reach = ramp(features.reach_ratios[0], 0.45, 0.92);
    e[0] = 0.65 * straight + 0.35 * reach;
    e
}

/// Weighted mean of terms; weights let a defining finger count more
/// than a supporting one.
fn pattern_score(terms: &[(f32, f32)]) -> f32 {
    let (num, den) = terms
        .iter()
        .fold((0.0f32, 0.0f32), |(n, d), &(v, w)| (n + v * w, d + w));
    if den > 0.0 {
        num / den
    } else {
        0.0
    }
}

/// Score every built-in static pose against the hand and decide with a
/// score floor + margin rule instead of a priority if-chain. The old
/// chain always returned *something* with a fixed fake confidence, so
/// boundary poses fired whichever branch came first; here they return
/// `accepted: None` and the debouncer sees "unknown".
pub fn classify_scored(
    features: &HandFeatures,
    landmarks: &[Point3; 21],
) -> ScoredClassification {
    let e = extension_scores(features);
    let (thumb, index, middle, ring, pinky) = (e[0], e[1], e[2], e[3], e[4]);
    let c = |x: f32| 1.0 - x; // folded-ness

    // Thumb direction scores for ThumbsUp/Down. dy is normalized by
    // palm scale so the ramp is distance-invariant; verticality keeps a
    // sideways thumb (OpenPalm) from counting as "up".
    let thumb_base = landmarks[2];
    let thumb_tip = landmarks[4];
    let dy = (thumb_tip.y - thumb_base.y) / features.palm_scale.max(1e-4);
    let dx = (thumb_tip.x - thumb_base.x).abs() / features.palm_scale.max(1e-4);
    let verticality = ramp(dy.abs() / (dx + dy.abs()).max(1e-4), 0.40, 0.80);
    let thumb_up = ramp(-dy, 0.10, 0.55) * verticality * ramp(thumb, 0.30, 0.70);
    let thumb_down = ramp(dy, 0.10, 0.55) * verticality * ramp(thumb, 0.30, 0.70);

    // Pinch: thumb/index tips touching AND the index reaching away
    // from the wrist. The reach term separates a real pinch from a
    // fist whose thumb happens to rest near the curled index tip.
    let pinch_close = 1.0 - ramp(features.thumb_to_fingertip_dists[0], 0.12, 0.38);
    let pinch_reach = ramp(features.wrist_to_fingertip_dists[1], 0.70, 1.10);
    let pinch = pinch_close * pinch_reach;

    // Pose patterns as (value, weight) terms over extension scores.
    // Fist includes "thumb not pointing up/down" so ThumbsUp wins by a
    // real margin instead of tying with Fist.
    let mut ranked: Vec<(BuiltinGesture, f32)> = vec![
        (
            BuiltinGesture::Fist,
            pattern_score(&[
                (c(index), 1.0),
                (c(middle), 1.0),
                (c(ring), 1.0),
                (c(pinky), 1.0),
                (1.0 - thumb_up.max(thumb_down), 1.0),
            ]),
        ),
        (
            BuiltinGesture::ThumbsUp,
            pattern_score(&[
                (thumb_up, 1.5),
                (c(index), 1.0),
                (c(middle), 1.0),
                (c(ring), 1.0),
                (c(pinky), 1.0),
            ]),
        ),
        (
            BuiltinGesture::ThumbsDown,
            pattern_score(&[
                (thumb_down, 1.5),
                (c(index), 1.0),
                (c(middle), 1.0),
                (c(ring), 1.0),
                (c(pinky), 1.0),
            ]),
        ),
        (
            BuiltinGesture::OpenPalm,
            pattern_score(&[
                (thumb, 1.0),
                (index, 1.0),
                (middle, 1.0),
                (ring, 1.0),
                (pinky, 1.0),
            ]),
        ),
        (
            BuiltinGesture::FourFingers,
            pattern_score(&[
                (c(thumb), 1.0),
                (index, 1.0),
                (middle, 1.0),
                (ring, 1.0),
                (pinky, 1.0),
            ]),
        ),
        (
            BuiltinGesture::ThreeFingers,
            pattern_score(&[
                (index, 1.0),
                (middle, 1.0),
                (ring, 1.0),
                (c(pinky), 1.0),
            ]),
        ),
        (
            BuiltinGesture::Peace,
            pattern_score(&[
                (index, 1.0),
                (middle, 1.0),
                (c(ring), 1.0),
                (c(pinky), 1.0),
            ]),
        ),
        (
            BuiltinGesture::Point,
            pattern_score(&[
                (index, 1.0),
                (c(middle), 1.0),
                (c(ring), 1.0),
                (c(pinky), 1.0),
            ]),
        ),
        (
            BuiltinGesture::ThumbPinky,
            pattern_score(&[
                (thumb, 1.0),
                (c(index), 1.0),
                (c(middle), 1.0),
                (c(ring), 1.0),
                (pinky, 1.0),
            ]),
        ),
        (BuiltinGesture::Pinch, pinch),
    ];
    // Thumb/index tip contact is strong evidence against every open
    // pose (an OK-sign shape otherwise ties Pinch with OpenPalm at
    // 1.0). Damp non-pinch scores by the pinch fit; a fist whose thumb
    // rests near the index has low pinch fit (reach term), so it is
    // barely affected.
    for (g, score) in ranked.iter_mut() {
        if *g != BuiltinGesture::Pinch {
            *score *= 1.0 - 0.25 * pinch;
        }
    }
    ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let result = ScoredClassification {
        ranked,
        accepted: None,
    };
    let accepted = match result.top() {
        Some((g, score)) if score >= MIN_ACCEPT_SCORE && result.margin() >= MIN_ACCEPT_MARGIN => {
            Some((g, score))
        }
        _ => None,
    };
    ScoredClassification { accepted, ..result }
}

/// Classify a hand into a built-in pose, or `None` when the pose is
/// weak or ambiguous (see [`classify_scored`]). The returned score is
/// the real pattern fit, not a fixed constant.
pub fn classify_builtin_gesture(
    features: &HandFeatures,
    landmarks: &[Point3; 21],
) -> Option<(BuiltinGesture, f32)> {
    classify_scored(features, landmarks).accepted
}

/// Japanese display name for a stored gesture ID string.
///
/// IDs stay in English in config files ("Peace", "BothOpenPalm",
/// "Left: Fist + Right: Point", "(None)"); this only maps them for UI
/// display. Unknown IDs (custom gesture names) pass through unchanged.
pub fn gesture_id_display_name(id: &str) -> String {
    if id == "(None)" || id == "None" || id.is_empty() {
        return "（なし）".to_string();
    }
    if let Some(rest) = id.strip_prefix("Left: ") {
        if let Some((left, right)) = rest.split_once(" + Right: ") {
            return format!(
                "左: {} ＋ 右: {}",
                gesture_id_display_name(left),
                gesture_id_display_name(right)
            );
        }
    }
    if let Some(rest) = id.strip_prefix("Both: ") {
        return format!("両手: {}", gesture_id_display_name(rest));
    }
    if let Some(rest) = id.strip_prefix("Both") {
        if BuiltinGesture::all().iter().any(|b| format!("{:?}", b) == rest) {
            return format!("両手{}", gesture_id_display_name(rest));
        }
    }
    for b in BuiltinGesture::all() {
        if format!("{:?}", b) == id {
            return b.display_name().to_string();
        }
    }
    // Bimanual / dynamic IDs that are not BuiltinGesture variants.
    match id {
        "BimanualPinchZoom" => "両手ピンチズーム".to_string(),
        "DoubleClap" => "ダブルクラップ".to_string(),
        "ContinuousVolume" => "連続音量".to_string(),
        "ContinuousScroll" => "連続スクロール".to_string(),
        "ContinuousScrub" => "連続シーク".to_string(),
        "ContinuousZoom" => "連続ズーム".to_string(),
        _ => id.to_string(),
    }
}
