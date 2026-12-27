//! Settings and Gesture Management side panel.

use actions::cursor::{ClutchMode, CursorAnchor, CursorTrackingHand, CursorTriggerHand};
use actions::dispatcher::{ActionType, GestureActionRule, HandFilter, PalmOrientation, TriggerMode};
use actions::registry::ActionCategory;
use camera::{CameraConfig, DeviceInfo};
use egui::{Color32, CornerRadius, DragValue, Frame, Margin, Slider, Stroke, Ui};
use gestures::{BuiltinGesture, CustomGestureTemplate, DetectedGesture};
use std::time::Instant;
use crate::config::{AppConfig, GestureProfile};
use crate::pipeline::{CameraControl, TrackerControl};
use crate::ui::{GestureStudioUi, WebsiteLibraryUi};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    GesturesAndFunctions,
    ActionBindings,
    MouseAndCursor,
    CameraAndDisplay,
    Instrument,
}

pub struct SettingsPanel {
    pub is_open: bool,
    pub active_tab: SettingsTab,
    pub record_name: String,
    pub mapping_search: String,
    pub mapping_filter_category: String,
    pub mapping_filter_hand: String,
    pub mapping_filter_profile: String,
    pub new_profile_name: String,
    pub show_profile_manager: bool,
    pub show_conflict_details: bool,
    pub action_test_msg: Option<(String, Instant)>,
}

impl SettingsPanel {
    pub fn new() -> Self {
        Self {
            is_open: true,
            active_tab: SettingsTab::GesturesAndFunctions,
            record_name: "MyGesture".into(),
            mapping_search: String::new(),
            mapping_filter_category: "All".into(),
            mapping_filter_hand: "All".into(),
            mapping_filter_profile: "Active".into(),
            new_profile_name: String::new(),
            show_profile_manager: false,
            show_conflict_details: false,
            action_test_msg: None,
        }
    }

    pub fn render(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        devices: &[DeviceInfo],
        custom_templates: &mut Vec<CustomGestureTemplate>,
        detected_gestures: &[Option<DetectedGesture>],
        hand_frame: &tracker::HandFrame,
        cursor_engaged: bool,
        is_recording: bool,
        recording_progress: Option<f32>,
        control_tx: &crossbeam_channel::Sender<CameraControl>,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
        studio: &mut GestureStudioUi,
        website_library: &mut WebsiteLibraryUi,
    ) -> bool {
        let mut config_changed = false;

        ui.heading("設定とコントロール");
        ui.add_space(4.0);

        // Tab Selector Bar
        ui.horizontal_wrapped(|ui| {
            let tab_btn = |ui: &mut Ui, label: &str, selected: bool| -> bool {
                let fill = if selected {
                    Color32::from_rgb(45, 55, 75)
                } else {
                    Color32::from_rgb(25, 28, 38)
                };
                let text_color = if selected {
                    Color32::WHITE
                } else {
                    Color32::from_gray(170)
                };
                ui.add(
                    egui::Button::new(egui::RichText::new(label).color(text_color).strong())
                        .fill(fill)
                        .corner_radius(CornerRadius::same(6)),
                )
                .clicked()
            };

            if tab_btn(ui, "🖐 ジェスチャー", self.active_tab == SettingsTab::GesturesAndFunctions) {
                self.active_tab = SettingsTab::GesturesAndFunctions;
            }
            if tab_btn(ui, "⚡ アクション", self.active_tab == SettingsTab::ActionBindings) {
                self.active_tab = SettingsTab::ActionBindings;
            }
            if tab_btn(ui, "🖱 カーソル", self.active_tab == SettingsTab::MouseAndCursor) {
                self.active_tab = SettingsTab::MouseAndCursor;
            }
            if tab_btn(ui, "⚙ カメラ", self.active_tab == SettingsTab::CameraAndDisplay) {
                self.active_tab = SettingsTab::CameraAndDisplay;
            }
            if tab_btn(ui, "🎵 楽器", self.active_tab == SettingsTab::Instrument) {
                self.active_tab = SettingsTab::Instrument;
            }
        });

        ui.add_space(6.0);
        ui.separator();

        match self.active_tab {
            SettingsTab::GesturesAndFunctions => {
                config_changed |= self.render_gestures_tab(
                    ui,
                    config,
                    custom_templates,
                    detected_gestures,
                    hand_frame,
                    is_recording,
                    recording_progress,
                    tracker_control_tx,
                    studio,
                );
            }
            SettingsTab::ActionBindings => {
                config_changed |= self.render_actions_tab(
                    ui,
                    config,
                    custom_templates,
                    detected_gestures,
                    hand_frame,
                    tracker_control_tx,
                    studio,
                    website_library,
                );
            }
            SettingsTab::MouseAndCursor => {
                config_changed |= self.render_mouse_tab(
                    ui,
                    config,
                    custom_templates.as_slice(),
                    cursor_engaged,
                    tracker_control_tx,
                );
            }
            SettingsTab::CameraAndDisplay => {
                config_changed |= self.render_camera_tab(
                    ui,
                    config,
                    devices,
                    control_tx,
                    tracker_control_tx,
                );
            }
            SettingsTab::Instrument => {
                config_changed |= self.render_instrument_tab(ui, config);
            }
        }

        config_changed
    }


