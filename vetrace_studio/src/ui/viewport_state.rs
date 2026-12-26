use super::*;

impl StudioEguiTool {
    pub(super) fn publish_viewport_and_capture_state(
        &mut self,
        ctx: &egui::Context,
        frame: &EguiToolContext,
        top: egui::Rect,
        left: egui::Rect,
        right: egui::Rect,
        bottom: egui::Rect,
    ) {
        let points_width = frame.screen_size_points.x.max(1.0);
        let points_height = frame.screen_size_points.y.max(1.0);
        let pixels_per_point_x = frame.surface_size_pixels[0].max(1) as f32 / points_width;
        let pixels_per_point_y = frame.surface_size_pixels[1].max(1) as f32 / points_height;
        let viewport_min_x = left.max.x * pixels_per_point_x;
        let viewport_min_y = top.max.y * pixels_per_point_y;
        let viewport = StudioViewportRect {
            min_x: viewport_min_x,
            min_y: viewport_min_y,
            max_x: (right.min.x * pixels_per_point_x).max(viewport_min_x),
            max_y: (bottom.min.y * pixels_per_point_y).max(viewport_min_y),
        };
        if let Ok(mut shared_viewport) = self.bridge.viewport_rect.lock() {
            *shared_viewport = Some(viewport);
        }

        self.handle_asset_drop(
            ctx,
            egui::Rect::from_min_max(
                egui::pos2(left.max.x, top.max.y),
                egui::pos2(right.min.x, bottom.min.y),
            ),
            pixels_per_point_x,
            pixels_per_point_y,
        );

        if let Ok(mut captured) = self.bridge.pointer_captured.lock() {
            *captured = ctx.egui_wants_pointer_input();
        }
        if let Ok(mut captured) = self.bridge.keyboard_captured.lock() {
            *captured = ctx.egui_wants_keyboard_input();
        }
    }

    /// Places models that are dragged from Assets into the 3D view, and pictures into the
    /// 2D one.
    fn handle_asset_drop(
        &mut self,
        ctx: &egui::Context,
        viewport_points: egui::Rect,
        pixels_per_point_x: f32,
        pixels_per_point_y: f32,
    ) {
        let Some(asset) = self.script_assets.dragged_asset_mut() else { return; };
        #[cfg(feature = "render_2d")]
        let is_2d = self
            .bridge
            .snapshot
            .lock()
            .is_ok_and(|snapshot| snapshot.viewport_mode == vetrace_editor::EditorViewportMode::TwoD);
        #[cfg(not(feature = "render_2d"))]
        let is_2d = false;
        let wanted = if is_2d { vetrace_asset::AssetKind::Texture } else { vetrace_asset::AssetKind::Model };
        let pointer = ctx.input(|input| input.pointer.latest_pos()).filter(|pointer| viewport_points.contains(*pointer));
        let Some(pointer) = pointer.filter(|_| asset.kind == wanted) else { return; };

        if !ctx.input(|input| input.pointer.any_released()) {
            let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("vetrace_studio_dragged_asset"));
            let style = ctx.global_style();
            let painter = ctx.layer_painter(layer);
            let font = egui::TextStyle::Button.resolve(&style);
            let name = painter.layout_no_wrap(asset.file_name.clone(), font, style.visuals.strong_text_color());
            let corner = pointer + egui::vec2(16.0, 12.0);
            painter.rect_filled(name.rect.translate(corner.to_vec2()).expand(5.0), 4.0, style.visuals.window_fill());
            painter.galley(corner, name, egui::Color32::WHITE);
            return;
        }
        let path = std::mem::take(&mut asset.path);
        let position = [pointer.x * pixels_per_point_x, pointer.y * pixels_per_point_y];
        *self.script_assets.dragged_asset_mut() = None;
        #[cfg(feature = "render_2d")]
        if is_2d {
            self.bridge.push(StudioCommand::SpawnSprite2DFromAsset { path, screen_position: position });
            return;
        }
        self.bridge.push(StudioCommand::SpawnModel { path, screen_position: Some(position) });
    }
}
