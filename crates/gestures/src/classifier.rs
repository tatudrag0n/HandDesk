//! Built-in rule-based gesture classification.

use crate::features::{Finger, FingerCurl, HandFeatures};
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

/// Classify a hand's geometric features into one of the built-in poses, if matching.
pub fn classify_builtin_gesture(
    features: &HandFeatures,
    landmarks: &[Point3; 21],
) -> Option<(BuiltinGesture, f32)> {
    let curls = &features.curls;
    let dists = &features.thumb_to_fingertip_dists;

    let index_curled = curls[Finger::Index as usize] == FingerCurl::Curled;
    let middle_curled = curls[Finger::Middle as usize] == FingerCurl::Curled;
    let ring_curled = curls[Finger::Ring as usize] == FingerCurl::Curled;
    let pinky_curled = curls[Finger::Pinky as usize] == FingerCurl::Curled;

    let index_ratio = features.curl_ratios[Finger::Index as usize];
    let middle_ratio = features.curl_ratios[Finger::Middle as usize];
    let ring_ratio = features.curl_ratios[Finger::Ring as usize];
    let _pinky_ratio = features.curl_ratios[Finger::Pinky as usize];

    let non_thumb_curled_count = [Finger::Index, Finger::Middle, Finger::Ring, Finger::Pinky]
        .into_iter()
        .filter(|&f| curls[f as usize] == FingerCurl::Curled)
        .count();
    let any_non_thumb_open = [Finger::Index, Finger::Middle, Finger::Ring, Finger::Pinky]
        .into_iter()
        .any(|f| curls[f as usize] == FingerCurl::Open);

    // 1. Fist or ThumbsUp check (Priority check for closed hand poses)
    if (non_thumb_curled_count >= 3 && !any_non_thumb_open)
        || (index_curled && middle_curled && ring_curled && pinky_curled)
        || (features.open_finger_count == 0 && curls[Finger::Index as usize] != FingerCurl::Open)
    {
        let thumb_base = landmarks[2];
        let thumb_tip = landmarks[4];
        let dy = thumb_tip.y - thumb_base.y; // in image space, negative y is upward
        let dx = (thumb_tip.x - thumb_base.x).abs();

        // Thumb pointing upward and extended (either Open or ratio >= 0.70)
        let thumb_ratio = features.curl_ratios[Finger::Thumb as usize];
        let thumb_extended = features.curls[Finger::Thumb as usize] == FingerCurl::Open || thumb_ratio >= 0.70;
        if dy < -0.025 && dy.abs() > dx * 0.45 && thumb_extended {
            return Some((BuiltinGesture::ThumbsUp, 0.92));
        }
        if dy > 0.025 && dy.abs() > dx * 0.45 && thumb_extended {
            return Some((BuiltinGesture::ThumbsDown, 0.92));
        }

        // All fingers curled into palm: definite Fist!
        return Some((BuiltinGesture::Fist, 0.95));
    }

    let thumb_ratio = features.curl_ratios[Finger::Thumb as usize];
    let thumb_extended = features.curls[Finger::Thumb as usize] == FingerCurl::Open || thumb_ratio >= 0.70;
    // "Extended" must also reach away from the wrist: a straight finger
    // folded at the knuckle (typical ring/pinky in a Peace sign) has a
    // high curl ratio but low reach, and previously counted as extended,
    // pushing Peace into OpenPalm.
    let reaches = |f: Finger| features.reach_ratios[f as usize] >= 0.68;
    let index_extended = curls[Finger::Index as usize] == FingerCurl::Open
        || (index_ratio >= 0.68 && reaches(Finger::Index));
    let middle_extended = curls[Finger::Middle as usize] == FingerCurl::Open
        || (middle_ratio >= 0.68 && reaches(Finger::Middle));
    let ring_extended = curls[Finger::Ring as usize] == FingerCurl::Open
        || (ring_ratio >= 0.65 && reaches(Finger::Ring));
    let pinky_ratio = features.curl_ratios[Finger::Pinky as usize];
    let pinky_extended = curls[Finger::Pinky as usize] == FingerCurl::Open
        || (pinky_ratio >= 0.65 && reaches(Finger::Pinky));

    // 2. Pinch: Thumb tip and Index tip touching, while Index is reaching out (NOT curled into a fist)
    if dists[0] < 0.28 && curls[Finger::Index as usize] != FingerCurl::Curled {
        let conf = ((0.28 - dists[0]) / 0.28).clamp(0.6, 1.0);
        return Some((BuiltinGesture::Pinch, conf));
    }

    // 3. Thumb & Pinky (Shaka / RockOn): Thumb & Pinky extended, others curled
    if thumb_extended && pinky_extended && index_curled && middle_curled && ring_curled {
        return Some((BuiltinGesture::ThumbPinky, 0.92));
    }

    // 4. Point: Index extended, other 3 fingers not extended
    if index_extended && !middle_extended && !ring_extended && !pinky_extended {
        return Some((BuiltinGesture::Point, 0.92));
    }

    // 5. Three Fingers: Index, Middle, Ring extended, Pinky not extended
    if index_extended && middle_extended && ring_extended && !pinky_extended {
        return Some((BuiltinGesture::ThreeFingers, 0.90));
    }

    // 6. Peace (V-Sign): Index and Middle extended, Ring and Pinky not
    // extended (folded at the knuckle counts as not extended via reach).
    if index_extended && middle_extended && !ring_extended && !pinky_extended {
        return Some((BuiltinGesture::Peace, 0.90));
    }

    // 7. Four Fingers: Index, Middle, Ring, Pinky open, Thumb curled
    if index_extended && middle_extended && ring_extended && pinky_extended && !thumb_extended {
        return Some((BuiltinGesture::FourFingers, 0.90));
    }

    // 5. Open Palm: At least 4 fingers extended open, OR 3 non-thumb fingers open with no finger curled
    let non_thumb_open_count = [Finger::Index, Finger::Middle, Finger::Ring, Finger::Pinky]
        .into_iter()
        .filter(|&f| curls[f as usize] == FingerCurl::Open)
        .count();
    let any_non_thumb_curled = [Finger::Index, Finger::Middle, Finger::Ring, Finger::Pinky]
        .into_iter()
        .any(|f| curls[f as usize] == FingerCurl::Curled);

    if features.open_finger_count >= 4 || (non_thumb_open_count >= 3 && !any_non_thumb_curled) {
        return Some((BuiltinGesture::OpenPalm, 0.95));
    }

    None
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
