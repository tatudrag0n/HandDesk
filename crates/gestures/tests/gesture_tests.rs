//! Unit tests for gesture feature extraction, classification, recording, and debouncing.

use gestures::*;
use tracker::Point3;

/// Helper to generate a baseline synthetic hand with straight extended fingers.
fn make_extended_hand() -> [Point3; 21] {
    let mut lm = [Point3::default(); 21];
    // Wrist at origin
    lm[0] = Point3::new(0.5, 0.8, 0.0);

    // Thumb extending up-left
    lm[1] = Point3::new(0.46, 0.75, 0.0);
    lm[2] = Point3::new(0.42, 0.70, 0.0);
    lm[3] = Point3::new(0.38, 0.65, 0.0);
    lm[4] = Point3::new(0.34, 0.60, 0.0);

    // Index finger extending straight up
    lm[5] = Point3::new(0.47, 0.65, 0.0);
    lm[6] = Point3::new(0.47, 0.55, 0.0);
    lm[7] = Point3::new(0.47, 0.45, 0.0);
    lm[8] = Point3::new(0.47, 0.35, 0.0);

    // Middle finger extending straight up
    lm[9] = Point3::new(0.50, 0.63, 0.0);
    lm[10] = Point3::new(0.50, 0.52, 0.0);
    lm[11] = Point3::new(0.50, 0.42, 0.0);
    lm[12] = Point3::new(0.50, 0.32, 0.0);

    // Ring finger extending straight up
    lm[13] = Point3::new(0.53, 0.65, 0.0);
    lm[14] = Point3::new(0.53, 0.55, 0.0);
    lm[15] = Point3::new(0.53, 0.46, 0.0);
    lm[16] = Point3::new(0.53, 0.37, 0.0);

    // Pinky finger extending straight up
    lm[17] = Point3::new(0.56, 0.68, 0.0);
    lm[18] = Point3::new(0.56, 0.60, 0.0);
    lm[19] = Point3::new(0.56, 0.52, 0.0);
    lm[20] = Point3::new(0.56, 0.44, 0.0);

    lm
}

/// Helper to curl a specific finger chain in-place.
fn curl_finger(lm: &mut [Point3; 21], mcp: usize, pip: usize, dip: usize, tip: usize) {
    let mcp_pt = lm[mcp];
    // Curl TIP back towards MCP
    lm[pip] = Point3::new(mcp_pt.x + 0.02, mcp_pt.y + 0.03, -0.02);
    lm[dip] = Point3::new(mcp_pt.x + 0.01, mcp_pt.y + 0.06, -0.01);
    lm[tip] = Point3::new(mcp_pt.x, mcp_pt.y + 0.04, 0.0);
}

#[test]
fn test_open_palm_classification() {
    let landmarks = make_extended_hand();
    let features = extract_hand_features(&landmarks);

    assert_eq!(features.curls[Finger::Index as usize], FingerCurl::Open);
    assert_eq!(features.curls[Finger::Middle as usize], FingerCurl::Open);
    assert!(features.open_finger_count >= 4);

    let result = classify_builtin_gesture(&features, &landmarks);
    assert!(result.is_some());
    let (gesture, conf) = result.unwrap();
    assert_eq!(gesture, BuiltinGesture::OpenPalm);
    assert!(conf > 0.85);
}

#[test]
fn test_point_gesture_classification() {
    let mut landmarks = make_extended_hand();
    // Curl middle, ring, pinky
    curl_finger(&mut landmarks, 9, 10, 11, 12);
    curl_finger(&mut landmarks, 13, 14, 15, 16);
    curl_finger(&mut landmarks, 17, 18, 19, 20);

    let features = extract_hand_features(&landmarks);
    assert_eq!(features.curls[Finger::Index as usize], FingerCurl::Open);
    assert_eq!(features.curls[Finger::Middle as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Ring as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Pinky as usize], FingerCurl::Curled);

    let result = classify_builtin_gesture(&features, &landmarks);
    assert!(result.is_some());
    let (gesture, conf) = result.unwrap();
    assert_eq!(gesture, BuiltinGesture::Point);
    assert!(conf > 0.85);
}

