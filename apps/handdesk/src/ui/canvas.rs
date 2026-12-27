//! Canvas rendering for camera video feed and skeleton overlay.

use egui::{Color32, ColorImage, Painter, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Ui};
use tracker::{HandFrame, FINGERTIP_INDICES, SKELETON_CONNECTIONS};
use crate::config::AppConfig;

/// In-place horizontal mirroring of a packed RGB24 image buffer.
pub fn mirror_rgb24_in_place(buf: &mut [u8], width: usize) {
    let row_stride = width * 3;
    for row in buf.chunks_exact_mut(row_stride) {
        for col in 0..(width / 2) {
            let left_idx = col * 3;
            let right_idx = (width - 1 - col) * 3;
            row.swap(left_idx, right_idx);
            row.swap(left_idx + 1, right_idx + 1);
            row.swap(left_idx + 2, right_idx + 2);
        }
    }
}

pub struct CanvasRenderer {
    texture: Option<TextureHandle>,
    mirrored_buffer: Vec<u8>,
}

impl CanvasRenderer {
    pub fn new() -> Self {
        Self {
            texture: None,
            mirrored_buffer: Vec::new(),
        }
    }

    /// Upload a new camera frame into the GPU texture, mirroring if enabled.
    pub fn update_frame(
        &mut self,
        ctx: &egui::Context,
        rgb_data: &[u8],
        width: u32,
        height: u32,
        mirror: bool,
    ) {
        let (w, h) = (width as usize, height as usize);
        let expected_len = w * h * 3;
        if rgb_data.len() < expected_len {
            return;
        }

        let slice_to_upload: &[u8] = if mirror {
            if self.mirrored_buffer.len() != expected_len {
                self.mirrored_buffer.resize(expected_len, 0);
            }
            self.mirrored_buffer.copy_from_slice(&rgb_data[..expected_len]);
            mirror_rgb24_in_place(&mut self.mirrored_buffer, w);
            &self.mirrored_buffer
        } else {
            &rgb_data[..expected_len]
        };

        let color_image = ColorImage::from_rgb([w, h], slice_to_upload);

        if let Some(tex) = &mut self.texture {
            tex.set(color_image, TextureOptions::LINEAR);
        } else {
            self.texture = Some(ctx.load_texture("camera_feed", color_image, TextureOptions::LINEAR));
        }
    }

    /// Draw the video feed and hand skeletons. Instrument-only: no
    /// gesture badges, cursor box, or action toasts.
    pub fn render(
        &mut self,
        ui: &mut Ui,
        hand_frame: &HandFrame,
        config: &AppConfig,
        video_aspect: f32,
    ) -> Rect {
        let available_size = ui.available_size();
        let target_size = if video_aspect > 0.0 {
            let mut size = available_size;
            if size.x / size.y > video_aspect {
                size.x = size.y * video_aspect;
            } else {
                size.y = size.x / video_aspect;
            }
            size
        } else {
            available_size
        };

        let (rect, _response) = ui.allocate_exact_size(target_size, egui::Sense::hover());
        let painter = ui.painter_at(rect);

        if config.show_camera_feed {
            if let Some(tex) = &self.texture {
                painter.image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                painter.rect_filled(rect, 0.0, Color32::from_rgb(20, 20, 25));
            }
        } else {
            painter.rect_filled(rect, 0.0, Color32::from_rgb(15, 18, 24));
        }

        for hand in hand_frame.hands.iter() {
            let hand_color = match hand.handedness {
                tracker::Handedness::Left => Color32::from_rgb(
                    config.left_hand_color[0],
                    config.left_hand_color[1],
                    config.left_hand_color[2],
                ),
                tracker::Handedness::Right => Color32::from_rgb(
                    config.right_hand_color[0],
                    config.right_hand_color[1],
                    config.right_hand_color[2],
                ),
            };
            self.draw_skeleton(&painter, rect, hand, hand_color, config);
        }

        rect
    }

    fn draw_skeleton(
        &self,
        painter: &Painter,
        canvas_rect: Rect,
        hand: &tracker::Hand,
        color: Color32,
        config: &AppConfig,
    ) {
        let to_screen = |pt: &tracker::Point3| -> Pos2 {
            let norm_x = if config.mirror { 1.0 - pt.x } else { pt.x };
            Pos2::new(
                canvas_rect.min.x + norm_x * canvas_rect.width(),
                canvas_rect.min.y + pt.y * canvas_rect.height(),
            )
        };
        let screen_pts: Vec<Pos2> = hand.landmarks.iter().map(to_screen).collect();
        let bone_stroke = Stroke::new(config.bone_thickness, color.linear_multiply(0.85));
        for &(a, b) in SKELETON_CONNECTIONS {
            if a < screen_pts.len() && b < screen_pts.len() {
                painter.line_segment([screen_pts[a], screen_pts[b]], bone_stroke);
            }
        }
        for (idx, &pos) in screen_pts.iter().enumerate() {
            let is_fingertip = FINGERTIP_INDICES.contains(&idx);
            let radius = if is_fingertip {
                config.fingertip_radius
            } else {
                config.joint_radius
            };
            let joint_color = if is_fingertip { Color32::WHITE } else { color };
            painter.circle_filled(pos, radius, joint_color);
            painter.circle_stroke(pos, radius, Stroke::new(1.0f32, Color32::BLACK));
        }
    }
}

impl Default for CanvasRenderer {
    fn default() -> Self {
        Self::new()
    }
}
