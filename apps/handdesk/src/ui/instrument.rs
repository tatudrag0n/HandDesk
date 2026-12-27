//! Instrument-mode overlay: note readout, pitch guide, volume and gate.
//!
//! White panel, black text, square corners. Colour is functional only:
//! orange marks the pitch hand / current note (same orange as the right
//! hand skeleton), teal marks volume (same cyan family as the left hand).

use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Ui};
use gestures::{note_name, InstrumentSettings, InstrumentState};

const INK: Color32 = Color32::from_rgb(18, 20, 24);
const PAPER: Color32 = Color32::from_rgb(250, 250, 248);
const PITCH_COLOR: Color32 = Color32::from_rgb(230, 100, 0);
const VOLUME_COLOR: Color32 = Color32::from_rgb(0, 140, 160);
const MUTED: Color32 = Color32::from_gray(105);

pub fn render_instrument_panel(
    ui: &mut Ui,
    canvas_rect: Rect,
    state: &InstrumentState,
    settings: &InstrumentSettings,
    audio_status: Option<&str>,
    is_paused: bool,
) {
    let width = (canvas_rect.width() - 28.0).clamp(300.0, 620.0);
    let pos = Pos2::new(
        canvas_rect.min.x + 14.0,
        canvas_rect.max.y - 178.0,
    );

    egui::Area::new(egui::Id::new("instrument_panel"))
        .fixed_pos(pos)
        .interactable(false)
        .show(ui.ctx(), |ui| {
            Frame::NONE
                .fill(PAPER)
                .stroke(Stroke::new(1.5f32, INK))
                .corner_radius(CornerRadius::ZERO)
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(width - 24.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("楽器モード")
                                .color(INK)
                                .strong()
                                .size(15.0),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "{} / {}キー{}",
                                settings.scale.display_name(),
                                gestures::key_name(settings.key_semitone),
                                if settings.snap_enabled { "・吸着" } else { "・連続" }
                            ))
                            .color(MUTED)
                            .small(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (text, color) = if is_paused {
                                ("一時停止中", MUTED)
                            } else if !state.pitch_hand_present {
                                ("右手をかざしてください", MUTED)
                            } else if state.muted_by_fist {
                                ("グーでミュート中", Color32::from_rgb(190, 40, 40))
                            } else if state.gate_open {
                                ("● 発音中", Color32::from_rgb(20, 140, 60))
                            } else {
                                ("ピンチで発音", MUTED)
                            };
                            ui.label(egui::RichText::new(text).color(color).strong());
                        });
                    });

                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(note_name(state.output_midi))
                                .color(if state.gate_open { PITCH_COLOR } else { INK })
                                .strong()
                                .size(34.0),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(format!("{:.1} Hz", state.frequency_hz))
                                    .color(INK)
                                    .monospace(),
                            );
                            ui.label(
                                egui::RichText::new(if state.volume_hand_present {
                                    "左手：音量と音色"
                                } else {
                                    "左手なし：既定音量"
                                })
                                .color(MUTED)
                                .small(),
                            );
                        });
                    });

                    // Pitch guide: one tick per scale note across the
                    // configured range, marker at the output pitch and a
                    // faint marker at the raw continuous pitch so the
                    // player can see snap distance.
                    let guide_height = 34.0;
                    let (guide_rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), guide_height),
                        egui::Sense::hover(),
                    );
                    let painter = ui.painter_at(guide_rect);
                    let low = f32::from(settings.low_midi);
                    let high = f32::from(settings.high_midi);
                    let x_for = |midi: f32| {
                        guide_rect.min.x
                            + ((midi - low) / (high - low)).clamp(0.0, 1.0) * guide_rect.width()
                    };
                    let baseline = guide_rect.min.y + 20.0;
                    painter.line_segment(
                        [
                            Pos2::new(guide_rect.min.x, baseline),
                            Pos2::new(guide_rect.max.x, baseline),
                        ],
                        Stroke::new(1.5f32, INK),
                    );
                    for note in settings.scale_notes() {
                        let x = x_for(note as f32);
                        let is_key_note =
                            (note - i32::from(settings.key_semitone)).rem_euclid(12) == 0;
                        let tick_top = if is_key_note { baseline - 12.0 } else { baseline - 7.0 };
                        painter.line_segment(
                            [Pos2::new(x, tick_top), Pos2::new(x, baseline)],
                            Stroke::new(if is_key_note { 2.0f32 } else { 1.0f32 }, INK),
                        );
                        if is_key_note {
                            painter.text(
                                Pos2::new(x, baseline + 4.0),
                                egui::Align2::CENTER_TOP,
                                note_name(note as f32),
                                egui::FontId::proportional(10.0),
                                MUTED,
                            );
                        }
                    }
                    if settings.snap_enabled
                        && (state.continuous_midi - state.output_midi).abs() > 0.05
                    {
                        let x = x_for(state.continuous_midi);
                        painter.line_segment(
                            [
                                Pos2::new(x, guide_rect.min.y + 2.0),
                                Pos2::new(x, baseline),
                            ],
                            Stroke::new(1.0f32, Color32::from_gray(170)),
                        );
                    }
                    let marker_x = x_for(state.output_midi);
                    painter.rect_filled(
                        Rect::from_min_max(
                            Pos2::new(marker_x - 3.0, guide_rect.min.y),
                            Pos2::new(marker_x + 3.0, baseline),
                        ),
                        CornerRadius::ZERO,
                        if state.gate_open { PITCH_COLOR } else { MUTED },
                    );

                    // Volume bar.
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("音量").color(INK).small());
                        let (bar_rect, _) = ui.allocate_exact_size(
                            egui::vec2((ui.available_width() - 90.0).max(80.0), 12.0),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter_at(bar_rect);
                        painter.rect_stroke(
                            bar_rect,
                            CornerRadius::ZERO,
                            Stroke::new(1.0f32, INK),
                            egui::StrokeKind::Inside,
                        );
                        let filled = Rect::from_min_max(
                            bar_rect.min,
                            Pos2::new(
                                bar_rect.min.x + bar_rect.width() * state.volume.clamp(0.0, 1.0),
                                bar_rect.max.y,
                            ),
                        );
                        painter.rect_filled(filled, CornerRadius::ZERO, VOLUME_COLOR);
                        ui.label(
                            egui::RichText::new(format!(
                                "明るさ {:.0}%",
                                state.brightness * 100.0
                            ))
                            .color(MUTED)
                            .small(),
                        );
                    });

                    if let Some(status) = audio_status {
                        ui.label(egui::RichText::new(status).color(MUTED).small());
                    }
                });
        });
}