#[test]
fn test_peace_sign_classification() {
    let mut landmarks = make_extended_hand();
    // Curl ring and pinky
    curl_finger(&mut landmarks, 13, 14, 15, 16);
    curl_finger(&mut landmarks, 17, 18, 19, 20);

    let features = extract_hand_features(&landmarks);
    assert_eq!(features.curls[Finger::Index as usize], FingerCurl::Open);
    assert_eq!(features.curls[Finger::Middle as usize], FingerCurl::Open);
    assert_eq!(features.curls[Finger::Ring as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Pinky as usize], FingerCurl::Curled);

    let result = classify_builtin_gesture(&features, &landmarks);
    assert!(result.is_some());
    let (gesture, _) = result.unwrap();
    assert_eq!(gesture, BuiltinGesture::Peace);
}

#[test]
fn test_pinch_classification() {
    let mut landmarks = make_extended_hand();
    // Touch index tip (8) and thumb tip (4) together
    landmarks[4] = Point3::new(0.44, 0.45, 0.0);
    landmarks[8] = Point3::new(0.44, 0.45, 0.0);

    let features = extract_hand_features(&landmarks);
    let result = classify_builtin_gesture(&features, &landmarks);
    assert!(result.is_some());
    let (gesture, conf) = result.unwrap();
    assert_eq!(gesture, BuiltinGesture::Pinch);
    assert!(conf > 0.90);
}

#[test]
fn test_custom_gesture_recording_and_matching() {
    let landmarks = make_extended_hand();
    let features = extract_hand_features(&landmarks);

    let mut recorder = GestureRecorder::new("CustomSpread", 10);
    for _ in 0..10 {
        recorder.add_sample(&features);
    }
    assert!(recorder.is_complete());

    let template = recorder.finish().expect("Must finalize template");
    assert_eq!(template.name, "CustomSpread");

    // Match exact same features against the template
    let templates = [template];
    let matched = match_custom_gestures(&features, &templates, 0.85);
    assert!(matched.is_some());
    let (name, score) = matched.unwrap();
    assert_eq!(name, "CustomSpread");
    assert!(score > 0.95);
}

#[test]
fn test_debouncer_is_time_based_not_frame_based() {
    // 180ms trigger hold / 120ms release hold.
    let mut debouncer = GestureDebouncer::new(180.0, 120.0);
    let gesture = GestureId::Builtin(BuiltinGesture::Fist);

    // Seen at t=0 and t=100ms: not held long enough yet, even though
    // that is already several frames at high fps.
    assert!(debouncer.update_at(Some(gesture.clone()), 0.9, 0.0).is_none());
    assert!(debouncer.update_at(Some(gesture.clone()), 0.9, 0.10).is_none());

    // At t=200ms the hold is satisfied and it triggers.
    let det = debouncer
        .update_at(Some(gesture.clone()), 0.9, 0.20)
        .expect("held past trigger_hold_ms");
    assert_eq!(det.id, gesture);
    assert!(det.is_newly_triggered);

    // Brief 50ms dropout: release hysteresis keeps it active.
    assert!(debouncer.update_at(None, 0.0, 0.25).is_some());
    assert!(debouncer.update_at(None, 0.0, 0.30).is_some());

    // Missing for 150ms total (> release hold): released.
    assert!(debouncer.update_at(None, 0.0, 0.40).is_none());
}

#[test]
fn test_debouncer_same_timing_at_any_fps() {
    let gesture = GestureId::Builtin(BuiltinGesture::Peace);
    for fps in [15.0f32, 30.0, 60.0, 120.0] {
        let mut debouncer = GestureDebouncer::new(180.0, 120.0);
        let mut triggered_at = None;
        for frame in 0..=(fps as usize) {
            let t = frame as f32 / fps;
            if let Some(det) = debouncer.update_at(Some(gesture.clone()), 0.9, t) {
                if det.is_newly_triggered {
                    triggered_at = Some(t);
                    break;
                }
            }
        }
        let t = triggered_at.expect("must trigger within 1s");
        // Trigger time is ~180ms regardless of frame rate (within one frame).
        assert!(
            (0.18..=0.18 + 1.0 / fps + 0.001).contains(&t),
            "fps={fps} triggered at {t}s"
        );
    }
}

