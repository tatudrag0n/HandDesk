//! Instrument-mode overlay: note readout, pitch guide, volume and gate.
//!
//! White panel, black text, square corners. Colour is functional only:
//! orange marks the pitch hand / current note (same orange as the right
//! hand skeleton), teal marks volume (same cyan family as the left hand).

use egui::{Color32, CornerRadius, Frame, Margin, Pos2, Rect, Stroke, Ui};
use gestures::{
    note_name, InstrumentDiagnosis, InstrumentSettings, InstrumentSilenceReason, InstrumentState,
    FIST_OPENNESS_THRESHOLD, PINCH_ENGAGE_DISTANCE, PINCH_RELEASE_DISTANCE,
};

const INK: Color32 = Color32::from_rgb(18, 20, 24);
const PAPER: Color32 = Color32::from_rgb(250, 250, 248);
const PITCH_COLOR: Color32 = Color32::from_rgb(230, 100, 0);
const VOLUME_COLOR: Color32 = Color32::from_rgb(0, 140, 160);
const MUTED: Color32 = Color32::from_gray(105);

pub struct InstrumentPanelAction {
    pub test_clicked: bool,
    pub record_clicked: bool,
}

/// Recording status shown on the panel.
pub struct RecordingStatus<'a> {
    pub is_recording: bool,
    pub elapsed_secs: f64,
    pub last_saved_path: Option<&'a str>,
    pub last_error: Option<&'a str>,
}

pub fn render_instrument_panel(
    ui: &mut Ui,
    canvas_rect: Rect,
    state: &InstrumentState,
    settings: &InstrumentSettings,
    audio_status: Option<&str>,
    diagnosis: &InstrumentDiagnosis,
    recording: &RecordingStatus<'_>,
) -> InstrumentPanelAction {
    let mut action = InstrumentPanelAction {
        test_clicked: false,
        record_clicked: false,
    };
    let width = (canvas_rect.width() - 28.0).clamp(300.0, 620.0);
    let pos = Pos2::new(
        canvas_rect.min.x + 14.0,
        canvas_rect.max.y - 272.0,
    );

    egui::Area::new(egui::Id::new("instrument_panel"))
        .fixed_pos(pos)
        .interactable(true)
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
                            egui::RichText::new("手テルミン")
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
                            let (text, color) = match diagnosis.reason {
                                InstrumentSilenceReason::Sounding => {
                                    ("● 発音中", Color32::from_rgb(20, 140, 60))
                                }
                                InstrumentSilenceReason::Paused => ("一時停止中", MUTED),
                                InstrumentSilenceReason::AudioError => {
                                    ("オーディオエラー", Color32::from_rgb(190, 40, 40))
                                }
                                InstrumentSilenceReason::AudioNotStarted => {
                                    ("オーディオ未開始", MUTED)
                                }
                                InstrumentSilenceReason::NoPitchHand => {
                                    ("手が検出されていません", MUTED)
                                }
                                InstrumentSilenceReason::FistMuted => {
                                    ("グーミュート中", Color32::from_rgb(190, 40, 40))
                                }
                                InstrumentSilenceReason::GateClosed => {
                                    ("ゲートが閉じています", Color32::from_rgb(190, 120, 20))
                                }
                                InstrumentSilenceReason::VolumeZero => {
                                    ("音量ゼロ", Color32::from_rgb(190, 120, 20))
                                }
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

                    // Why it is (not) sounding, always visible.
                    let diag_color = match diagnosis.reason {
                        InstrumentSilenceReason::Sounding => Color32::from_rgb(20, 140, 60),
                        InstrumentSilenceReason::AudioError
                        | InstrumentSilenceReason::FistMuted => Color32::from_rgb(190, 40, 40),
                        _ => Color32::from_rgb(160, 100, 10),
                    };
                    ui.label(
                        egui::RichText::new(&diagnosis.message)
                            .color(diag_color)
                            .strong()
                            .small(),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "ピンチ距離 {}（発音 {:.2} 未満／解除 {:.2} 以上）　開き具合 {}（グー {:.2} 未満）　音量 {:.0}% × マスター {:.0}%　ゲート {}",
                            state
                                .pinch_distance
                                .map(|d| format!("{d:.2}"))
                                .unwrap_or_else(|| "―".into()),
                            PINCH_ENGAGE_DISTANCE,
                            PINCH_RELEASE_DISTANCE,
                            state
                                .openness
                                .map(|o| format!("{o:.2}"))
                                .unwrap_or_else(|| "―".into()),
                            FIST_OPENNESS_THRESHOLD,
                            state.hand_volume * 100.0,
                            settings.master_volume * 100.0,
                            if state.gate_open { "開" } else { "閉" },
                        ))
                        .color(MUTED)
                        .small()
                        .monospace(),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("🔊 テスト音を鳴らす（440Hz）")
                                        .color(INK)
                                        .strong(),
                                )
                                .fill(PAPER)
                                .stroke(Stroke::new(1.5f32, INK))
                                .corner_radius(CornerRadius::ZERO),
                            )
                            .on_hover_text(
                                "手の検出と無関係に音を鳴らします。鳴ればオーディオ経路は正常で、原因は手・ゲート側です",
                            )
                            .clicked()
                        {
                            action.test_clicked = true;
                        }
                        let record_label = if recording.is_recording {
                            format!("■ 録音停止（{:.1}秒）", recording.elapsed_secs)
                        } else {
                            "● 演奏を録音".to_string()
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(record_label)
                                        .color(if recording.is_recording {
                                            Color32::from_rgb(190, 40, 40)
                                        } else {
                                            INK
                                        })
                                        .strong(),
                                )
                                .fill(PAPER)
                                .stroke(Stroke::new(1.5f32, INK))
                                .corner_radius(CornerRadius::ZERO),
                            )
                            .on_hover_text(
                                "鳴らした音をWAVファイルに保存します。停止すると保存先パスが表示されます",
                            )
                            .clicked()
                        {
                            action.record_clicked = true;
                        }
                        if let Some(status) = audio_status {
                            ui.label(egui::RichText::new(status).color(MUTED).small());
                        }
                    });
                    if let Some(path) = recording.last_saved_path {
                        ui.label(
                            egui::RichText::new(format!("録音を保存しました: {path}"))
                                .color(Color32::from_rgb(20, 140, 60))
                                .small(),
                        );
                    }
                    if let Some(err) = recording.last_error {
                        ui.label(
                            egui::RichText::new(format!("録音エラー: {err}"))
                                .color(Color32::from_rgb(190, 40, 40))
                                .small(),
                        );
                    }
                });
        });
    action
}