    /// Instrument (theremin) settings. Mode switching itself lives in the
    /// header; these are the musical parameters, persisted in config.
    fn render_instrument_tab(&mut self, ui: &mut Ui, config: &mut AppConfig) -> bool {
        let mut changed = false;
        let inst = &mut config.instrument;

        ui.label(egui::RichText::new("楽器モード（テルミン型）").strong());
        ui.label(
            egui::RichText::new(
                "右手の高さで音程、左手の高さで音量、左手の開き具合で音色の明るさ。\
                 既定は右手が見えている間ずっと発音し、グーでミュート（ピンチ中はミュートしません）。\
                 鳴らない理由は楽器パネルに常時表示されます。楽器モード中はショートカットとカーソル操作は止まります。",
            )
            .small()
            .color(Color32::from_gray(160)),
        );
        ui.add_space(8.0);

        if ui
            .checkbox(&mut inst.snap_enabled, "スケールに吸着する（オフで連続音程）")
            .changed()
        {
            changed = true;
        }

        ui.horizontal(|ui| {
            ui.label("スケール:");
            egui::ComboBox::from_id_salt("instrument_scale")
                .selected_text(inst.scale.display_name())
                .show_ui(ui, |ui| {
                    for scale in gestures::ScaleKind::all() {
                        if ui
                            .selectable_label(inst.scale == *scale, scale.display_name())
                            .clicked()
                        {
                            inst.scale = *scale;
                            changed = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("キー:");
            egui::ComboBox::from_id_salt("instrument_key")
                .selected_text(gestures::key_name(inst.key_semitone))
                .show_ui(ui, |ui| {
                    for key in 0..12u8 {
                        if ui
                            .selectable_label(inst.key_semitone == key, gestures::key_name(key))
                            .clicked()
                        {
                            inst.key_semitone = key;
                            changed = true;
                        }
                    }
                });
        });

        ui.add_space(6.0);
        let mut low = i32::from(inst.low_midi);
        if ui
            .add(Slider::new(&mut low, 36..=72).text("最低音（MIDI）"))
            .changed()
        {
            inst.low_midi = low as u8;
            changed = true;
        }
        ui.label(
            egui::RichText::new(format!("最低音: {}", gestures::note_name(low as f32)))
                .small()
                .color(Color32::from_gray(160)),
        );
        let mut high = i32::from(inst.high_midi);
        if ui
            .add(Slider::new(&mut high, 60..=96).text("最高音（MIDI）"))
            .changed()
        {
            inst.high_midi = high as u8;
            changed = true;
        }
        ui.label(
            egui::RichText::new(format!("最高音: {}", gestures::note_name(high as f32)))
                .small()
                .color(Color32::from_gray(160)),
        );
        if inst.high_midi < inst.low_midi + 12 {
            *inst = inst.normalized();
            changed = true;
        }

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("発音ゲート:");
            egui::ComboBox::from_id_salt("instrument_gate")
                .selected_text(inst.gate_mode.display_name())
                .show_ui(ui, |ui| {
                    for mode in gestures::InstrumentGateMode::all() {
                        if ui
                            .selectable_label(inst.gate_mode == *mode, mode.display_name())
                            .clicked()
                        {
                            inst.gate_mode = *mode;
                            changed = true;
                        }
                    }
                });
        });

        if ui
            .add(Slider::new(&mut inst.master_volume, 0.0..=1.0).text("マスター音量"))
            .changed()
        {
            changed = true;
        }
        if ui
            .add(
                Slider::new(&mut inst.default_volume, 0.0..=1.0)
                    .text("左手が無いときの音量"),
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .add(
                Slider::new(&mut inst.vibrato_depth_cents, 0.0..=50.0)
                    .text("ビブラートの深さ（セント）"),
            )
            .changed()
        {
            changed = true;
        }
        if ui
            .add(
                Slider::new(&mut inst.portamento_ms, 0.0..=300.0)
                    .text("ポルタメント（音程の滑らかさ、ms）"),
            )
            .changed()
        {
            changed = true;
        }

        changed
    }

    /// Render Tab 1: Gestures, Function Assignment, and Recording Studio
    fn render_gestures_tab(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        custom_templates: &mut Vec<CustomGestureTemplate>,
        detected_gestures: &[Option<DetectedGesture>],
        hand_frame: &tracker::HandFrame,
        is_recording: bool,
        recording_progress: Option<f32>,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
        studio: &mut GestureStudioUi,
    ) -> bool {
        let mut changed = false;

        // Collect all available gesture names (Builtin + Custom + None)
        let mut all_gesture_names: Vec<String> = vec!["(None)".into()];
        all_gesture_names.extend(BuiltinGesture::all().iter().map(|b| format!("{:?}", b)));
        for tmpl in custom_templates.iter() {
            all_gesture_names.push(tmpl.name.clone());
        }

        // Active Gestures Status Box
        Frame::NONE
            .fill(Color32::from_rgb(18, 22, 30))
            .stroke(Stroke::new(1.0f32, Color32::from_rgb(40, 50, 70)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.label(egui::RichText::new("検出中のジェスチャー").strong().color(Color32::from_rgb(200, 220, 255)));
                let mut found_gesture = false;
                for (idx, g_opt) in detected_gestures.iter().enumerate() {
                    if let Some(g) = g_opt {
                        found_gesture = true;
                        let hand_label = if idx == 0 { "手1" } else { "手2" };
                        ui.label(
                            egui::RichText::new(format!(
                                "● {}: {}（一致率{:.0}%、{}フレーム保持）",
                                hand_label,
                                g.id.display_name(),
                                g.confidence * 100.0,
                                g.hold_frames
                            ))
                            .color(Color32::from_rgb(80, 240, 140))
                            .small()
                            .strong(),
                        );
                    }
                }
                if !found_gesture {
                    ui.label(
                        egui::RichText::new("カメラの前でジェスチャーをかざしてください…")
                            .color(Color32::from_gray(140))
                            .italics()
                            .small(),
                    );
                }
            });

        ui.add_space(8.0);

        // Section 1: Function Assignment
        ui.label(egui::RichText::new("ジェスチャー機能の割り当て").strong());
        ui.label(egui::RichText::new("各デスクトップアクションを起動するジェスチャーを選択:").small().color(Color32::from_gray(150)));
        ui.add_space(4.0);

        // Helper closure to render a gesture binding row
        let render_binding_row = |ui: &mut Ui, slot_name: &str, current_val: &mut String, all_opts: &[String], active_list: &[Option<DetectedGesture>]| -> bool {
            let mut row_changed = false;
            let is_none = current_val == "(None)" || current_val == "None" || current_val.is_empty();
            let is_currently_active = if is_none {
                false
            } else {
                active_list.iter().any(|g_opt| {
                    if let Some(g) = g_opt {
                        match &g.id {
                            gestures::GestureId::Builtin(b) => format!("{:?}", b) == *current_val,
                            gestures::GestureId::Custom(name) => name == current_val,
                        }
                    } else {
                        false
                    }
                })
            };

            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(slot_name).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if is_currently_active {
                        ui.label(
                            egui::RichText::new("● 動作中")
                                .color(Color32::from_rgb(80, 255, 120))
                                .small()
                                .strong(),
                        );
                    }

                    egui::ComboBox::from_id_salt(format!("combo_{}", slot_name))
                        .selected_text(gestures::gesture_id_display_name(current_val))
                        .show_ui(ui, |ui| {
                            for opt in all_opts {
                                if ui.selectable_label(*current_val == *opt, gestures::gesture_id_display_name(opt)).clicked() {
                                    *current_val = opt.clone();
                                    row_changed = true;
                                }
                            }
                        });
                });
            });
            ui.add_space(2.0);
            row_changed
        };

        changed |= render_binding_row(ui, "カーソルモード（クラッチ）:", &mut config.bindings.cursor_clutch, &all_gesture_names, detected_gestures);
        changed |= render_binding_row(ui, "主クリック / ドラッグ:", &mut config.bindings.primary_click, &all_gesture_names, detected_gestures);
        changed |= render_binding_row(ui, "副クリック（右クリック）:", &mut config.bindings.secondary_click, &all_gesture_names, detected_gestures);
        changed |= render_binding_row(ui, "中クリック:", &mut config.middle_click_gesture, &all_gesture_names, detected_gestures);
        changed |= render_binding_row(ui, "アクションスロット1（メディア）:", &mut config.bindings.action_slot_1, &all_gesture_names, detected_gestures);
        changed |= render_binding_row(ui, "アクションスロット2（音量）:", &mut config.bindings.action_slot_2, &all_gesture_names, detected_gestures);

        ui.add_space(10.0);
        ui.separator();

        // Section 2: Interactive Gesture Recording Studio
        ui.label(egui::RichText::new("ジェスチャー録画スタジオ").strong());
        ui.label(
            egui::RichText::new("独自の手のポーズを画面内に保持して録画:")
                .color(Color32::from_gray(150))
                .small(),
        );
        ui.add_space(4.0);