#[test]
fn test_debouncer_transient_misclassification_never_fires() {
    // A wrong pose flashing for 100ms during a transition must not fire.
    let mut debouncer = GestureDebouncer::new(180.0, 120.0);
    let wrong = GestureId::Builtin(BuiltinGesture::OpenPalm);
    for t in [0.0, 0.033, 0.066, 0.099] {
        assert!(debouncer.update_at(Some(wrong.clone()), 0.9, t).is_none());
    }
    assert!(debouncer.update_at(None, 0.0, 0.132).is_none());
}

/// Half-curl a finger: each joint bends `bend_deg` further than the last,
/// producing a claw-like finger between extended and folded.
fn half_curl(lm: &mut [Point3; 21], mcp: usize, bend_deg: f32) {
    let m = lm[mcp];
    let seg = |a: Point3, b: Point3| ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
    let lens = [
        seg(lm[mcp], lm[mcp + 1]),
        seg(lm[mcp + 1], lm[mcp + 2]),
        seg(lm[mcp + 2], lm[mcp + 3]),
    ];
    let (mut x, mut y) = (m.x, m.y);
    for (i, l) in lens.iter().enumerate() {
        let th = (bend_deg * i as f32).to_radians();
        x += th.sin() * l;
        y -= th.cos() * l;
        lm[mcp + 1 + i] = Point3::new(x, y, 0.0);
    }
}

#[test]
fn test_boundary_peace_palm_is_unknown_not_misclassified() {
    // Ring/pinky half-curled: between Peace and OpenPalm. The scored
    // classifier must refuse (unknown) instead of guessing either way.
    let mut landmarks = make_extended_hand();
    half_curl(&mut landmarks, 13, 55.0);
    half_curl(&mut landmarks, 17, 55.0);
    let features = extract_hand_features(&landmarks);
    let scored = classify_scored(&features, &landmarks);
    assert!(
        scored.accepted.is_none(),
        "boundary pose must be unknown, ranked={:?} margin={:.3}",
        scored.ranked,
        scored.margin()
    );
    assert!(classify_builtin_gesture(&features, &landmarks).is_none());
}

#[test]
fn test_clear_poses_have_real_margin() {
    // Clear Peace: top score high, margin over runner-up comfortable.
    let mut landmarks = make_extended_hand();
    fold_at_mcp(&mut landmarks, 13, 14, 15, 16);
    fold_at_mcp(&mut landmarks, 17, 18, 19, 20);
    let features = extract_hand_features(&landmarks);
    let scored = classify_scored(&features, &landmarks);
    assert_eq!(scored.top().unwrap().0, BuiltinGesture::Peace);
    assert!(scored.top().unwrap().1 > 0.9);
    assert!(scored.margin() > 0.15, "margin={:.3}", scored.margin());
    assert_eq!(scored.accepted.unwrap().0, BuiltinGesture::Peace);
}

#[test]
fn test_thumbs_up_beats_fist_by_margin() {
    let mut landmarks = make_extended_hand();
    curl_finger(&mut landmarks, 5, 6, 7, 8);
    curl_finger(&mut landmarks, 9, 10, 11, 12);
    curl_finger(&mut landmarks, 13, 14, 15, 16);
    curl_finger(&mut landmarks, 17, 18, 19, 20);
    // Thumb pointing straight up.
    landmarks[1] = Point3::new(0.46, 0.75, 0.0);
    landmarks[2] = Point3::new(0.44, 0.72, 0.0);
    landmarks[3] = Point3::new(0.43, 0.62, 0.0);
    landmarks[4] = Point3::new(0.42, 0.52, 0.0);
    let features = extract_hand_features(&landmarks);
    let scored = classify_scored(&features, &landmarks);
    assert_eq!(
        scored.accepted.map(|(g, _)| g),
        Some(BuiltinGesture::ThumbsUp),
        "ranked={:?}",
        scored.ranked
    );
}

