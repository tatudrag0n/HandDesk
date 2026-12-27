//! Main application state and eframe update loop.

use camera::{CameraConfig, DeviceInfo};
use egui::{Color32, CornerRadius, Frame, Margin, Stroke};
use gestures::{CustomGestureTemplate, DetectedGesture};
use std::time::Instant;
use tracker::HandFrame;
use tracing::info;

use crate::config::{
    load_config, load_custom_templates, save_config, save_custom_templates, AppConfig, AppMode,
};
use crate::pipeline::{CameraControl, CameraStatus, PipelineHandle, PipelineTimings, TrackerControl};
use crate::ui::{CanvasRenderer, GestureStudioUi, HudOverlay, SettingsPanel, WebsiteLibraryUi};

pub struct HandDeskApp {
    config: AppConfig,
    pipeline: PipelineHandle,
    canvas_renderer: CanvasRenderer,
    hud: HudOverlay,
    settings: SettingsPanel,
    studio: GestureStudioUi,
    website_library: WebsiteLibraryUi,
    tray: Option<crate::tray::TrayHandle>,
    is_paused: bool,
    is_deep_sleep: bool,
    last_auto_profile_check: Instant,

    available_devices: Vec<DeviceInfo>,
    camera_status: CameraStatus,
    current_hand_frame: HandFrame,
    custom_templates: Vec<CustomGestureTemplate>,
    detected_gestures: Vec<Option<DetectedGesture>>,
    bimanual_state: gestures::BimanualMotionState,
    cursor_engaged: bool,
    tracking_hand_idx: Option<usize>,
    interaction_box: [f32; 4],
    recent_action_toasts: Vec<(actions::DispatchedEvent, Instant)>,
    is_recording: bool,
    recording_progress: Option<f32>,
    timings: PipelineTimings,
    video_aspect: f32,
    instrument_engine: gestures::InstrumentEngine,
    instrument_state: gestures::InstrumentState,
    audio: Option<crate::audio::AudioEngine>,
    audio_error: Option<String>,
    last_audio_attempt: Option<Instant>,
}

