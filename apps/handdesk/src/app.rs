//! Main application state and eframe update loop.

use camera::{CameraConfig, DeviceInfo};
use egui::{Color32, CornerRadius, Frame, Margin, Stroke};
use gestures::DetectedGesture;
use std::time::Instant;
use tracker::HandFrame;
use tracing::info;

use crate::config::{load_config, save_config, AppConfig};
use crate::pipeline::{CameraControl, CameraStatus, PipelineHandle, PipelineTimings, TrackerControl};
use crate::ui::{CanvasRenderer, HudOverlay, SettingsPanel};

pub struct HandDeskApp {
    config: AppConfig,
    pipeline: PipelineHandle,
    canvas_renderer: CanvasRenderer,
    hud: HudOverlay,
    settings: SettingsPanel,
    tray: Option<crate::tray::TrayHandle>,
    is_paused: bool,
    is_deep_sleep: bool,

    available_devices: Vec<DeviceInfo>,
    camera_status: CameraStatus,
    current_hand_frame: HandFrame,
    detected_gestures: Vec<Option<DetectedGesture>>,
    bimanual_state: gestures::BimanualMotionState,
    cursor_engaged: bool,
    tracking_hand_idx: Option<usize>,
    interaction_box: [f32; 4],
    timings: PipelineTimings,
    video_aspect: f32,
    instrument_engine: gestures::InstrumentEngine,
    instrument_state: gestures::InstrumentState,
    audio: Option<crate::audio::AudioEngine>,
    audio_error: Option<String>,
    last_audio_attempt: Option<Instant>,
    record_started: Option<Instant>,
    recorded_frames: Vec<crate::audio::RecordedFrame>,
    last_saved_path: Option<String>,
    last_record_error: Option<String>,
}