#[test]
fn test_fist_classification_not_pinch() {
    let mut landmarks = make_extended_hand();
    // Curl all four fingers
    curl_finger(&mut landmarks, 5, 6, 7, 8);
    curl_finger(&mut landmarks, 9, 10, 11, 12);
    curl_finger(&mut landmarks, 13, 14, 15, 16);
    curl_finger(&mut landmarks, 17, 18, 19, 20);

    // Place thumb tip near the curled index finger (as in a natural fist)
    landmarks[4] = Point3::new(landmarks[8].x + 0.02, landmarks[8].y + 0.01, 0.0);

    let features = extract_hand_features(&landmarks);
    assert_eq!(features.curls[Finger::Index as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Middle as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Ring as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Pinky as usize], FingerCurl::Curled);

    let result = classify_builtin_gesture(&features, &landmarks);
    assert!(result.is_some());
    let (gesture, conf) = result.unwrap();
    // Must be Fist, NOT Pinch
    assert_eq!(gesture, BuiltinGesture::Fist);
    assert!(conf >= 0.90);
}

fn make_test_hand(handedness: tracker::Handedness, palm_center_x: f32, is_pinch: bool) -> tracker::Hand {
    let mut lm = make_extended_hand();
    // Translate hand X
    let dx = palm_center_x - lm[9].x;
    for pt in &mut lm {
        pt.x += dx;
    }
    if is_pinch {
        // Bring thumb tip (4) and index tip (8) close together
        lm[4] = Point3::new(lm[9].x - 0.01, lm[9].y - 0.10, 0.0);
        lm[8] = Point3::new(lm[9].x + 0.01, lm[9].y - 0.10, 0.0);
    }
    tracker::Hand {
        hand_index: if handedness == tracker::Handedness::Left { 0 } else { 1 },
        handedness,
        score: 0.95,
        bbox: tracker::BoundingBox::new(palm_center_x - 0.1, 0.2, palm_center_x + 0.1, 0.8),
        landmarks: lm,
        world_landmarks: lm,
    }
}

#[test]
fn test_bimanual_pinch_zoom_detection() {
    let mut tracker = BimanualMotionTracker::new();

    // Frame 1: Left hand at 0.35, Right hand at 0.65, both pinching
    let hand_l = make_test_hand(tracker::Handedness::Left, 0.35, true);
    let hand_r = make_test_hand(tracker::Handedness::Right, 0.65, true);
    let hands = vec![hand_l, hand_r];
    let gestures = vec![
        Some(DetectedGesture {
            id: GestureId::Builtin(BuiltinGesture::Pinch),
            confidence: 0.9,
            hold_frames: 2,
            hold_ms: 0.0,
            is_newly_triggered: false,
        }),
        Some(DetectedGesture {
            id: GestureId::Builtin(BuiltinGesture::Pinch),
            confidence: 0.9,
            hold_frames: 2,
            hold_ms: 0.0,
            is_newly_triggered: false,
        }),
    ];

    let state1 = tracker.update(&hands, &gestures, 0.0);
    assert!(state1.both_hands_present);
    assert!(state1.is_bimanual_pinch);
    assert_eq!(state1.detected_bimanual_gesture.as_deref(), Some("BimanualPinchZoom"));

    // Frame 2: Pull hands apart (separation increases to 0.25 and 0.75)
    let hand_l2 = make_test_hand(tracker::Handedness::Left, 0.25, true);
    let hand_r2 = make_test_hand(tracker::Handedness::Right, 0.75, true);
    let hands2 = vec![hand_l2, hand_r2];
    let state2 = tracker.update(&hands2, &gestures, 0.033);

    assert!(state2.is_bimanual_pinch);
    assert!(state2.distance_delta > 0.0, "Hands moved apart");
    assert!(state2.zoom_ticks > 0, "Pulling away should trigger zoom in ticks");

    // Frame 3: Push hands together (separation shrinks to 0.40 and 0.60)
    let hand_l3 = make_test_hand(tracker::Handedness::Left, 0.40, true);
    let hand_r3 = make_test_hand(tracker::Handedness::Right, 0.60, true);
    let hands3 = vec![hand_l3, hand_r3];
    let state3 = tracker.update(&hands3, &gestures, 0.066);

    assert!(state3.distance_delta < 0.0, "Hands moved closer together");
    assert!(state3.zoom_ticks < 0, "Pushing together should trigger zoom out ticks");
}