impl HandDeskApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        info!("Initializing HandDesk Desktop Application");
        let config = load_config();
        let custom_templates = load_custom_templates();

        let initial_camera_config = CameraConfig {
            device_index: config.camera_index,
            width: config.width,
            height: config.height,
            fps: config.fps,
        };

        let cursor_cfg = config.to_cursor_pipeline_config();

        let pipeline = PipelineHandle::new(
            initial_camera_config,
            config.smoothing,
            config.max_hands,
            custom_templates.clone(),
            config.gesture_match_threshold,
            config.gesture_trigger_hold_ms,
            config.gesture_release_hold_ms,
            cursor_cfg,
            config.action_rules.clone(),
            config.mode == AppMode::Instrument,
        );

        let _ = pipeline
            .tracker_control_tx
            .send(TrackerControl::SetDoubleClapEnabled(config.enable_double_clap_toggle));

        let tray = Some(crate::tray::TrayHandle::new());

        let mut app = Self {
            config,
            pipeline,
            canvas_renderer: CanvasRenderer::new(),
            hud: HudOverlay::new(),
            settings: SettingsPanel::new(),
            studio: GestureStudioUi::new(),
            website_library: WebsiteLibraryUi::new(),
            tray,
            // Start paused: gestures do nothing until the user enables
            // them from the UI (or tray), so first launch cannot misfire.
            is_paused: true,
            is_deep_sleep: false,
            last_auto_profile_check: Instant::now(),
            available_devices: Vec::new(),
            camera_status: CameraStatus::Starting,
            current_hand_frame: HandFrame::default(),
            custom_templates,
            detected_gestures: Vec::new(),
            bimanual_state: gestures::BimanualMotionState::default(),
            cursor_engaged: false,
            tracking_hand_idx: None,
            interaction_box: [0.175, 0.175, 0.65, 0.65],
            recent_action_toasts: Vec::new(),
            is_recording: false,
            recording_progress: None,
            timings: PipelineTimings::default(),
            video_aspect: 4.0 / 3.0,
            instrument_engine: gestures::InstrumentEngine::new(),
            instrument_state: gestures::InstrumentState::default(),
            audio: None,
            audio_error: None,
            last_audio_attempt: None,
        };
        // A saved instrument mode should sound on launch, not sit
        // paused and silent. Shortcut mode still starts paused so
        // first launch cannot misfire.
        if app.config.mode == AppMode::Instrument {
            app.set_paused(false);
        }
        app
    }

    pub fn toggle_pause(&mut self) {
        self.set_paused(!self.is_paused);
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.is_paused = paused;
        let _ = self.pipeline.tracker_control_tx.send(TrackerControl::SetGesturesPaused(paused));
        if paused {
            self.silence_instrument();
        } else if self.config.mode == AppMode::Instrument {
            self.ensure_audio();
        }
        if let Some(tray) = &self.tray {
            tray.update_status(self.is_paused, self.is_deep_sleep);
        }
    }

    fn ensure_audio(&mut self) {
        self.ensure_audio_inner(false);
    }

    fn ensure_audio_inner(&mut self, force: bool) {
        if self.audio.is_none() {
            // Retry at most every 2 s: a missing device must not turn
            // into a start attempt on every frame.
            if !force {
                if let Some(last) = self.last_audio_attempt {
                    if last.elapsed().as_secs_f32() < 2.0 {
                        return;
                    }
                }
            }
            self.last_audio_attempt = Some(Instant::now());
            match crate::audio::AudioEngine::start() {
                Ok(engine) => {
                    info!(
                        "Instrument audio started: {} @ {} Hz, buffer {:?} frames",
                        engine.device_name, engine.sample_rate, engine.buffer_frames
                    );
                    self.audio = Some(engine);
                    self.audio_error = None;
                }
                Err(e) => {
                    self.audio_error = Some(e);
                }
            }
        }
    }

    fn silence_instrument(&mut self) {
        self.instrument_engine.silence();
        self.instrument_state = self.instrument_engine.state();
        if let Some(audio) = &self.audio {
            audio.silence();
        }
    }

    pub fn set_mode(&mut self, mode: AppMode) {
        if self.config.mode == mode {
            return;
        }
        self.config.mode = mode;
        save_config(&self.config);
        let _ = self
            .pipeline
            .tracker_control_tx
            .send(TrackerControl::SetInstrumentMode(mode == AppMode::Instrument));
        match mode {
            AppMode::Instrument => {
                // Switching to the instrument is an explicit "play"
                // action; leaving it paused made it silently do
                // nothing. Auto-enable (deep sleep still wins).
                if self.is_deep_sleep {
                    self.ensure_audio();
                } else {
                    self.set_paused(false);
                }
            }
            AppMode::Shortcut => {
                self.silence_instrument();
            }
        }
    }

    fn update_instrument(&mut self) {
        if self.config.mode != AppMode::Instrument {
            self.silence_instrument();
            return;
        }
        if self.is_paused || self.is_deep_sleep {
            // Keep tracking state fresh so the panel can explain the
            // silence (paused / no hand / gate), but keep audio off.
            self.instrument_state = self
                .instrument_engine
                .update(&self.current_hand_frame.hands, self.config.instrument);
            if let Some(audio) = &self.audio {
                audio.silence();
            }
            return;
        }
        self.ensure_audio();
        self.instrument_state = self
            .instrument_engine
            .update(&self.current_hand_frame.hands, self.config.instrument);
        if let Some(audio) = &self.audio {
            let gain = if self.instrument_state.gate_open {
                self.instrument_state.volume * self.config.instrument.master_volume
            } else {
                0.0
            };
            audio.set_params(
                self.instrument_state.frequency_hz,
                gain,
                self.instrument_state.brightness,
                self.config.instrument.vibrato_depth_cents,
                self.config.instrument.portamento_ms,
            );
        }
    }

    pub fn toggle_deep_sleep(&mut self) {
        self.set_deep_sleep(!self.is_deep_sleep);
    }

    pub fn set_deep_sleep(&mut self, sleep: bool) {
        self.is_deep_sleep = sleep;
        if sleep {
            self.silence_instrument();
            self.is_paused = true;
            // Stop camera hardware to free GPU/CPU completely
            let _ = self.pipeline.control_tx.send(CameraControl::Pause);
            let _ = self.pipeline.tracker_control_tx.send(TrackerControl::SetDeepSleep(true));
            if let Some(tray) = &self.tray {
                tray.update_status(true, true);
                tray.show_notification(
                    "HandDesk ディープスリープ（GPU 0%）",
                    "カメラの電源を切り、ニューラルモデルを停止しました。ゲーム用モードです。",
                );
            }
        } else {
            self.is_paused = false;
            // Re-open camera hardware
            let cam_cfg = CameraConfig {
                device_index: self.config.camera_index,
                width: self.config.width,
                height: self.config.height,
                fps: self.config.fps,
            };
            let _ = self.pipeline.control_tx.send(CameraControl::Resume(cam_cfg));
            let _ = self.pipeline.tracker_control_tx.send(TrackerControl::SetDeepSleep(false));
            if self.config.mode == AppMode::Instrument {
                self.ensure_audio();
            }
            if let Some(tray) = &self.tray {
                tray.update_status(false, false);
            }
        }
    }
}

