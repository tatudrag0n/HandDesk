//! Settings side panel for the hand theremin: instrument and camera only.
//!
//! The shortcut-era tabs (gesture rules, action catalog, profiles,
//! cursor) were removed when the app became instrument-only.

use camera::{CameraConfig, DeviceInfo};
use egui::{Color32, CornerRadius, DragValue, Slider, Ui};

use crate::config::AppConfig;
use crate::pipeline::{CameraControl, TrackerControl};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Instrument,
    CameraAndDisplay,
}

pub struct SettingsPanel {
    pub is_open: bool,
    pub active_tab: SettingsTab,
}

impl SettingsPanel {
    pub fn new() -> Self {
        Self {
            is_open: true,
            active_tab: SettingsTab::Instrument,
        }
    }

    pub fn render(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        devices: &[DeviceInfo],
        control_tx: &crossbeam_channel::Sender<CameraControl>,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
    ) -> bool {
        let mut config_changed = false;

        ui.heading("設定");
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            let tab_btn = |ui: &mut Ui, label: &str, selected: bool| -> bool {
                let fill = if selected {
                    Color32::from_rgb(250, 250, 248)
                } else {
                    Color32::from_rgb(38, 42, 54)
                };
                let text_color = if selected {
                    Color32::from_rgb(18, 20, 24)
                } else {
                    Color32::from_gray(200)
                };
                ui.add(
                    egui::Button::new(egui::RichText::new(label).color(text_color).strong())
                        .fill(fill)
                        .corner_radius(CornerRadius::ZERO),
                )
                .clicked()
            };

            if tab_btn(ui, "🎵 楽器", self.active_tab == SettingsTab::Instrument) {
                self.active_tab = SettingsTab::Instrument;
            }
            if tab_btn(
                ui,
                "⚙ カメラ",
                self.active_tab == SettingsTab::CameraAndDisplay,
            ) {
                self.active_tab = SettingsTab::CameraAndDisplay;
            }
        });

        ui.add_space(6.0);
        ui.separator();

        match self.active_tab {
            SettingsTab::Instrument => {
                config_changed |= self.render_instrument_tab(ui, config);
            }
            SettingsTab::CameraAndDisplay => {
                config_changed |=
                    self.render_camera_tab(ui, config, devices, control_tx, tracker_control_tx);
            }
        }

        config_changed
    }

    fn render_instrument_tab(&mut self, ui: &mut Ui, config: &mut AppConfig) -> bool {
        let mut changed = false;
        let inst = &mut config.instrument;

        ui.label(egui::RichText::new("手テルミン").strong());
        ui.label(
            egui::RichText::new(
                "右手の高さで音程、左手の高さで音量、左手の開き具合で音色の明るさ。\
                 既定は右手が見えている間ずっと発音し、グーでミュート（ピンチ中はミュートしません）。\
                 鳴らない理由は楽器パネルに常時表示されます。",
            )
            .small()
            .color(Color32::from_gray(160)),
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label("音色:");
            egui::ComboBox::from_id_salt("instrument_preset")
                .selected_text(inst.preset.display_name())
                .show_ui(ui, |ui| {
                    for preset in gestures::InstrumentPreset::all() {
                        if ui
                            .selectable_label(inst.preset == *preset, preset.display_name())
                            .clicked()
                        {
                            inst.preset = *preset;
                            changed = true;
                        }
                    }
                });
        });

        if ui
            .checkbox(&mut inst.delay_enabled, "ディレイ（0.28秒のフィードバック）")
            .changed()
        {
            changed = true;
        }
        if inst.delay_enabled
            && ui
                .add(Slider::new(&mut inst.delay_mix, 0.0..=0.8).text("ディレイの量"))
                .changed()
        {
            changed = true;
        }

        ui.add_space(6.0);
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

    fn render_camera_tab(
        &mut self,
        ui: &mut Ui,
        config: &mut AppConfig,
        devices: &[DeviceInfo],
        control_tx: &crossbeam_channel::Sender<CameraControl>,
        tracker_control_tx: &crossbeam_channel::Sender<TrackerControl>,
    ) -> bool {
        let mut config_changed = false;

        ui.label(egui::RichText::new("カメラデバイス").strong());
        if devices.is_empty() {
            ui.label(
                egui::RichText::new("デバイスが見つかりません")
                    .italics()
                    .color(Color32::from_gray(140)),
            );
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

        ui.label(egui::RichText::new("表示とトラッキング").strong());
        if ui.checkbox(&mut config.mirror, "映像を左右反転").changed() {
            config_changed = true;
            let _ = tracker_control_tx
                .send(TrackerControl::SetCursorConfig(config.to_cursor_pipeline_config()));
        }

        if ui
            .checkbox(&mut config.show_camera_feed, "カメラ映像を表示")
            .changed()
        {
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

        ui.label(egui::RichText::new("ランドマーク平滑化（One Euro）").strong());
        ui.label(
            egui::RichText::new("最小カットオフ（低いほど静止時のぶれが減る）:").small(),
        );
        if ui
            .add(Slider::new(&mut config.smoothing.min_cutoff, 0.1..=3.0).step_by(0.1))
            .changed()
        {
            config_changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetSmoothing(config.smoothing));
        }
        ui.label(
            egui::RichText::new("Beta（高いほど高速動作の遅れが減る）:").small(),
        );
        if ui
            .add(Slider::new(&mut config.smoothing.beta, 0.1..=10.0).step_by(0.1))
            .changed()
        {
            config_changed = true;
            let _ = tracker_control_tx.send(TrackerControl::SetSmoothing(config.smoothing));
        }

        ui.add_space(8.0);
        ui.separator();

        ui.label(egui::RichText::new("スケルトンの見た目").strong());
        ui.horizontal(|ui| {
            ui.label("関節の半径:");
            if ui
                .add(DragValue::new(&mut config.joint_radius).speed(0.2).range(1.0..=12.0))
                .changed()
            {
                config_changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("指先の半径:");
            if ui
                .add(
                    DragValue::new(&mut config.fingertip_radius)
                        .speed(0.2)
                        .range(2.0..=16.0),
                )
                .changed()
            {
                config_changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("骨の太さ:");
            if ui
                .add(DragValue::new(&mut config.bone_thickness).speed(0.2).range(1.0..=8.0))
                .changed()
            {
                config_changed = true;
            }
        });

        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new("ウィンドウ").strong());
        if ui
            .checkbox(&mut config.close_to_tray, "閉じるときシステムトレイに最小化（✕）")
            .on_hover_text("有効にすると✕をクリックしたときに手テルミンがシステムトレイに最小化されます。")
            .changed()
        {
            config_changed = true;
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
