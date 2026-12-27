//! Temporal gesture debouncing and hysteresis state machine.
//!
//! Timing is wall-clock based (milliseconds), not frame-count based:
//! the old frame-count version required only 2 frames (~66ms at
//! 30fps, ~33ms at 60fps), so a transient misclassification during a
//! pose transition fired immediately, and the effective hold time
//! changed with camera fps. Now a candidate pose must be held
//! continuously for `trigger_hold_ms` (default 180ms) before it
//! activates, and an active pose survives dropouts shorter than
//! `release_hold_ms` (default 120ms) so single-frame classification
//! gaps do not release/retrigger it.

/// Identifier for any recognized gesture (either built-in or custom).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GestureId {
    Builtin(crate::classifier::BuiltinGesture),
    Custom(String),
}

impl GestureId {
    pub fn display_name(&self) -> String {
        match self {
            GestureId::Builtin(b) => b.display_name().to_string(),
            GestureId::Custom(name) => format!("カスタム: {name}"),
        }
    }
}

/// Output of the debouncing pipeline with hold duration tracking.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DetectedGesture {
    pub id: GestureId,
    pub confidence: f32,
    /// Frames since activation (kept for dispatcher hold checks).
    pub hold_frames: usize,
    /// Milliseconds since activation.
    pub hold_ms: f32,
    pub is_newly_triggered: bool,
}

pub const DEFAULT_TRIGGER_HOLD_MS: f32 = 180.0;
pub const DEFAULT_RELEASE_HOLD_MS: f32 = 120.0;

/// Debouncer that filters noisy transient classifications.
#[derive(Debug, Clone)]
pub struct GestureDebouncer {
    candidate: Option<GestureId>,
    candidate_since_sec: f32,
    active_gesture: Option<GestureId>,
    active_confidence: f32,
    active_since_sec: f32,
    hold_frames: usize,
    missing_since_sec: Option<f32>,
    trigger_hold_ms: f32,
    release_hold_ms: f32,
    last_now_sec: f32,
}

impl GestureDebouncer {
    pub fn new(trigger_hold_ms: f32, release_hold_ms: f32) -> Self {
        Self {
            candidate: None,
            candidate_since_sec: 0.0,
            active_gesture: None,
            active_confidence: 0.0,
            active_since_sec: 0.0,
            hold_frames: 0,
            missing_since_sec: None,
            trigger_hold_ms: trigger_hold_ms.clamp(0.0, 2000.0),
            release_hold_ms: release_hold_ms.clamp(0.0, 2000.0),
            last_now_sec: 0.0,
        }
    }

    pub fn set_timing(&mut self, trigger_hold_ms: f32, release_hold_ms: f32) {
        self.trigger_hold_ms = trigger_hold_ms.clamp(0.0, 2000.0);
        self.release_hold_ms = release_hold_ms.clamp(0.0, 2000.0);
    }

    pub fn trigger_hold_ms(&self) -> f32 {
        self.trigger_hold_ms
    }

    pub fn release_hold_ms(&self) -> f32 {
        self.release_hold_ms
    }

    pub fn reset(&mut self) {
        self.candidate = None;
        self.active_gesture = None;
        self.active_confidence = 0.0;
        self.hold_frames = 0;
        self.missing_since_sec = None;
    }

    fn active_output(&mut self, now_sec: f32, newly: bool) -> Option<DetectedGesture> {
        self.active_gesture.as_ref().map(|g| DetectedGesture {
            id: g.clone(),
            confidence: self.active_confidence,
            hold_frames: self.hold_frames,
            hold_ms: ((now_sec - self.active_since_sec).max(0.0)) * 1000.0,
            is_newly_triggered: newly,
        })
    }

    /// Process a raw classified gesture candidate at `now_sec`
    /// (monotonic seconds, same clock as the pipeline timestamp).
    pub fn update_at(
        &mut self,
        raw_gesture: Option<GestureId>,
        confidence: f32,
        now_sec: f32,
    ) -> Option<DetectedGesture> {
        // Guard against a restarted clock: never let time run backwards.
        let now_sec = now_sec.max(self.last_now_sec);
        self.last_now_sec = now_sec;

        match raw_gesture {
            Some(gesture) => {
                self.missing_since_sec = None;

                if self.active_gesture.as_ref() == Some(&gesture) {
                    self.hold_frames += 1;
                    self.active_confidence = confidence;
                    self.candidate = None;
                    return self.active_output(now_sec, false);
                }

                if self.candidate.as_ref() != Some(&gesture) {
                    self.candidate = Some(gesture.clone());
                    self.candidate_since_sec = now_sec;
                }

                let held_ms = (now_sec - self.candidate_since_sec).max(0.0) * 1000.0;
                if held_ms >= self.trigger_hold_ms {
                    self.active_gesture = Some(gesture);
                    self.active_confidence = confidence;
                    self.active_since_sec = now_sec;
                    self.hold_frames = 1;
                    self.candidate = None;
                    return self.active_output(now_sec, true);
                }

                // Candidate still building up: keep any active gesture
                // alive so a pose transition does not flicker off/on.
                if self.active_gesture.is_some() {
                    self.hold_frames += 1;
                    return self.active_output(now_sec, false);
                }
                None
            }
            None => {
                self.candidate = None;
                if self.active_gesture.is_some() {
                    let since = *self.missing_since_sec.get_or_insert(now_sec);
                    let missing_ms = (now_sec - since).max(0.0) * 1000.0;
                    if missing_ms >= self.release_hold_ms {
                        self.active_gesture = None;
                        self.hold_frames = 0;
                        self.missing_since_sec = None;
                        None
                    } else {
                        self.hold_frames += 1;
                        self.active_output(now_sec, false)
                    }
                } else {
                    None
                }
            }
        }
    }
}

impl Default for GestureDebouncer {
    fn default() -> Self {
        Self::new(DEFAULT_TRIGGER_HOLD_MS, DEFAULT_RELEASE_HOLD_MS)
    }
}