impl eframe::App for HandDeskApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let render_start = Instant::now();

        // 0. Intercept close request for Close-to-Tray
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.config.close_to_tray {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                if let Some(tray) = &self.tray {
                    tray.show_notification(
                        "HandDeskをシステムトレイに最小化しました",
                        "ジェスチャーはバックグラウンドで動作し続けます。トレイアイコンを右クリックして管理・終了できます。",
                    );
                }
            }
        }

        // Drain any pending tray events
        let mut tray_events = Vec::new();
        if let Some(tray) = &self.tray {
            while let Ok(ev) = tray.event_rx.try_recv() {
                tray_events.push(ev);
            }
        }
        for ev in tray_events {
            match ev {
                crate::tray::TrayEvent::ShowWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                crate::tray::TrayEvent::TogglePause => {
                    self.toggle_pause();
                }
                crate::tray::TrayEvent::ToggleDeepSleep => {
                    self.toggle_deep_sleep();
                }
                crate::tray::TrayEvent::ExitApp => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        // 1. Drain any pending messages from background threads
        while let Ok(devices) = self.pipeline.devices_rx.try_recv() {
            self.available_devices = devices;
        }

        while let Ok(status) = self.pipeline.status_rx.try_recv() {
            self.camera_status = status;
        }

        while let Ok(templates) = self.pipeline.templates_rx.try_recv() {
            save_custom_templates(&templates);
            self.custom_templates = templates;
        }

        if let Ok(payload) = self.pipeline.payload_rx.try_recv() {
            let width = payload.frame.width;
            let height = payload.frame.height;
            if height > 0 {
                self.video_aspect = width as f32 / height as f32;
            }

            self.canvas_renderer.update_frame(
                ctx,
                &payload.frame.data,
                width,
                height,
                self.config.mirror,
            );

            self.current_hand_frame = payload.hand_frame;
            self.detected_gestures = payload.detected_gestures;
            self.bimanual_state = payload.bimanual_state;
            self.cursor_engaged = payload.cursor_engaged;
            self.tracking_hand_idx = payload.tracking_hand_idx;
            self.interaction_box = payload.interaction_box;
            let now = Instant::now();
            for act in payload.recent_actions {
                if act.action == actions::ActionType::DeepSleep {
                    if !self.is_deep_sleep {
                        self.set_deep_sleep(true);
                    }
                } else if act.action == actions::ActionType::ToggleGestureControl {
                    self.is_paused = !self.is_paused;
                    if let Some(tray) = &self.tray {
                        tray.update_status(self.is_paused, self.is_deep_sleep);
                    }
                }
                self.recent_action_toasts.push((act, now));
            }
            self.recent_action_toasts.retain(|(_, t)| now.duration_since(*t).as_secs_f32() < 2.5);
            self.is_recording = payload.is_recording;
            self.recording_progress = payload.recording_progress;
            self.timings = payload.timings;
            self.update_instrument();
        }
        // Camera error produces no payloads; make sure the synth
        // cannot drone on from the last hand position. Paused/deep
        // sleep only mute the audio: resetting the engine here would
        // erase the measurements the diagnostic panel displays.
        if self.config.mode == AppMode::Instrument
            && matches!(self.camera_status, CameraStatus::Error(_))
        {
            self.silence_instrument();
        } else if self.config.mode == AppMode::Instrument
            && (self.is_paused || self.is_deep_sleep)
        {
            if let Some(audio) = &self.audio {
                audio.silence();
            }
        }

        // 2. Top Header Bar
        egui::TopBottomPanel::top("top_panel")
            .frame(
                Frame::NONE
                    .fill(Color32::from_rgb(18, 20, 26))
                    .inner_margin(Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(
                        egui::RichText::new("🖐 HandDesk")
                            .color(Color32::from_rgb(240, 240, 255))
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new("v0.5.0（ジェスチャースタジオ＆コントロール）")
                            .color(Color32::from_gray(140))
                            .small(),
                    );

                    ui.add_space(8.0);

                    // Mode switch: shortcut control vs theremin instrument.
                    // Square corners and white/black contrast for the
                    // selected mode; colour stays functional.
                    for mode in [AppMode::Shortcut, AppMode::Instrument] {
                        let selected = self.config.mode == mode;
                        let label = match mode {
                            AppMode::Shortcut => mode.display_name().to_string(),
                            AppMode::Instrument => format!("🎵 {}", mode.display_name()),
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(&label)
                                        .color(if selected {
                                            Color32::from_rgb(18, 20, 24)
                                        } else {
                                            Color32::from_gray(200)
                                        })
                                        .strong(),
                                )
                                .fill(if selected {
                                    Color32::from_rgb(250, 250, 248)
                                } else {
                                    Color32::from_rgb(38, 42, 54)
                                })
                                .corner_radius(CornerRadius::ZERO),
                            )
                            .on_hover_text(match mode {
                                AppMode::Shortcut => "手の形でショートカットを実行",
                                AppMode::Instrument => {
                                    "右手の高さで音程、左手で音量。ショートカットは止まります"
                                }
                            })
                            .clicked()
                        {
                            self.set_mode(mode);
                            if mode == AppMode::Instrument {
                                self.settings.active_tab =
                                    crate::ui::settings::SettingsTab::Instrument;
                            }
                        }
                    }
                    ui.add_space(8.0);

                    if self.config.mode == AppMode::Shortcut {
                    // Prominent Studio Button in Header
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("➕ ジェスチャーを追加／スタジオ")
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(Color32::from_rgb(30, 110, 220))
                            .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("6ステップのジェスチャー割り当て・設定スタジオウィザードを開く")
                        .clicked()
                    {
                        self.studio.open_create(&self.config.active_profile);
                    }

                    // Website Shortcuts Quick Button
                    if ui
                        .add(
                            egui::Button::new("🔗 ウェブサイト")
                                .fill(Color32::from_rgb(45, 55, 75))
                                .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("カスタムウェブサイトのショートカットとURLを管理")
                        .clicked()
                    {
                        self.website_library.is_open = true;
                    }

                    // ✨ Astral Animation Checkbox (Instagram Reels effect)
                    ui.add_space(4.0);
                    let mut astral_active = self.config.enable_astral_animation;
                    let astral_text = egui::RichText::new("✨ アストラルFX")
                        .color(if astral_active { Color32::from_rgb(140, 240, 255) } else { Color32::from_gray(180) })
                        .strong();
                    if ui.checkbox(&mut astral_active, astral_text)
                        .on_hover_text("Instagramリール風アストラルアニメーションの切り替え：光る星屑のパーティクル軌跡、神聖な手のひらの曼荼羅、指先のエネルギー")
                        .changed()
                    {
                        self.config.enable_astral_animation = astral_active;
                        save_config(&self.config);
                    }
                    ui.add_space(4.0);
                    }

                    // Small Switch: Gestures Active / Paused
                    let pause_btn_text = if self.is_paused {
                        egui::RichText::new(match self.config.mode {
                            AppMode::Shortcut => "⏸ 一時停止中 — クリックでジェスチャーを有効化",
                            AppMode::Instrument => "⏸ 一時停止中 — クリックで楽器を有効化",
                        })
                        .color(Color32::from_rgb(255, 205, 80))
                        .strong()
                    } else {
                        egui::RichText::new(match self.config.mode {
                            AppMode::Shortcut => "▶ ジェスチャー動作中",
                            AppMode::Instrument => "▶ 楽器モード動作中",
                        })
                        .color(Color32::from_rgb(90, 240, 140))
                        .strong()
                    };
                    if ui
                        .add(
                            egui::Button::new(pause_btn_text)
                                .fill(if self.is_paused { Color32::from_rgb(60, 45, 20) } else { Color32::from_rgb(20, 50, 35) })
                                .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("ジェスチャー操作は一時停止状態で始まります。クリックで有効／無効を切り替えます。")
                        .clicked()
                    {
                        self.toggle_pause();
                    }

                    // Absolute Switch: Deep Sleep (0% GPU / Game Mode)
                    let sleep_btn_text = if self.is_deep_sleep {
                        egui::RichText::new("💤 ディープスリープ：オン（GPU 0%）")
                            .color(Color32::from_rgb(255, 110, 110))
                            .strong()
                    } else {
                        egui::RichText::new("💤 ディープスリープ")
                            .color(Color32::from_gray(190))
                    };
                    if ui
                        .add(
                            egui::Button::new(sleep_btn_text)
                                .fill(if self.is_deep_sleep { Color32::from_rgb(70, 20, 20) } else { Color32::from_rgb(38, 42, 54) })
                                .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("完全停止スイッチ：カメラハードウェアとニューラルネットワークを完全に停止（GPU 0%）してゲームに集中")
                        .clicked()
                    {
                        self.toggle_deep_sleep();
                    }

                    ui.add_space(4.0);

                    if self.config.mode == AppMode::Shortcut {
                    // Profile Selector Pill
                    ui.label(egui::RichText::new("プロファイル：").small().color(Color32::from_gray(160)));
                    let active_prof_text = self
                        .config
                        .profiles
                        .iter()
                        .find(|p| p.id == self.config.active_profile)
                        .map(|p| format!("{} {}", p.icon, p.name))
                        .unwrap_or_else(|| self.config.active_profile.clone());

                    egui::ComboBox::from_id_salt("header_profile_select")
                        .selected_text(active_prof_text)
                        .show_ui(ui, |ui| {
                            for prof in &self.config.profiles {
                                let text = format!("{} {}", prof.icon, prof.name);
                                if ui.selectable_label(self.config.active_profile == prof.id, text).clicked() {
                                    self.config.active_profile = prof.id.clone();
                                    save_config(&self.config);
                                    let _ = self.pipeline.tracker_control_tx.send(
                                        TrackerControl::SetActionRules(self.config.action_rules.clone()),
                                    );
                                }
                            }
                        });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let toggle_text = if self.settings.is_open {
                            "コントロールを非表示 ✕"
                        } else {
                            "⚙ コントロール＆ジェスチャー"
                        };
                        if ui.button(toggle_text).clicked() {
                            self.settings.is_open = !self.settings.is_open;
                        }

                        // Status pill
                        match &self.camera_status {
                            CameraStatus::Streaming { width, height, fps } => {
                                ui.label(
                                    egui::RichText::new(format!("● ライブ {}x{} @ {}fps", width, height, fps))
                                        .color(Color32::from_rgb(80, 240, 120))
                                        .small(),
                                );
                            }
                            CameraStatus::Starting => {
                                ui.label(
                                    egui::RichText::new("◌ 接続中...")
                                        .color(Color32::from_rgb(250, 200, 60))
                                        .small(),
                                );
                            }
                            CameraStatus::Error(err) => {
                                ui.label(
                                    egui::RichText::new(format!("⚠ カメラ：{}", err))
                                        .color(Color32::from_rgb(250, 80, 80))
                                        .small(),
                                );
                            }
                        }
                    });
                });
            });

        // 3. Settings Side Panel (Collapsible)
        if self.settings.is_open {
            egui::SidePanel::right("settings_panel")
                .frame(
                    Frame::NONE
                        .fill(Color32::from_rgb(24, 26, 34))
                        .stroke(Stroke::new(1.0f32, Color32::from_rgb(38, 42, 54)))
                        .inner_margin(Margin::same(14)),
                )
                .min_width(280.0)
                .default_width(320.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let changed = self.settings.render(
                            ui,
                            &mut self.config,
                            &self.available_devices,
                            &mut self.custom_templates,
                            &self.detected_gestures,
                            &self.current_hand_frame,
                            self.cursor_engaged,
                            self.is_recording,
                            self.recording_progress,
                            &self.pipeline.control_tx,
                            &self.pipeline.tracker_control_tx,
                            &mut self.studio,
                            &mut self.website_library,
                        );
                        if changed {
                            save_config(&self.config);
                        }
                    });
                });
        }

        // 4. Central Canvas Area
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(Color32::from_rgb(12, 14, 18))
                    .inner_margin(Margin::same(8)),
            )
            .show(ctx, |ui| {
                if self.is_deep_sleep {
                    ui.centered_and_justified(|ui| {
                        Frame::NONE
                            .fill(Color32::from_rgb(18, 22, 32))
                            .stroke(Stroke::new(1.5f32, Color32::from_rgb(60, 130, 240)))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::same(32))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.heading(
                                        egui::RichText::new("💤 ディープスリープ／ゲームモード（GPU 0%）")
                                            .color(Color32::from_rgb(130, 190, 255))
                                            .size(24.0)
                                            .strong(),
                                    );
                                    ui.add_space(10.0);
                                    ui.label(
                                        egui::RichText::new("ウェブカメラは解放され、ONNX視覚推論は停止しています。")
                                            .color(Color32::from_gray(210)),
                                    );
                                    ui.label(
                                        egui::RichText::new("GPUとCPUの処理能力を100%ゲームや重い作業に使えます。")
                                            .color(Color32::from_rgb(100, 240, 160)),
                                    );
                                    ui.add_space(20.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("⚡ HandDeskを復帰")
                                                    .color(Color32::WHITE)
                                                    .size(16.0)
                                                    .strong(),
                                            )
                                            .fill(Color32::from_rgb(30, 120, 230))
                                            .corner_radius(CornerRadius::same(8))
                                            .min_size(egui::vec2(190.0, 44.0)),
                                        )
                                        .clicked()
                                    {
                                        self.set_deep_sleep(false);
                                    }
                                    ui.add_space(10.0);
                                    ui.label(
                                        egui::RichText::new("ヒント：システムトレイアイコンを右クリックしても復帰できます。")
                                            .color(Color32::from_gray(140))
                                            .small(),
                                    );
                                });
                            });
                    });
                } else if let CameraStatus::Error(msg) = &self.camera_status {
                    ui.centered_and_justified(|ui| {
                        Frame::NONE
                            .fill(Color32::from_rgb(36, 22, 22))
                            .stroke(Stroke::new(1.0f32, Color32::from_rgb(160, 40, 40)))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(24))
                            .show(ui, |ui| {
                                ui.vertical_centered(|ui| {
                                    ui.heading(
                                        egui::RichText::new("📷 カメラを利用できません")
                                            .color(Color32::from_rgb(255, 100, 100)),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        egui::RichText::new(msg)
                                            .color(Color32::from_gray(200)),
                                    );
                                    ui.add_space(14.0);
                                    ui.label("ウェブカメラが接続され、他のアプリで使用されていないか確認してください。");
                                    ui.add_space(8.0);
                                    if ui.button("⟳ カメラ接続を再試行").clicked() {
                                        let _ = self.pipeline.control_tx.send(CameraControl::Reconfigure(CameraConfig {
                                            device_index: self.config.camera_index,
                                            width: self.config.width,
                                            height: self.config.height,
                                            fps: self.config.fps,
                                        }));
                                    }
                                });
                            });
                    });
                } else {
                    let canvas_rect = self.canvas_renderer.render(
                        ui,
                        &self.current_hand_frame,
                        &self.detected_gestures,
                        &self.bimanual_state,
                        self.cursor_engaged,
                        self.tracking_hand_idx,
                        self.interaction_box,
                        &self.recent_action_toasts,
                        self.is_recording,
                        self.recording_progress,
                        &self.config,
                        self.video_aspect,
                    );

                    // Render HUD on top of canvas
                    self.hud.render(
                        ui,
                        canvas_rect,
                        &self.timings,
                        &self.current_hand_frame,
                        &self.detected_gestures,
                        self.cursor_engaged,
                    );

                    if self.config.mode == AppMode::Instrument {
                        let stream_error = self
                            .audio
                            .as_ref()
                            .filter(|audio| audio.stream_failed())
                            .map(|_| "出力ストリームが停止しました".to_string());
                        let audio_error = self.audio_error.clone().or(stream_error);
                        let audio_status = if let Some(err) = &audio_error {
                            Some(format!("オーディオエラー: {err}"))
                        } else if let Some(audio) = &self.audio {
                            Some(format!(
                                "出力: {} / {} Hz{}",
                                audio.device_name,
                                audio.sample_rate,
                                audio
                                    .buffer_frames
                                    .map(|frames| format!(" / バッファ {frames} フレーム"))
                                    .unwrap_or_default()
                            ))
                        } else {
                            Some("オーディオ未開始（テスト音で開始できます）".to_string())
                        };
                        let diagnosis = gestures::diagnose_instrument(
                            &self.instrument_state,
                            &self.config.instrument,
                            self.is_paused || self.is_deep_sleep,
                            audio_error.as_deref(),
                            self.audio.is_some(),
                        );
                        let test_clicked = crate::ui::instrument::render_instrument_panel(
                            ui,
                            canvas_rect,
                            &self.instrument_state,
                            &self.config.instrument,
                            audio_status.as_deref(),
                            &diagnosis,
                        );
                        if test_clicked {
                            self.ensure_audio_inner(true);
                            if let Some(audio) = &self.audio {
                                let gain = (self.config.instrument.master_volume * 0.6)
                                    .clamp(0.18, 0.5);
                                audio.play_test_tone(gain);
                            }
                        }
                    }

                    // If gestures are paused (Small Switch), render banner over canvas
                    if self.is_paused {
                        let banner_pos = egui::pos2(canvas_rect.center().x - 170.0, canvas_rect.min.y + 16.0);
                        egui::Area::new(egui::Id::new("paused_floating_banner"))
                            .fixed_pos(banner_pos)
                            .show(ctx, |ui| {
                                Frame::NONE
                                    .fill(Color32::from_rgba_premultiplied(28, 22, 10, 235))
                                    .stroke(Stroke::new(1.0f32, Color32::from_rgb(255, 190, 60)))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(14, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(match self.config.mode { AppMode::Shortcut => "⏸ ジェスチャー一時停止中", AppMode::Instrument => "⏸ 楽器モード一時停止中" })
                                                    .color(Color32::from_rgb(255, 210, 90))
                                                    .strong(),
                                            );
                                            ui.label(
                                                egui::RichText::new("• ダブルクラップ 👏 で再開")
                                                    .color(Color32::from_gray(210)),
                                            );
                                            if ui.small_button("▶ 再開").clicked() {
                                                self.set_paused(false);
                                            }
                                        });
                                    });
                            });
                    }
                }
            });

        // 5. Auto-profile switching check
        #[cfg(windows)]
        if self.config.mode == AppMode::Shortcut && self.config.auto_profile_switching && self.last_auto_profile_check.elapsed().as_millis() > 800 {
            self.last_auto_profile_check = Instant::now();
            if let Some(title) = actions::get_foreground_window_title() {
                let lower_title = title.to_lowercase();
                for prof in &self.config.profiles {
                    if prof.id != self.config.active_profile {
                        for trigger in &prof.auto_app_triggers {
                            if lower_title.contains(&trigger.to_lowercase()) {
                                self.config.active_profile = prof.id.clone();
                                save_config(&self.config);
                                let _ = self.pipeline.tracker_control_tx.send(
                                    TrackerControl::SetActionRules(self.config.action_rules.clone()),
                                );
                                break;
                            }
                        }
                    }
                }
            }
        }

        // 6. Render Gesture Studio & Website Library Modal Windows
        let studio_changed = self.studio.render(
            ctx,
            &mut self.config,
            &mut self.custom_templates,
            &self.detected_gestures,
            &self.pipeline.tracker_control_tx,
            self.is_recording,
            self.recording_progress,
        );
        let web_changed = self.website_library.render_modal(ctx, &mut self.config);

        if studio_changed || web_changed {
            save_config(&self.config);
            if studio_changed {
                let _ = self.pipeline.tracker_control_tx.send(
                    TrackerControl::SetActionRules(self.config.action_rules.clone()),
                );
            }
        }

        // Calculate UI render latency
        self.timings.render_latency_ms = render_start.elapsed().as_secs_f32() * 1000.0;

        // Repaint continuously for high frame-rate video presentation
        ctx.request_repaint();
    }
}