#[test]
fn test_single_hand_motion_tracker_volume_ticks() {
    let mut motion = SingleHandMotionTracker::new();

    // T = 0: Initial pose held at Y = 0.50
    let hand0 = make_test_hand(tracker::Handedness::Right, 0.5, false);
    let (y0, x0) = motion.update(Some(&hand0), true);
    assert_eq!((y0, x0), (0, 0));

    // Move hand up: Y changes from 0.50 to 0.40 (in camera coords, 0 is top, so 0.40 is UP)
    let mut hand_up = hand0.clone();
    hand_up.landmarks[9].y = 0.40;
    let (y_up, _) = motion.update(Some(&hand_up), true);
    assert!(y_up > 0, "Moving hand upward should produce positive Y ticks");

    // Move hand down: Y changes to 0.60 (DOWN)
    let mut hand_down = hand0.clone();
    hand_down.landmarks[9].y = 0.60;
    let (y_down, _) = motion.update(Some(&hand_down), true);
    assert!(y_down < 0, "Moving hand downward should produce negative Y ticks");
}

#[test]
fn test_bimanual_double_clap_detection() {
    let mut tracker = BimanualMotionTracker::new();
    let gestures = vec![None, None];

    // Clap 1 - Approach: Hands start separated at D = 0.40
    let hand_l0 = make_test_hand(tracker::Handedness::Left, 0.30, false);
    let hand_r0 = make_test_hand(tracker::Handedness::Right, 0.70, false);
    let _ = tracker.update(&[hand_l0, hand_r0], &gestures, 0.0);

    // Clap 1 - Contact: Hands close rapidly into physical contact (D = 0.04 < 0.11)
    let hand_l1 = make_test_hand(tracker::Handedness::Left, 0.48, false);
    let hand_r1 = make_test_hand(tracker::Handedness::Right, 0.52, false);
    let s1 = tracker.update(&[hand_l1, hand_r1], &gestures, 0.08);
    assert!(!s1.is_double_clap);

    // Clap 1 - Rebound: Hands separate back out (D = 0.30 > 0.16) -> Clap 1 recorded!
    let hand_l2 = make_test_hand(tracker::Handedness::Left, 0.35, false);
    let hand_r2 = make_test_hand(tracker::Handedness::Right, 0.65, false);
    let s2 = tracker.update(&[hand_l2, hand_r2], &gestures, 0.16);
    assert!(!s2.is_double_clap);

    // Clap 2 - Contact: Hands close rapidly into physical contact again (D = 0.04)
    let hand_l3 = make_test_hand(tracker::Handedness::Left, 0.48, false);
    let hand_r3 = make_test_hand(tracker::Handedness::Right, 0.52, false);
    let s3 = tracker.update(&[hand_l3, hand_r3], &gestures, 0.38);
    assert!(!s3.is_double_clap);

    // Clap 2 - Rebound: Hands separate back out (D = 0.30 > 0.16) -> Double Clap fires!
    let hand_l4 = make_test_hand(tracker::Handedness::Left, 0.35, false);
    let hand_r4 = make_test_hand(tracker::Handedness::Right, 0.65, false);
    let s4 = tracker.update(&[hand_l4, hand_r4], &gestures, 0.46);
    assert!(s4.is_double_clap, "Two sharp claps within 1.15s must trigger double clap");
    assert_eq!(s4.detected_bimanual_gesture.as_deref(), Some("DoubleClap"));
}

#[test]
fn test_resting_hands_never_trigger_clap() {
    let mut tracker = BimanualMotionTracker::new();
    let gestures = vec![None, None];

    // Simulate hands resting on desk / keyboard with small natural jitter
    for i in 0..30 {
        let t = (i as f32) * 0.05;
        let jitter = if i % 2 == 0 { 0.01 } else { -0.01 };
        let hand_l = make_test_hand(tracker::Handedness::Left, 0.40 + jitter, false);
        let hand_r = make_test_hand(tracker::Handedness::Right, 0.60 - jitter, false);
        let s = tracker.update(&[hand_l, hand_r], &gestures, t);
        assert!(!s.is_double_clap, "Resting hands must NEVER false-trigger a clap");
    }
}