impl HandDeskApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        info!("Initializing Hand Theremin (HandDesk fork, instrument-only)");
        let mut config = load_config();
        // Instrument-only build: whatever an old config says, shortcut
        // firing, cursor control, double-clap and astral FX stay off.
        config.mode = crate::config::AppMode::Instrument;
        config.enable_cursor_control = false;
        config.enable_double_clap_toggle = false;
        config.enable_astral_animation = false;

        let initial_camera_config = CameraConfig {
            device_index: config.camera_index,
            width: config.width,
            height: config.height,
            fps: config.fps,
        };

        let mut cursor_cfg = config.to_cursor_pipeline_config();
        cursor_cfg.enabled = false;

        // No custom templates, no action rules, instrument mode on:
        // the pipeline can only track hands, never fire shortcuts.
        let pipeline = PipelineHandle::new(
            initial_camera_config,
            config.smoothing,
            config.max_hands,
            Vec::new(),
            config.gesture_match_threshold,
            config.gesture_trigger_hold_ms,
            config.gesture_release_hold_ms,
            cursor_cfg,
            Vec::new(),
            true,
        );

        let tray = Some(crate::tray::TrayHandle::new());

        let mut app = Self {
            config,
            pipeline,
            canvas_renderer: CanvasRenderer::new(),
            hud: HudOverlay::new(),
            settings: SettingsPanel::new(),
            tray,
            // Instrument-only: sound is on from launch. The header
            // switch is just a sound on/off.
            is_paused: false,
            is_deep_sleep: false,
            available_devices: Vec::new(),
            camera_status: CameraStatus::Starting,
            current_hand_frame: HandFrame::default(),
            detected_gestures: Vec::new(),
            bimanual_state: gestures::BimanualMotionState::default(),
            cursor_engaged: false,
            tracking_hand_idx: None,
            interaction_box: [0.175, 0.175, 0.65, 0.65],
            timings: PipelineTimings::default(),
            video_aspect: 4.0 / 3.0,
            instrument_engine: gestures::InstrumentEngine::new(),
            instrument_state: gestures::InstrumentState::default(),
            audio: None,
            audio_error: None,
            last_audio_attempt: None,
            record_started: None,
            recorded_frames: Vec::new(),
            last_saved_path: None,
            last_record_error: None,
        };
        app.ensure_audio();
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
        } else {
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

    fn update_instrument(&mut self) {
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
                self.config.instrument.preset.index(),
                if self.config.instrument.delay_enabled {
                    self.config.instrument.delay_mix
                } else {
                    0.0
                },
            );
        }
        if let Some(started) = self.record_started {
            let gain = if self.instrument_state.gate_open {
                self.instrument_state.volume * self.config.instrument.master_volume
            } else {
                0.0
            };
            self.recorded_frames.push(crate::audio::RecordedFrame {
                at_secs: started.elapsed().as_secs_f64(),
                frequency_hz: self.instrument_state.frequency_hz,
                gain,
                brightness: self.instrument_state.brightness,
                vibrato_depth_cents: self.config.instrument.vibrato_depth_cents,
                portamento_ms: self.config.instrument.portamento_ms,
                preset: self.config.instrument.preset.index(),
                delay_mix: if self.config.instrument.delay_enabled {
                    self.config.instrument.delay_mix
                } else {
                    0.0
                },
            });
        }
    }

    fn toggle_recording(&mut self) {
        if self.record_started.is_some() {
            self.record_started = None;
            let frames = std::mem::take(&mut self.recorded_frames);
            if frames.is_empty() {
                self.last_record_error = Some("録音フレームがありません".into());
                return;
            }
            let sample_rate = self.audio.as_ref().map(|a| a.sample_rate).unwrap_or(48_000);
            let samples = crate::audio::render_recording(&frames, sample_rate);
            let dir = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|p| p.join("recordings")))
                .unwrap_or_else(|| std::path::PathBuf::from("recordings"));
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let path = dir.join(format!("hand-theremin-{stamp}.wav"));
            match crate::audio::write_wav(&path, &samples, sample_rate) {
                Ok(_) => {
                    self.last_saved_path = Some(path.display().to_string());
                    self.last_record_error = None;
                }
                Err(e) => {
                    self.last_record_error = Some(e);
                }
            }
        } else {
            self.recorded_frames.clear();
            self.last_saved_path = None;
            self.last_record_error = None;
            self.record_started = Some(Instant::now());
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
                    "手テルミン カメラ停止中（GPU 0%）",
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
            self.ensure_audio();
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
                        "手テルミンをシステムトレイに最小化しました",
                        "トレイアイコンを右クリックして管理・終了できます。",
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

        while self.pipeline.templates_rx.try_recv().is_ok() {}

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
            // payload.recent_actions is always empty: no rules are
            // ever dispatched in the instrument-only build.
            self.timings = payload.timings;
            self.update_instrument();
        }
        // Camera error produces no payloads; make sure the synth
        // cannot drone on from the last hand position. Paused/deep
        // sleep only mute the audio: resetting the engine here would
        // erase the measurements the diagnostic panel displays.
        if matches!(self.camera_status, CameraStatus::Error(_)) {
            self.silence_instrument();
        } else if self.is_paused || self.is_deep_sleep {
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
                        egui::RichText::new("🖐 手テルミン")
                            .color(Color32::from_rgb(240, 240, 255))
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new("Hand Theremin（HandDeskフォーク）")
                            .color(Color32::from_gray(140))
                            .small(),
                    );

                    ui.add_space(8.0);

                    // Sound on/off switch: Gestures Active / Paused
                    let pause_btn_text = if self.is_paused {
                        egui::RichText::new("⏸ 発音オフ — クリックで発音オン")
                        .color(Color32::from_rgb(255, 205, 80))
                        .strong()
                    } else {
                        egui::RichText::new("▶ 発音オン")
                        .color(Color32::from_rgb(90, 240, 140))
                        .strong()
                    };
                    if ui
                        .add(
                            egui::Button::new(pause_btn_text)
                                .fill(if self.is_paused { Color32::from_rgb(60, 45, 20) } else { Color32::from_rgb(20, 50, 35) })
                                .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("発音のオン／オフを切り替えます。")
                        .clicked()
                    {
                        self.toggle_pause();
                    }

                    // Absolute Switch: Deep Sleep (0% GPU / Game Mode)
                    let sleep_btn_text = if self.is_deep_sleep {
                        egui::RichText::new("💤 カメラ停止中（GPU 0%）")
                            .color(Color32::from_rgb(255, 110, 110))
                            .strong()
                    } else {
                        egui::RichText::new("💤 カメラを止める")
                            .color(Color32::from_gray(190))
                    };
                    if ui
                        .add(
                            egui::Button::new(sleep_btn_text)
                                .fill(if self.is_deep_sleep { Color32::from_rgb(70, 20, 20) } else { Color32::from_rgb(38, 42, 54) })
                                .corner_radius(CornerRadius::same(6)),
                        )
                        .on_hover_text("カメラと推論を完全に停止します（GPU 0%）")
                        .clicked()
                    {
                        self.toggle_deep_sleep();
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let toggle_text = if self.settings.is_open {
                            "設定を非表示 ✕"
                        } else {
                            "⚙ 設定"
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
                            &self.pipeline.control_tx,
                            &self.pipeline.tracker_control_tx,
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
                                        egui::RichText::new("💤 カメラ停止中（GPU 0%）")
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
                                        egui::RichText::new("音も止まっています。復帰すると演奏に戻れます。")
                                            .color(Color32::from_rgb(100, 240, 160)),
                                    );
                                    ui.add_space(20.0);
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("⚡ 手テルミンを復帰")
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
                    let canvas_rect = self.canvas_renderer.render(ui, &self.current_hand_frame, &self.config, self.video_aspect);

                    // Render HUD on top of canvas
                    self.hud.render(ui, canvas_rect, &self.timings, &self.current_hand_frame);

                    {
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
                        let recording_status = crate::ui::instrument::RecordingStatus {
                            is_recording: self.record_started.is_some(),
                            elapsed_secs: self
                                .record_started
                                .map(|t| t.elapsed().as_secs_f64())
                                .unwrap_or(0.0),
                            last_saved_path: self.last_saved_path.as_deref(),
                            last_error: self.last_record_error.as_deref(),
                        };
                        let panel_action = crate::ui::instrument::render_instrument_panel(
                            ui,
                            canvas_rect,
                            &self.instrument_state,
                            &self.config.instrument,
                            audio_status.as_deref(),
                            &diagnosis,
                            &recording_status,
                        );
                        if panel_action.record_clicked {
                            self.toggle_recording();
                        }
                        if panel_action.test_clicked {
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
                                                egui::RichText::new("⏸ 発音オフ中")
                                                    .color(Color32::from_rgb(255, 210, 90))
                                                    .strong(),
                                            );
                                            if ui.small_button("▶ 発音オン").clicked() {
                                                self.set_paused(false);
                                            }
                                        });
                                    });
                            });
                    }
                }
            });

        // Calculate UI render latency
        self.timings.render_latency_ms = render_start.elapsed().as_secs_f32() * 1000.0;

        // Repaint continuously for high frame-rate video presentation
        ctx.request_repaint();
    }
}
