//! Heads-Up Display (HUD) overlay for real-time telemetry and performance profiling.

use crate::pipeline::PipelineTimings;
use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Ui};
use gestures::DetectedGesture;
use std::collections::VecDeque;
use std::time::Instant;
use tracker::HandFrame;

pub struct HudOverlay {
    frame_times: VecDeque<Instant>,
    smoothed_fps: f32,
    last_update: Instant,
}

impl HudOverlay {
    pub fn new() -> Self {
        Self {
            frame_times: VecDeque::with_capacity(60),
            smoothed_fps: 0.0,
            last_update: Instant::now(),
        }
    }

    /// Record a rendered frame and update the rolling FPS metric.
    pub fn record_frame(&mut self) {
        let now = Instant::now();
        self.frame_times.push_back(now);

        // Keep timestamps within the last 1.0 second
        while let Some(&front) = self.frame_times.front() {
            if now.duration_since(front).as_secs_f32() > 1.0 {
                self.frame_times.pop_front();
            } else {
                break;
            }
        }

        // Smooth FPS calculation
        if now.duration_since(self.last_update).as_secs_f32() > 0.1 {
            let count = self.frame_times.len();
            if count > 1 {
                if let Some(&first) = self.frame_times.front() {
                    let elapsed = now.duration_since(first).as_secs_f32();
                    if elapsed > 0.0 {
                        let instant_fps = (count - 1) as f32 / elapsed;
                        self.smoothed_fps = self.smoothed_fps * 0.8 + instant_fps * 0.2;
                    }
                }
            }
            self.last_update = now;
        }
    }

    #[allow(dead_code)]
    pub fn fps(&self) -> f32 {
        self.smoothed_fps
    }

    /// Render HUD overlay in the top-left corner of the canvas.
    pub fn render(
        &mut self,
        ui: &mut Ui,
        canvas_rect: Rect,
        timings: &PipelineTimings,
        hand_frame: &HandFrame,
        detected_gestures: &[Option<DetectedGesture>],
        cursor_engaged: bool,
    ) {
        self.record_frame();

        let hud_pos = Pos2::new(canvas_rect.min.x + 14.0, canvas_rect.min.y + 14.0);

        egui::Area::new(egui::Id::new("hud_overlay_area"))
            .fixed_pos(hud_pos)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(Color32::from_black_alpha(190))
                    .stroke(Stroke::new(1.0f32, Color32::from_white_alpha(40)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_max_width(300.0);

                        // FPS Counter & Cursor indicator
                        ui.horizontal(|ui| {
                            let fps_color = if self.smoothed_fps >= 28.0 {
                                Color32::from_rgb(80, 240, 120) // Green
                            } else if self.smoothed_fps >= 18.0 {
                                Color32::from_rgb(250, 200, 60) // Yellow
                            } else {
                                Color32::from_rgb(250, 70, 70) // Red
                            };

                            ui.label(
                                egui::RichText::new(format!("{:4.1} FPS", self.smoothed_fps))
                                    .color(fps_color)
                                    .strong()
                                    .monospace(),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if cursor_engaged {
                                    ui.label(
                                        egui::RichText::new("● カーソル有効")
                                            .color(Color32::from_rgb(80, 255, 120))
                                            .small()
                                            .strong(),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("◌ 待機中")
                                            .color(Color32::from_gray(140))
                                            .small(),
                                    );
                                }
                            });
                        });

                        ui.separator();

                        // Stage Latencies
                        ui.label(
                            egui::RichText::new("遅延の内訳:")
                                .color(Color32::from_gray(180))
                                .small(),
                        );
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "撮影: {:3.1}ms | 推論: {:3.1}ms | 描画: {:3.1}ms",
                                    timings.capture_latency_ms,
                                    timings.inference_latency_ms,
                                    timings.render_latency_ms
                                ))
                                .color(Color32::from_gray(210))
                                .small()
                                .monospace(),
                            );
                        });

                        let total_ms = timings.capture_latency_ms
                            + timings.inference_latency_ms
                            + timings.render_latency_ms;
                        ui.label(
                            egui::RichText::new(format!("合計: {:4.1}ms", total_ms))
                                .color(Color32::from_gray(160))
                                .small()
                                .monospace(),
                        );

                        ui.separator();

                        // Hand Tracking Status
                        let hand_count = hand_frame.hands.len();
                        ui.label(
                            egui::RichText::new(format!("検出中の手: {}", hand_count))
                                .color(Color32::WHITE)
                                .small(),
                        );

                        if hand_count == 0 {
                            ui.label(
                                egui::RichText::new("手を探しています…")
                                    .color(Color32::from_gray(150))
                                    .italics()
                                    .small(),
                            );
                        } else {
                            for (idx, hand) in hand_frame.hands.iter().enumerate() {
                                let hand_color = match hand.handedness {
                                    tracker::Handedness::Left => Color32::from_rgb(0, 220, 255),
                                    tracker::Handedness::Right => Color32::from_rgb(255, 120, 0),
                                };

                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "• {}手 (信頼度: {:.0}%)",
                                            hand.handedness.label(),
                                            hand.score * 100.0
                                        ))
                                        .color(hand_color)
                                        .small(),
                                    );
                                });

                                // Per-finger debug: curl ratio / reach ratio.
                                // Reach is what separates a knuckle-folded
                                // finger (Peace) from an open one (OpenPalm).
                                {
                                    let f = gestures::extract_hand_features(&hand.landmarks);
                                    let names = ["親", "人", "中", "薬", "小"];
                                    let line: Vec<String> = (0..5)
                                        .map(|i| {
                                            format!(
                                                "{}:{:.2}/{:.2}",
                                                names[i], f.curl_ratios[i], f.reach_ratios[i]
                                            )
                                        })
                                        .collect();
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "  指 曲がり/到達 {}",
                                            line.join(" ")
                                        ))
                                        .color(Color32::from_gray(170))
                                        .small()
                                        .monospace(),
                                    );

                                    // Scored classification diagnostics:
                                    // top candidate, runner-up, and the
                                    // margin between them. Small margin =
                                    // ambiguous frame, deliberately not
                                    // fired (shown as 不明).
                                    let scored =
                                        gestures::classify_scored(&f, &hand.landmarks);
                                    if let (Some((top_g, top_s)), Some((run_g, run_s))) =
                                        (scored.top(), scored.runner_up())
                                    {
                                        let accepted = scored.accepted.is_some();
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "  候補1 {} {:.2} / 候補2 {} {:.2}",
                                                top_g.display_name(),
                                                top_s,
                                                run_g.display_name(),
                                                run_s
                                            ))
                                            .color(Color32::from_gray(190))
                                            .small()
                                            .monospace(),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "  差 {:.2}（必要 {:.2}）→ {}",
                                                scored.margin(),
                                                gestures::MIN_ACCEPT_MARGIN,
                                                if accepted { "採用" } else { "不明（発火しない）" }
                                            ))
                                            .color(if accepted {
                                                Color32::from_rgb(120, 255, 160)
                                            } else {
                                                Color32::from_rgb(250, 200, 60)
                                            })
                                            .small()
                                            .monospace(),
                                        );
                                    }
                                }

                                if let Some(Some(g)) = detected_gestures.get(idx) {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "  └ ジェスチャー: {} ({:.0}%)",
                                            g.id.display_name(),
                                            g.confidence * 100.0
                                        ))
                                        .color(Color32::from_rgb(120, 255, 160))
                                        .strong()
                                        .small(),
                                    );
                                }
                            }
                        }
                    });
            });
    }
}

impl Default for HudOverlay {
    fn default() -> Self {
        Self::new()
    }
}