        if is_recording {
            let progress = recording_progress.unwrap_or(0.0);
            Frame::NONE
                .fill(Color32::from_rgb(36, 18, 18))
                .stroke(Stroke::new(1.0f32, Color32::from_rgb(200, 50, 50)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("● ジェスチャーを録画中…そのまま保持してください")
                            .color(Color32::from_rgb(255, 120, 120))
                            .strong(),
                    );
                    ui.add_space(4.0);
                    let bar_rect = ui.available_rect_before_wrap();
                    let progress_rect = egui::Rect::from_min_size(
                        bar_rect.min,
                        egui::vec2(ui.available_width() * progress, 8.0),
                    );
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(bar_rect.min, egui::vec2(ui.available_width(), 8.0)),
                        2.0,
                        Color32::from_gray(40),
                    );
                    ui.painter().rect_filled(progress_rect, 2.0, Color32::from_rgb(255, 80, 80));
                    ui.add_space(14.0);

                    if ui.button("✕ 録画をキャンセル").clicked() {
                        let _ = tracker_control_tx.send(TrackerControl::CancelRecording);
                    }
                });
        } else {
            ui.horizontal(|ui| {
                ui.label("名前:");
                ui.add(egui::TextEdit::singleline(&mut self.record_name).hint_text("例: RockOn、OK"));
            });

            ui.add_space(4.0);
            if ui
                .add(
                    egui::Button::new("🔴 手のポーズを録画（1.5秒）")
                        .fill(Color32::from_rgb(180, 40, 40))
                        .corner_radius(CornerRadius::same(6)),
                )
                .clicked()
            {
                let clean_name = self.record_name.trim();
                if !clean_name.is_empty() {
                    let _ = tracker_control_tx.send(TrackerControl::StartRecording {
                        name: clean_name.to_string(),
                        target_samples: 45, // ~1.5s at 30 fps
                    });
                }
            }
        }

        ui.add_space(8.0);
        ui.separator();

        // Gesture Recognition Sensitivity Slider
        ui.label(egui::RichText::new("ジェスチャー感度と調整").strong());
        ui.label(
            egui::RichText::new("カスタムジェスチャーの一致しきい値（低いほど発動しやすい）:")
                .color(Color32::from_gray(150))
                .small(),
        );
        if ui
            .add(
                Slider::new(&mut config.gesture_match_threshold, 0.60..=0.90)
                    .step_by(0.01)
                    .custom_formatter(|val, _| {
                        let pct = (val * 100.0).round() as i32;
                        if val < 0.70 {
                            format!("{pct}%（緩い）")
                        } else if val <= 0.80 {
                            format!("{pct}%（バランス）")
                        } else {
                            format!("{pct}%（厳しい）")
                        }
                    }),
            )
            .changed()
        {
            changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetMatchThreshold(config.gesture_match_threshold));
        }

        // Time-based debounce holds. Longer trigger hold = fewer
        // misfires during pose transitions, but slower response.
        ui.label(
            egui::RichText::new("発火までの保持時間（長いほど誤判定が減る／反応は遅くなる）:")
                .color(Color32::from_gray(150))
                .small(),
        );
        if ui
            .add(
                Slider::new(&mut config.gesture_trigger_hold_ms, 50.0..=400.0)
                    .step_by(10.0)
                    .custom_formatter(|val, _| format!("{val:.0}ms")),
            )
            .changed()
        {
            changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetDebounceTiming {
                trigger_hold_ms: config.gesture_trigger_hold_ms,
                release_hold_ms: config.gesture_release_hold_ms,
            });
        }
        ui.label(
            egui::RichText::new("解除までの猶予時間（判定が一瞬途切れても維持する）:")
                .color(Color32::from_gray(150))
                .small(),
        );
        if ui
            .add(
                Slider::new(&mut config.gesture_release_hold_ms, 0.0..=300.0)
                    .step_by(10.0)
                    .custom_formatter(|val, _| format!("{val:.0}ms")),
            )
            .changed()
        {
            changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetDebounceTiming {
                trigger_hold_ms: config.gesture_trigger_hold_ms,
                release_hold_ms: config.gesture_release_hold_ms,
            });
        }

        ui.add_space(8.0);
        ui.separator();

        // List of Custom Recorded Gestures
        ui.label(egui::RichText::new("録画済みカスタムジェスチャー").strong().small());
        if custom_templates.is_empty() {
            ui.label(egui::RichText::new("カスタムジェスチャーはまだ録画されていません。").italics().color(Color32::from_gray(140)).small());
        } else {
            let live_features = hand_frame.hands.first().map(|h| gestures::extract_hand_features(&h.landmarks));
            let mut to_delete: Option<String> = None;

            for tmpl in custom_templates.iter() {
                let live_similarity = live_features.as_ref().map(|f| {
                    gestures::compute_template_similarity(&f.vector, &tmpl.feature_vector)
                }).unwrap_or(0.0);

                let is_active = live_similarity >= config.gesture_match_threshold;

                Frame::NONE
                    .fill(if is_active {
                        Color32::from_rgb(18, 36, 24)
                    } else {
                        Color32::from_rgb(22, 26, 34)
                    })
                    .stroke(Stroke::new(
                        1.0f32,
                        if is_active {
                            Color32::from_rgb(60, 200, 100)
                        } else {
                            Color32::from_rgb(38, 44, 58)
                        },
                    ))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("• {}", tmpl.name)).strong().color(Color32::WHITE));
                            if is_active {
                                ui.label(
                                    egui::RichText::new("● 一致")
                                        .color(Color32::from_rgb(80, 255, 120))
                                        .small()
                                        .strong(),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("🗑 削除").clicked() {
                                    to_delete = Some(tmpl.name.clone());
                                }
                                ui.label(
                                    egui::RichText::new(format!("（{}サンプル）", tmpl.sample_count))
                                        .small()
                                        .color(Color32::from_gray(140)),
                                );
                            });
                        });

                        ui.add_space(4.0);
                        // Live similarity meter
                        ui.horizontal(|ui| {
                            let match_pct_text = format!("現在の一致率: {:.0}%", live_similarity * 100.0);
                            ui.label(
                                egui::RichText::new(match_pct_text)
                                    .small()
                                    .color(if is_active {
                                        Color32::from_rgb(120, 255, 160)
                                    } else {
                                        Color32::from_gray(160)
                                    }),
                            );
                            let bar_width = 110.0f32;
                            let bar_rect = ui.available_rect_before_wrap();
                            let bar_bg = egui::Rect::from_min_size(bar_rect.min, egui::vec2(bar_width, 6.0));
                            ui.painter().rect_filled(bar_bg, 3.0, Color32::from_gray(40));
                            let fill_w = bar_width * live_similarity.clamp(0.0, 1.0);
                            let bar_fill = egui::Rect::from_min_size(bar_bg.min, egui::vec2(fill_w, 6.0));
                            let fill_color = if is_active {
                                Color32::from_rgb(60, 220, 100)
                            } else {
                                Color32::from_rgb(80, 120, 200)
                            };
                            ui.painter().rect_filled(bar_fill, 3.0, fill_color);
                        });
                    });
                ui.add_space(4.0);
            }

            if let Some(del_name) = to_delete {
                // Delete in place so self.custom_templates is immediately updated in memory and UI
                custom_templates.retain(|t| t.name != del_name);
                crate::config::save_custom_templates(custom_templates);
                let _ = tracker_control_tx.send(TrackerControl::SetCustomTemplates(custom_templates.clone()));

                // Clean up any function bindings that were mapped to this deleted gesture
                if config.bindings.cursor_clutch == del_name {
                    config.bindings.cursor_clutch = "(None)".into();
                }
                if config.bindings.primary_click == del_name {
                    config.bindings.primary_click = "(None)".into();
                }
                if config.bindings.secondary_click == del_name {
                    config.bindings.secondary_click = "(None)".into();
                }
                if config.bindings.action_slot_1 == del_name {
                    config.bindings.action_slot_1 = "(None)".into();
                }
                if config.bindings.action_slot_2 == del_name {
                    config.bindings.action_slot_2 = "(None)".into();
                }
                if config.middle_click_gesture == del_name {
                    config.middle_click_gesture = "(None)".into();
                }

                // Clean up any action rules that used this deleted gesture
                for rule in &mut config.action_rules {
                    if rule.gesture_name == del_name {
                        rule.gesture_name = "(None)".into();
                        rule.enabled = false;
                    }
                }
                let _ = tracker_control_tx.send(TrackerControl::SetActionRules(config.action_rules.clone()));

                // If studio has this gesture selected, reset it
                if studio.selected_gesture_name == del_name {
                    studio.selected_gesture_name = "Point".into();
                    studio.is_dynamic_gesture = false;
                }

                changed = true;
            }
        }

        if changed {
            let _ = tracker_control_tx.send(TrackerControl::SetCursorConfig(config.to_cursor_pipeline_config()));
        }

        changed
    }

    /// Render Tab 2: Gesture-to-Action Rules Management & Studio Access
    fn render_actions_tab(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        custom_templates: &[CustomGestureTemplate],
        detected_gestures: &[Option<DetectedGesture>],
        hand_frame: &tracker::HandFrame,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
        studio: &mut GestureStudioUi,
        website_library: &mut WebsiteLibraryUi,
    ) -> bool {
        let mut changed = false;

        // Header & Quick Action Buttons
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("ジェスチャー→アクション スタジオ").heading());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("➕ ジェスチャーを追加 / スタジオ").strong().color(Color32::WHITE))
                            .fill(Color32::from_rgb(30, 110, 220))
                            .corner_radius(CornerRadius::same(6)),
                    )
                    .on_hover_text("6ステップのジェスチャーマッピング＆設定スタジオを開く")
                    .clicked()
                {
                    studio.open_create(&config.active_profile);
                }
            });
        });

        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new("🔗 保存済みWebサイトライブラリ")
                        .fill(Color32::from_rgb(45, 55, 75))
                        .corner_radius(CornerRadius::same(6)),
                )
                .on_hover_text("カスタムWebサイトのショートカットとURLを管理")
                .clicked()
            {
                website_library.is_open = true;
            }

            if ui
                .add(
                    egui::Button::new("⚡ クイックルール")
                        .fill(Color32::from_rgb(35, 45, 60))
                        .corner_radius(CornerRadius::same(6)),
                )
                .clicked()
            {
                let next_idx = config.action_rules.len() + 1;
                config.action_rules.push(GestureActionRule::new(
                    format!("カスタムルール {}", next_idx),
                    "ThumbsUp",
                    HandFilter::Any,
                    ActionType::MediaPlayPause,
                    TriggerMode::OnTrigger,
                ));
                changed = true;
            }
        });

        ui.add_space(4.0);
        ui.separator();

        // Profile Selector & Profile Manager
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("プロファイル:").strong());
            egui::ComboBox::from_id_salt("settings_active_profile_select")
                .selected_text(
                    config
                        .profiles
                        .iter()
                        .find(|p| p.id == config.active_profile)
                        .map(|p| format!("{} {}", p.icon, p.name))
                        .unwrap_or_else(|| config.active_profile.clone()),
                )
                .show_ui(ui, |ui| {
                    for prof in &config.profiles {
                        let text = format!("{} {}", prof.icon, prof.name);
                        if ui.selectable_label(config.active_profile == prof.id, text).clicked() {
                            config.active_profile = prof.id.clone();
                            changed = true;
                        }
                    }
                });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let prof_btn_text = if self.show_profile_manager { "プロファイルを隠す ▲" } else { "管理 📁" };
                if ui.button(prof_btn_text).clicked() {
                    self.show_profile_manager = !self.show_profile_manager;
                }
            });
        });

        if self.show_profile_manager {
            Frame::NONE
                .fill(Color32::from_rgb(22, 26, 36))
                .stroke(Stroke::new(1.0f32, Color32::from_rgb(45, 55, 75)))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("プロファイル管理").strong().small());
                    ui.add_space(4.0);

                    ui.checkbox(&mut config.auto_profile_switching, "アクティブなアプリに応じてプロファイルを自動切替");

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.new_profile_name).hint_text("新しいプロファイル名"));
                        if ui.button("➕ 追加").clicked() && !self.new_profile_name.trim().is_empty() {
                            let name = self.new_profile_name.trim().to_string();
                            let id = name.to_lowercase().replace(' ', "_");
                            if !config.profiles.iter().any(|p| p.id == id) {
                                config.profiles.push(GestureProfile {
                                    id: id.clone(),
                                    name: name.clone(),
                                    description: format!("カスタムプロファイル: {}", name),
                                    icon: "📁".into(),
                                    auto_app_triggers: Vec::new(),
                                });
                                config.active_profile = id;
                                self.new_profile_name.clear();
                                changed = true;
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if ui.button("📋 現在のものを複製").clicked() {
                            if let Some(curr) = config.profiles.iter().find(|p| p.id == config.active_profile).cloned() {
                                let new_id = format!("{}_copy", curr.id);
                                let new_name = format!("{}（コピー）", curr.name);
                                config.profiles.push(GestureProfile {
                                    id: new_id.clone(),
                                    name: new_name,
                                    description: curr.description,
                                    icon: curr.icon,
                                    auto_app_triggers: curr.auto_app_triggers,
                                });
                                config.active_profile = new_id;
                                changed = true;
                            }
                        }

                        if config.profiles.len() > 1 && config.active_profile != "general" {
                            if ui.button("🗑 現在のものを削除").clicked() {
                                let to_remove = config.active_profile.clone();
                                config.profiles.retain(|p| p.id != to_remove);
                                config.active_profile = "general".into();
                                changed = true;
                            }
                        }
                    });
                });
            ui.add_space(4.0);
        }

        // Conflict Detection Engine Alert Banner
        let conflicts = actions::conflict::detect_rule_conflicts(&config.action_rules, custom_templates, &config.active_profile);
        if !conflicts.is_empty() {
            let conflict_color = Color32::from_rgb(220, 140, 30);
            Frame::NONE
                .fill(Color32::from_rgb(36, 30, 20))
                .stroke(Stroke::new(1.0f32, conflict_color))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("⚠ ジェスチャーの競合候補 {}件", conflicts.len())).strong().color(conflict_color));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let text = if self.show_conflict_details { "詳細を隠す ▲" } else { "詳細を表示 ▼" };
                            if ui.button(text).clicked() {
                                self.show_conflict_details = !self.show_conflict_details;
                            }
                        });
                    });

                    if self.show_conflict_details {
                        ui.add_space(4.0);
                        for c in &conflicts {
                            let title = format!("• {} と {}（{}）", c.rule_a_name, c.rule_b_name, gestures::gesture_id_display_name(&c.gesture_name));
                            ui.label(egui::RichText::new(title).strong().color(Color32::WHITE).small());
                            ui.label(egui::RichText::new(&c.message).small().color(Color32::from_gray(180)));
                            ui.label(egui::RichText::new(format!("💡 ヒント: {}", c.resolution_hint)).small().color(Color32::from_rgb(140, 220, 255)));
                            ui.add_space(2.0);
                        }
                    }
                });
            ui.add_space(4.0);
        }

        // Action Test Notification Toast
        if let Some((msg, time)) = &self.action_test_msg {
            if time.elapsed().as_secs_f32() < 2.5 {
                Frame::NONE
                    .fill(Color32::from_rgb(20, 50, 30))
                    .stroke(Stroke::new(1.0f32, Color32::from_rgb(60, 200, 100)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(msg).color(Color32::from_rgb(100, 255, 150)).strong().small());
                    });
                ui.add_space(4.0);
            }
        }

        // Search & Filter Controls
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.mapping_search).hint_text("🔍 マッピングを検索…"));
            if !self.mapping_search.is_empty() && ui.button("✕").clicked() {
                self.mapping_search.clear();
            }
        });

        ui.horizontal(|ui| {
            ui.label("手:");
            egui::ComboBox::from_id_salt("filter_hand_select")
                .selected_text(&self.mapping_filter_hand)
                .show_ui(ui, |ui| {
                    for h in &["All", "Either", "Left", "Right", "Both"] {
                        if ui.selectable_label(self.mapping_filter_hand == *h, *h).clicked() {
                            self.mapping_filter_hand = h.to_string();
                        }
                    }
                });

            ui.label("プロファイル:");
            egui::ComboBox::from_id_salt("filter_profile_select")
                .selected_text(&self.mapping_filter_profile)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(self.mapping_filter_profile == "Active", "アクティブなプロファイル").clicked() {
                        self.mapping_filter_profile = "Active".into();
                    }
                    if ui.selectable_label(self.mapping_filter_profile == "All", "すべてのプロファイル").clicked() {
                        self.mapping_filter_profile = "All".into();
                    }
                });

            ui.label("カテゴリ:");
            egui::ComboBox::from_id_salt("filter_category_select")
                .selected_text(&self.mapping_filter_category)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(self.mapping_filter_category == "All", "すべてのカテゴリ").clicked() {
                        self.mapping_filter_category = "All".into();
                    }
                    for cat in ActionCategory::all() {
                        let text = format!("{} {}", cat.icon(), cat.display_name());
                        if ui.selectable_label(self.mapping_filter_category == cat.display_name(), text).clicked() {
                            self.mapping_filter_category = cat.display_name().to_string();
                        }
                    }
                });
        });

        ui.add_space(4.0);

        // Filter and list action rules
        let mut to_delete_id: Option<String> = None;
        let mut to_duplicate_id: Option<String> = None;
        let mut move_up_id: Option<String> = None;
        let mut move_down_id: Option<String> = None;

        let query = self.mapping_search.trim().to_lowercase();
        let mut displayed_count = 0;
        let total_rules = config.action_rules.len();

        for idx in 0..total_rules {
            let rule = &config.action_rules[idx];

            // 1. Profile filter
            if self.mapping_filter_profile == "Active" {
                if !rule.profile_id.is_empty() && rule.profile_id != config.active_profile {
                    continue;
                }
            }

            // 2. Hand filter
            if self.mapping_filter_hand != "All" {
                let hand_matches = match (self.mapping_filter_hand.as_str(), rule.hand) {
                    ("Either", HandFilter::Any) => true,
                    ("Left", HandFilter::Left) => true,
                    ("Right", HandFilter::Right) => true,
                    ("Both", HandFilter::Both) => true,
                    _ => false,
                };
                if !hand_matches {
                    continue;
                }
            }

            // 3. Category filter
            if self.mapping_filter_category != "All" {
                if let Some(entry) = actions::registry::all_action_entries().iter().find(|e| e.default_action == rule.action) {
                    if entry.category.display_name() != self.mapping_filter_category {
                        continue;
                    }
                }
            }

            // 3. Search query filter
            if !query.is_empty() {
                let name_match = rule.name.to_lowercase().contains(&query);
                let gesture_match = rule.gesture_name.to_lowercase().contains(&query);
                let action_match = rule.action.display_name().to_lowercase().contains(&query);
                if !name_match && !gesture_match && !action_match {
                    continue;
                }
            }

            displayed_count += 1;

            // Check if rule is currently active
            let is_none = rule.gesture_name == "(None)" || rule.gesture_name == "None" || rule.gesture_name.is_empty();
            let is_rule_active = if is_none {
                false
            } else if rule.hand == HandFilter::Both {
                hand_frame.hands.len() >= 2
                    && detected_gestures.iter().filter_map(|g| g.as_ref()).any(|g| {
                        let g_name = match &g.id {
                            gestures::GestureId::Builtin(b) => format!("{:?}", b),
                            gestures::GestureId::Custom(c) => c.clone(),
                        };
                        g_name == rule.gesture_name
                    })
            } else {
                hand_frame.hands.iter().enumerate().any(|(h_idx, hand)| {
                    let hand_matches = match rule.hand {
                        HandFilter::Any => true,
                        HandFilter::Left => hand.handedness == tracker::Handedness::Left,
                        HandFilter::Right => hand.handedness == tracker::Handedness::Right,
                        HandFilter::Both => true,
                    };
                    if !hand_matches {
                        return false;
                    }
                    if let Some(Some(g)) = detected_gestures.get(h_idx) {
                        let g_name = match &g.id {
                            gestures::GestureId::Builtin(b) => format!("{:?}", b),
                            gestures::GestureId::Custom(c) => c.clone(),
                        };
                        g_name == rule.gesture_name
                    } else {
                        false
                    }
                })
            };

            let card_bg = if is_rule_active && rule.enabled {
                Color32::from_rgb(22, 38, 30)
            } else if rule.enabled {
                Color32::from_rgb(20, 24, 32)
            } else {
                Color32::from_rgb(24, 24, 28)
            };

            let card_border = if is_rule_active && rule.enabled {
                Color32::from_rgb(60, 200, 100)
            } else {
                Color32::from_rgb(40, 48, 64)
            };

            let rule = &mut config.action_rules[idx];

            Frame::NONE
                .fill(card_bg)
                .stroke(Stroke::new(1.0f32, card_border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    // Header: Checkbox + Name + Status + Move buttons
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut rule.enabled, "").changed() {
                            changed = true;
                        }
                        ui.label(
                            egui::RichText::new(&rule.name)
                                .strong()
                                .color(if rule.enabled { Color32::WHITE } else { Color32::from_gray(130) }),
                        );

                        if is_rule_active && rule.enabled {
                            ui.label(
                                egui::RichText::new("● 動作中")
                                    .color(Color32::from_rgb(80, 255, 120))
                                    .small()
                                    .strong(),
                            );
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if idx > 0 && ui.small_button("▲").on_hover_text("優先順位を上げる").clicked() {
                                move_up_id = Some(rule.id.clone());
                            }
                            if idx + 1 < total_rules && ui.small_button("▼").on_hover_text("下へ移動").clicked() {
                                move_down_id = Some(rule.id.clone());
                            }
                        });
                    });

                    ui.add_space(3.0);

                    // Row 1: Action display
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("⚡ {}", rule.action.display_name())).color(Color32::from_rgb(240, 220, 120)).small());
                        if let ActionType::LaunchUrl { url, .. } = &rule.action {
                            ui.label(egui::RichText::new(format!("({})", url)).small().color(Color32::from_gray(150)));
                        } else if let ActionType::KeyCombo(keys) = &rule.action {
                            ui.label(egui::RichText::new(format!("({})", keys.join("+"))).small().color(Color32::from_gray(150)));
                        }
                    });

                    // Row 2: Gesture & Hand metadata
                    ui.horizontal(|ui| {
                        let gest_type = if rule.is_dynamic { "🌊 動的" } else { "✋ 静的" };
                        ui.label(
                            egui::RichText::new(format!("🖐 {} | {} ({})", rule.hand.display_name(), gestures::gesture_id_display_name(&rule.gesture_name), gest_type))
                                .small()
                                .color(Color32::from_gray(170)),
                        );

                        if rule.palm_orientation != PalmOrientation::Any {
                            ui.label(
                                egui::RichText::new(format!("[{}]", rule.palm_orientation.display_name()))
                                    .small()
                                    .color(Color32::from_rgb(130, 180, 240)),
                            );
                        }
                    });

                    // Row 3: Trigger mode and parameters
                    ui.horizontal(|ui| {
                        let trigger_txt = match &rule.trigger_mode {
                            TriggerMode::OnTrigger => "1回だけ発動".to_string(),
                            TriggerMode::RepeatWhileHeld { interval_ms } => format!("繰り返し（{}ms）", interval_ms),
                            TriggerMode::OnRelease => "離したとき".to_string(),
                            TriggerMode::DoubleActivation { window_ms } => format!("ダブルタップ（{}ms）", window_ms),
                            TriggerMode::ContinuousMotion { sensitivity } => format!("連続モーション（{:.1}倍）", sensitivity),
                        };
                        ui.label(egui::RichText::new(format!("トリガー: {}", trigger_txt)).small().color(Color32::from_gray(140)));
                        if rule.hold_duration_ms > 0 {
                            ui.label(egui::RichText::new(format!("長押し: {}ms", rule.hold_duration_ms)).small().color(Color32::from_rgb(220, 180, 100)));
                        }
                    });

                    ui.add_space(4.0);

                    // Row 4: Action Buttons (Test, Edit, Duplicate, Delete)
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new("⚡ テスト")
                                    .fill(Color32::from_rgb(50, 60, 80))
                                    .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("このアクションを今すぐ実行")
                            .clicked()
                        {
                            actions::dispatcher::execute_action(&rule.action);
                            self.action_test_msg = Some((
                                format!("実行しました: {}", rule.name),
                                Instant::now(),
                            ));
                        }

                        if ui
                            .add(
                                egui::Button::new("✏ 編集")
                                    .fill(Color32::from_rgb(40, 50, 70))
                                    .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("ジェスチャースタジオで編集")
                            .clicked()
                        {
                            studio.open_edit(rule);
                        }

                        if ui.button("📋 複製").clicked() {
                            to_duplicate_id = Some(rule.id.clone());
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("🗑 削除").clicked() {
                                to_delete_id = Some(rule.id.clone());
                            }
                        });
                    });
                });

            ui.add_space(4.0);
        }

        if displayed_count == 0 {
            Frame::NONE
                .fill(Color32::from_rgb(20, 22, 28))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("現在のフィルターに一致するジェスチャーマッピングがありません。")
                            .italics()
                            .color(Color32::from_gray(140)),
                    );
                    if ui.button("検索 / フィルターをリセット").clicked() {
                        self.mapping_search.clear();
                        self.mapping_filter_hand = "All".into();
                        self.mapping_filter_profile = "Active".into();
                        self.mapping_filter_category = "All".into();
                    }
                });
        }

        if let Some(del_id) = to_delete_id {
            config.action_rules.retain(|r| r.id != del_id);
            changed = true;
        }

        if let Some(dup_id) = to_duplicate_id {
            if let Some(pos) = config.action_rules.iter().position(|r| r.id == dup_id) {
                let mut cloned = config.action_rules[pos].clone();
                cloned.id = format!("{}_{}", cloned.id, Instant::now().elapsed().as_millis());
                cloned.name = format!("{}（コピー）", cloned.name);
                config.action_rules.insert(pos + 1, cloned);
                changed = true;
            }
        }

        if let Some(u_id) = move_up_id {
            if let Some(pos) = config.action_rules.iter().position(|r| r.id == u_id) {
                if pos > 0 {
                    config.action_rules.swap(pos, pos - 1);
                    changed = true;
                }
            }
        }

        if let Some(d_id) = move_down_id {
            if let Some(pos) = config.action_rules.iter().position(|r| r.id == d_id) {
                if pos + 1 < config.action_rules.len() {
                    config.action_rules.swap(pos, pos + 1);
                    changed = true;
                }
            }
        }

        if changed {
            let _ = tracker_control_tx.send(TrackerControl::SetActionRules(config.action_rules.clone()));
        }

        changed
    }

    /// Render Tab 3: Mouse Emulation, Cursor Navigation & Ergonomics
    fn render_mouse_tab(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        custom_templates: &[CustomGestureTemplate],
        cursor_engaged: bool,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
    ) -> bool {
        let mut changed = false;

        ui.label(egui::RichText::new("マウスエミュレーションとカーソル操作").strong());
        ui.label(
            egui::RichText::new("自然なハンドトラッキングでWindowsのマウスを直接操作します。")
                .small()
                .color(Color32::from_gray(150)),
        );
        ui.add_space(6.0);

        // Master toggle
        if ui.checkbox(&mut config.enable_cursor_control, "デスクトップカーソル操作を有効化").changed() {
            changed = true;
        }

        ui.add_space(6.0);

        // Status Card
        let (card_bg, card_border, status_text, status_color) = if !config.enable_cursor_control {
            (
                Color32::from_rgb(26, 26, 32),
                Color32::from_rgb(50, 50, 60),
                "無効（上のチェックボックスで有効化）",
                Color32::from_gray(140),
            )
        } else if cursor_engaged {
            (
                Color32::from_rgb(18, 38, 24),
                Color32::from_rgb(40, 160, 80),
                "● 接続中 — デスクトップカーソルを移動中",
                Color32::from_rgb(80, 255, 120),
            )
        } else {
            (
                Color32::from_rgb(20, 24, 34),
                Color32::from_rgb(45, 60, 90),
                "◌ 待機中 — クラッチポーズ待ち",
                Color32::from_rgb(180, 200, 240),
            )
        };

        Frame::NONE
            .fill(card_bg)
            .stroke(Stroke::new(1.0f32, card_border))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("カーソルの状態:").small().strong().color(Color32::WHITE));
                    ui.label(egui::RichText::new(status_text).small().strong().color(status_color));
                });
            });

        ui.add_space(8.0);
        ui.separator();

        // Section 1: Hand Allocation & Tracking Hand
        ui.label(egui::RichText::new("ハンドトラッキングの割り当て").strong());
        ui.label(
            egui::RichText::new("カーソルを動かす手とクリックする手を選択:")
                .small()
                .color(Color32::from_gray(150)),
        );
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.label("カーソル追跡する手:");
            egui::ComboBox::from_id_salt("tracking_hand_combo")
                .selected_text(config.cursor_tracking_hand.display_name())
                .show_ui(ui, |ui| {
                    if ui.selectable_label(config.cursor_tracking_hand == CursorTrackingHand::Auto, "自動（最初に検出した手）").clicked() {
                        config.cursor_tracking_hand = CursorTrackingHand::Auto;
                        changed = true;
                    }
                    if ui.selectable_label(config.cursor_tracking_hand == CursorTrackingHand::Right, "右手のみ").clicked() {
                        config.cursor_tracking_hand = CursorTrackingHand::Right;
                        changed = true;
                    }
                    if ui.selectable_label(config.cursor_tracking_hand == CursorTrackingHand::Left, "左手のみ").clicked() {
                        config.cursor_tracking_hand = CursorTrackingHand::Left;
                        changed = true;
                    }
                });
        });

        ui.add_space(8.0);
        ui.separator();

        // Section 2: Clutch & Click Triggers
        ui.label(egui::RichText::new("マウストリガーと組み合わせ").strong());
        ui.label(
            egui::RichText::new("カーソル接続とクリックに使うジェスチャーと手を割り当て:")
                .small()
                .color(Color32::from_gray(150)),
        );
        ui.add_space(4.0);

        // Collect all gestures for combo boxes (Builtin + Custom + None)
        let mut all_gesture_names: Vec<String> = vec!["(None)".into()];
        all_gesture_names.extend(BuiltinGesture::all().iter().map(|b| format!("{:?}", b)));
        for tmpl in custom_templates {
            all_gesture_names.push(tmpl.name.clone());
        }

        let hand_opts = [
            CursorTriggerHand::Any,
            CursorTriggerHand::TrackingHand,
            CursorTriggerHand::OffHand,
            CursorTriggerHand::Left,
            CursorTriggerHand::Right,
        ];

        ui.horizontal(|ui| {
            ui.label("クラッチモード:");
            let mode_text = match config.clutch_mode {
                ClutchMode::Hold => "ジェスチャーを長押し",
                ClutchMode::Toggle => "オン / オフ切替",
            };
            egui::ComboBox::from_id_salt("clutch_mode_combo")
                .selected_text(mode_text)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(config.clutch_mode == ClutchMode::Hold, "長押し（保持中だけ有効）").clicked() {
                        config.clutch_mode = ClutchMode::Hold;
                        changed = true;
                    }
                    if ui.selectable_label(config.clutch_mode == ClutchMode::Toggle, "オン / オフ切替（検出で固定）").clicked() {
                        config.clutch_mode = ClutchMode::Toggle;
                        changed = true;
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("クラッチジェスチャー:");
            egui::ComboBox::from_id_salt("combo_clutch_gesture")
                .selected_text(&config.bindings.cursor_clutch)
                .show_ui(ui, |ui| {
                    for opt in &all_gesture_names {
                        if ui.selectable_label(config.bindings.cursor_clutch == *opt, opt).clicked() {
                            config.bindings.cursor_clutch = opt.clone();
                            changed = true;
                        }
                    }
                });
            ui.label("手:");
            egui::ComboBox::from_id_salt("combo_clutch_hand")
                .selected_text(config.clutch_hand.display_name())
                .show_ui(ui, |ui| {
                    for opt in &hand_opts {
                        if ui.selectable_label(config.clutch_hand == *opt, opt.display_name()).clicked() {
                            config.clutch_hand = *opt;
                            changed = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("主クリック / ドラッグ:");
            egui::ComboBox::from_id_salt("combo_primary_click")
                .selected_text(&config.bindings.primary_click)
                .show_ui(ui, |ui| {
                    for opt in &all_gesture_names {
                        if ui.selectable_label(config.bindings.primary_click == *opt, opt).clicked() {
                            config.bindings.primary_click = opt.clone();
                            changed = true;
                        }
                    }
                });
            ui.label("手:");
            egui::ComboBox::from_id_salt("combo_primary_hand")
                .selected_text(config.primary_click_hand.display_name())
                .show_ui(ui, |ui| {
                    for opt in &hand_opts {
                        if ui.selectable_label(config.primary_click_hand == *opt, opt.display_name()).clicked() {
                            config.primary_click_hand = *opt;
                            changed = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("副クリック（右クリック）:");
            egui::ComboBox::from_id_salt("combo_secondary_click")
                .selected_text(&config.bindings.secondary_click)
                .show_ui(ui, |ui| {
                    for opt in &all_gesture_names {
                        if ui.selectable_label(config.bindings.secondary_click == *opt, opt).clicked() {
                            config.bindings.secondary_click = opt.clone();
                            changed = true;
                        }
                    }
                });
            ui.label("手:");
            egui::ComboBox::from_id_salt("combo_secondary_hand")
                .selected_text(config.secondary_click_hand.display_name())
                .show_ui(ui, |ui| {
                    for opt in &hand_opts {
                        if ui.selectable_label(config.secondary_click_hand == *opt, opt.display_name()).clicked() {
                            config.secondary_click_hand = *opt;
                            changed = true;
                        }
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("中クリック:");
            egui::ComboBox::from_id_salt("combo_middle_click")
                .selected_text(&config.middle_click_gesture)
                .show_ui(ui, |ui| {
                    for opt in &all_gesture_names {
                        if ui.selectable_label(config.middle_click_gesture == *opt, opt).clicked() {
                            config.middle_click_gesture = opt.clone();
                            changed = true;
                        }
                    }
                });
            ui.label("手:");
            egui::ComboBox::from_id_salt("combo_middle_hand")
                .selected_text(config.middle_click_hand.display_name())
                .show_ui(ui, |ui| {
                    for opt in &hand_opts {
                        if ui.selectable_label(config.middle_click_hand == *opt, opt.display_name()).clicked() {
                            config.middle_click_hand = *opt;
                            changed = true;
                        }
                    }
                });
        });

        // Bimanual Tip Card
        ui.add_space(4.0);
        Frame::NONE
            .fill(Color32::from_rgb(18, 26, 36))
            .stroke(Stroke::new(1.0f32, Color32::from_rgb(35, 60, 95)))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("💡 両手操作のヒント:").small().strong().color(Color32::from_rgb(120, 200, 255)));
                    ui.label(
                        egui::RichText::new("クリックの手を「左手」や「反対の手」に設定すると、右手でマウスを動かしながら左手でクリックでき、カーソルがぶれません")
                            .small()
                            .color(Color32::from_gray(180)),
                    );
                });
            });

        ui.add_space(8.0);
        ui.separator();

        // Section 2: Ergonomics & Speed Tuning
        ui.label(egui::RichText::new("動きとエルゴノミクス").strong());

        ui.horizontal(|ui| {
            ui.label("追跡アンカー:");
            let anchor_text = match config.cursor_anchor {
                CursorAnchor::IndexTip => "人差し指の先",
                CursorAnchor::PalmCenter => "手のひらの中心",
            };
            egui::ComboBox::from_id_salt("cursor_anchor_combo")
                .selected_text(anchor_text)
                .show_ui(ui, |ui| {
                    if ui.selectable_label(config.cursor_anchor == CursorAnchor::IndexTip, "人差し指の先（精密）").clicked() {
                        config.cursor_anchor = CursorAnchor::IndexTip;
                        changed = true;
                    }
                    if ui.selectable_label(config.cursor_anchor == CursorAnchor::PalmCenter, "手のひらの中心（安定）").clicked() {
                        config.cursor_anchor = CursorAnchor::PalmCenter;
                        changed = true;
                    }
                });
        });

        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("カーソル速度: {:.2}倍", config.cursor_speed)).small());
        if ui.add(Slider::new(&mut config.cursor_speed, 0.5..=3.0).step_by(0.05)).changed() {
            changed = true;
        }

        ui.label(egui::RichText::new(format!("非線形加速: {:.2}倍", config.cursor_acceleration)).small());
        if ui.add(Slider::new(&mut config.cursor_acceleration, 1.0..=2.5).step_by(0.05)).changed() {
            changed = true;
        }

        ui.label(egui::RichText::new(format!("有効操作範囲: 視野の{:.0}%", config.interaction_box_scale * 100.0)).small());
        if ui.add(Slider::new(&mut config.interaction_box_scale, 0.40..=0.90).step_by(0.05)).changed() {
            changed = true;
        }

        if changed {
            let _ = tracker_control_tx.send(TrackerControl::SetCursorConfig(config.to_cursor_pipeline_config()));
        }

        changed
    }

    /// Render Tab 2: Camera Hardware, Format, Smoothing & Appearance
    fn render_camera_tab(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        devices: &[DeviceInfo],
        control_tx: &crossbeam_channel::Sender<CameraControl>,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
    ) -> bool {
        let mut config_changed = false;

        // 1. Camera Device Selection
        ui.label(egui::RichText::new("カメラデバイス").strong());
        if devices.is_empty() {
            ui.label(egui::RichText::new("デバイスが見つかりません").italics().color(Color32::from_gray(140)));
        } else {
            let current_name = devices
                .iter()
                .find(|d| d.index == config.camera_index)
                .map(|d| d.name.as_str())
                .unwrap_or("カメラを選択");

            egui::ComboBox::from_id_salt("camera_device_combo")
                .selected_text(current_name)
                .show_ui(ui, |ui| {
                    for dev in devices {
                        let is_selected = config.camera_index == dev.index;
                        if ui.selectable_label(is_selected, &dev.name).clicked() && !is_selected {
                            config.camera_index = dev.index;
                            config_changed = true;
                            let _ = control_tx.send(CameraControl::Reconfigure(CameraConfig {
                                device_index: config.camera_index,
                                width: config.width,
                                height: config.height,
                                fps: config.fps,
                            }));
                        }
                    }
                });
        }

        if ui.button("⟳ カメラを再検索").clicked() {
            let _ = control_tx.send(CameraControl::RefreshDevices);
        }

        ui.add_space(8.0);
        ui.separator();

        // 2. Resolution & Framerate
        ui.label(egui::RichText::new("キャプチャ形式").strong());
        let formats: &[(u32, u32, u32, &str)] = &[
            (640, 480, 30, "640x480 @ 30 FPS"),
            (1280, 720, 30, "1280x720 @ 30 FPS"),
            (1280, 720, 60, "1280x720 @ 60 FPS"),
            (1920, 1080, 30, "1920x1080 @ 30 FPS"),
        ];

        let current_format_label = formats
            .iter()
            .find(|(w, h, f, _)| *w == config.width && *h == config.height && *f == config.fps)
            .map(|(_, _, _, label)| *label)
            .unwrap_or("カスタム解像度");

        egui::ComboBox::from_id_salt("camera_format_combo")
            .selected_text(current_format_label)
            .show_ui(ui, |ui| {
                for &(w, h, f, label) in formats {
                    let is_selected = config.width == w && config.height == h && config.fps == f;
                    if ui.selectable_label(is_selected, label).clicked() && !is_selected {
                        config.width = w;
                        config.height = h;
                        config.fps = f;
                        config_changed = true;
                        let _ = control_tx.send(CameraControl::Reconfigure(CameraConfig {
                            device_index: config.camera_index,
                            width: config.width,
                            height: config.height,
                            fps: config.fps,
                        }));
                    }
                }
            });

        ui.add_space(8.0);
        ui.separator();

        // 3. Display & Tracking Options
        ui.label(egui::RichText::new("表示とトラッキング").strong());
        if ui.checkbox(&mut config.mirror, "映像を左右反転").changed() {
            config_changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetCursorConfig(config.to_cursor_pipeline_config()));
        }

        if ui.checkbox(&mut config.show_camera_feed, "カメラ映像を表示").changed() {
            config_changed = true;
        }

        ui.horizontal(|ui| {
            ui.label("最大の手の数:");
            if ui.radio_value(&mut config.max_hands, 1, "1").changed() {
                config_changed = true;
                let _ = tracker_control_tx.send(TrackerControl::SetMaxHands(config.max_hands));
            }
            if ui.radio_value(&mut config.max_hands, 2, "2").changed() {
                config_changed = true;
                let _ = tracker_control_tx.send(TrackerControl::SetMaxHands(config.max_hands));
            }
        });

        ui.add_space(8.0);
        ui.separator();

        // 4. One Euro Filter Smoothing Controls
        ui.label(egui::RichText::new("ランドマーク平滑化（One Euro）").strong());
        ui.label(egui::RichText::new("最小カットオフ（低いほど静止時のぶれが減る）:").small());
        if ui
            .add(Slider::new(&mut config.smoothing.min_cutoff, 0.1..=3.0).step_by(0.1))
            .changed()
        {
            config_changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetSmoothing(config.smoothing));
        }

        ui.label(egui::RichText::new("Beta（高いほど高速動作の遅れが減る）:").small());
        if ui
            .add(Slider::new(&mut config.smoothing.beta, 0.1..=10.0).step_by(0.1))
            .changed()
        {
            config_changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetSmoothing(config.smoothing));
        }

        ui.add_space(8.0);
        ui.separator();

        // 5. Visual Styling
        ui.label(egui::RichText::new("スケルトンの見た目").strong());
        ui.horizontal(|ui| {
            ui.label("関節の半径:");
            if ui.add(DragValue::new(&mut config.joint_radius).speed(0.2).range(1.0..=12.0)).changed() {
                config_changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("指先の半径:");
            if ui.add(DragValue::new(&mut config.fingertip_radius).speed(0.2).range(2.0..=16.0)).changed() {
                config_changed = true;
            }
        });

        ui.horizontal(|ui| {
            ui.label("骨の太さ:");
            if ui.add(DragValue::new(&mut config.bone_thickness).speed(0.2).range(1.0..=8.0)).changed() {
                config_changed = true;
            }
        });

        // 6. Astral Animation & Reels Effects
        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new("✨ アストラルアニメーション（Instagramリールモード）").strong().color(Color32::from_rgb(140, 230, 255)));
        ui.label(
            egui::RichText::new("指で鮮やかに光る粒子の軌跡や光のリボン、神聖な曼荼羅を描けます。")
                .small()
                .color(Color32::from_gray(160)),
        );
        ui.add_space(4.0);

        if ui.checkbox(&mut config.enable_astral_animation, "アストラル指アニメーションを有効化").changed() {
            config_changed = true;
        }

        if config.enable_astral_animation {
            ui.horizontal(|ui| {
                ui.label("テーマ:");
                egui::ComboBox::from_id_salt("astral_theme_picker")
                    .selected_text(config.astral_theme.display_name())
                    .show_ui(ui, |ui| {
                        let themes = [
                            crate::config::AstralTheme::CosmicNebula,
                            crate::config::AstralTheme::EldritchMagic,
                            crate::config::AstralTheme::CyberNeon,
                            crate::config::AstralTheme::CelestialAurora,
                        ];
                        for t in themes {
                            if ui.selectable_label(config.astral_theme == t, t.display_name()).clicked() {
                                config.astral_theme = t;
                                config_changed = true;
                            }
                        }
                    });
            });

            if ui.checkbox(&mut config.astral_mandalas, "回転する手のひらの曼荼羅 / グリフを表示").changed() {
                config_changed = true;
            }

            if ui.checkbox(&mut config.astral_constellations, "指先の星座状の網を表示").changed() {
                config_changed = true;
            }

            ui.horizontal(|ui| {
                ui.label("粒子の密度:");
                if ui.add(Slider::new(&mut config.astral_particle_density, 0.2..=2.5).step_by(0.1)).changed() {
                    config_changed = true;
                }
            });
        }

        // 7. System Tray & Power Switches
        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new("システムトレイと電源スイッチ").strong());
        if ui
            .checkbox(&mut config.close_to_tray, "閉じるときシステムトレイに最小化（✕）")
            .on_hover_text("有効にすると✕をクリックしたときにHandDeskがシステムトレイに最小化され、ジェスチャーはバックグラウンドで動き続けます。")
            .changed()
        {
            config_changed = true;
        }

        if ui
            .checkbox(&mut config.enable_double_clap_toggle, "ダブルクラップのクイック切替を有効化（小さなスイッチ）")
            .on_hover_text("カメラの前で2回手を叩くと、チャイムとともにジェスチャー操作をすぐに一時停止 / 再開します。")
            .changed()
        {
            config_changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetDoubleClapEnabled(config.enable_double_clap_toggle));
        }

        ui.add_space(12.0);
        if ui.button("既定の設定に戻す").clicked() {
            *config = AppConfig::default();
            config_changed = true;
            let _ = control_tx.send(CameraControl::Reconfigure(CameraConfig {
                device_index: config.camera_index,
                width: config.width,
                height: config.height,
                fps: config.fps,
            }));
            let _ = tracker_control_tx.send(TrackerControl::SetMaxHands(config.max_hands));
            let _ = tracker_control_tx.send(TrackerControl::SetSmoothing(config.smoothing));
        }

        config_changed
    }
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self::new()
    }
}