/// Fold a finger at the MCP knuckle only, keeping the finger itself
/// straight (pointing back down toward the wrist). This is how ring and
/// pinky often look in a real Peace sign; curl ratio stays ~1.0, so this
/// used to be misread as an open finger (Peace -> OpenPalm).
fn fold_at_mcp(lm: &mut [Point3; 21], mcp: usize, pip: usize, dip: usize, tip: usize) {
    let m = lm[mcp];
    let (p, d, t) = (lm[pip], lm[dip], lm[tip]);
    let seg = |a: Point3, b: Point3| ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
    let (l1, l2, l3) = (seg(m, p), seg(p, d), seg(d, t));
    // Straight chain rotated 180 degrees at the knuckle: back toward wrist (+y).
    lm[pip] = Point3::new(m.x, m.y + l1, 0.0);
    lm[dip] = Point3::new(m.x, m.y + l1 + l2, 0.0);
    lm[tip] = Point3::new(m.x, m.y + l1 + l2 + l3, 0.0);
}

#[test]
fn test_peace_with_knuckle_folded_ring_pinky() {
    let mut landmarks = make_extended_hand();
    fold_at_mcp(&mut landmarks, 13, 14, 15, 16);
    fold_at_mcp(&mut landmarks, 17, 18, 19, 20);

    let features = extract_hand_features(&landmarks);
    // The folded fingers are straight, so curl ratio alone says "open"...
    assert!(features.curl_ratios[Finger::Ring as usize] > 0.9);
    // ...but reach exposes the fold.
    assert!(features.reach_ratios[Finger::Ring as usize] < 0.58);
    assert_eq!(features.curls[Finger::Ring as usize], FingerCurl::Curled);
    assert_eq!(features.curls[Finger::Pinky as usize], FingerCurl::Curled);

    let (gesture, _) = classify_builtin_gesture(&features, &landmarks).unwrap();
    assert_eq!(gesture, BuiltinGesture::Peace);
}

#[test]
fn test_three_fingers_with_knuckle_folded_pinky() {
    let mut landmarks = make_extended_hand();
    fold_at_mcp(&mut landmarks, 17, 18, 19, 20);
    let features = extract_hand_features(&landmarks);
    let (gesture, _) = classify_builtin_gesture(&features, &landmarks).unwrap();
    assert_eq!(gesture, BuiltinGesture::ThreeFingers);
}

#[test]
fn test_point_with_knuckle_folded_others() {
    let mut landmarks = make_extended_hand();
    fold_at_mcp(&mut landmarks, 9, 10, 11, 12);
    fold_at_mcp(&mut landmarks, 13, 14, 15, 16);
    fold_at_mcp(&mut landmarks, 17, 18, 19, 20);
    let features = extract_hand_features(&landmarks);
    let (gesture, _) = classify_builtin_gesture(&features, &landmarks).unwrap();
    assert_eq!(gesture, BuiltinGesture::Point);
}

#[test]
fn test_four_fingers_thumb_tucked() {
    let mut landmarks = make_extended_hand();
    // Tuck thumb across the palm so it is not extended.
    landmarks[3] = Point3::new(0.50, 0.70, 0.0);
    landmarks[4] = Point3::new(0.54, 0.68, 0.0);
    let features = extract_hand_features(&landmarks);
    let (gesture, _) = classify_builtin_gesture(&features, &landmarks).unwrap();
    assert_eq!(gesture, BuiltinGesture::FourFingers);
}

#[test]
fn test_open_palm_slightly_bent_still_open() {
    let mut landmarks = make_extended_hand();
    // Bend every fingertip segment slightly (relaxed open hand).
    for tip in [8usize, 12, 16, 20] {
        landmarks[tip].x += 0.02;
        landmarks[tip].y += 0.03;
    }
    let features = extract_hand_features(&landmarks);
    assert!(features.open_finger_count >= 4);
    let (gesture, _) = classify_builtin_gesture(&features, &landmarks).unwrap();
    assert_eq!(gesture, BuiltinGesture::OpenPalm);
}
