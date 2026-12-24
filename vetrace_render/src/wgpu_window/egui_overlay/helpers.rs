use super::*;

// Shared egui overlay helpers for `wgpu_window.rs`.

#[cfg(feature = "egui_render")]
impl WgpuRenderer {
    pub(super) fn egui_color(rgb: Vec3, alpha: f32) -> egui::Color32 {
        let rgba = (rgb.clamp(Vec3::ZERO, Vec3::ONE) * 255.0).round();
        egui::Color32::from_rgba_unmultiplied(
            rgba.x as u8,
            rgba.y as u8,
            rgba.z as u8,
            (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
        )
    }
}

/// Options shared by every egui renderer the engine creates.
#[cfg(feature = "egui_render")]
pub(super) fn egui_renderer_options() -> egui_wgpu::RendererOptions {
    egui_wgpu::RendererOptions { msaa_samples: 1, dithering: false, ..Default::default() }
}

/// egui context with the compact widget sizes Studio and the profiler are laid
/// out for. egui's own defaults grow between releases.
#[cfg(feature = "egui_render")]
pub(super) fn new_egui_context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 3.0);
        style.spacing.button_padding = egui::vec2(4.0, 1.0);
        style.spacing.interact_size.y = 18.0;
        for (text_style, size) in [
            (egui::TextStyle::Body, 12.5),
            (egui::TextStyle::Button, 12.5),
            (egui::TextStyle::Monospace, 12.0),
        ] {
            if let Some(font) = style.text_styles.get_mut(&text_style) { font.size = size; }
        }
        let widgets = &mut style.visuals.widgets;
        for widget in [
            &mut widgets.noninteractive,
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.corner_radius = egui::CornerRadius::same(2);
        }
    });
    ctx
}

/// Corner radius from a style value in points. egui stores whole points.
#[cfg(feature = "egui_render")]
pub(super) fn egui_corner_radius(radius: f32) -> egui::CornerRadius {
    egui::CornerRadius::same(radius.round().clamp(0.0, 255.0) as u8)
}

/// Fill and border drawn behind `add_contents`, without affecting layout.
///
/// `egui::Frame` counts its stroke as padding, which would shift widgets by
/// their border width. Runtime UI rects are authored in exact pixels, so the
/// border is painted centred on the edge instead.
#[cfg(feature = "egui_render")]
pub(super) fn egui_backdrop(
    ui: &mut egui::Ui,
    fill: egui::Color32,
    stroke: egui::Stroke,
    corner_radius: egui::CornerRadius,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let backdrop = ui.painter().add(egui::Shape::Noop);
    let rect = ui.scope(add_contents).response.rect;
    ui.painter().set(
        backdrop,
        egui::epaint::RectShape::new(rect, corner_radius, fill, stroke, egui::StrokeKind::Middle),
    );
}

pub(super) fn push_pointer_button_event(
    events: &mut Vec<egui::Event>,
    pos: egui::Pos2,
    button: egui::PointerButton,
    pressed: bool,
    released: bool,
    modifiers: egui::Modifiers,
) {
    if pressed {
        events.push(egui::Event::PointerButton { pos, button, pressed: true, modifiers });
    }
    if released {
        events.push(egui::Event::PointerButton { pos, button, pressed: false, modifiers });
    }
}

#[cfg(all(test, feature = "egui_render"))]
mod tests {
    #[test]
    fn bundled_fonts_cover_text_and_editor_symbols() {
        // egui only ships fonts when asked to. Without them every label turns
        // into empty boxes, which nothing else would catch.
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            // The proportional font never had the filled geometric shapes.
            let text = "Vetrace Studio 0123 ·×éƒ—•…ℹ■▶⚠⛔💡";
            for (font, text) in [
                (egui::FontId::proportional(14.0), text.to_string()),
                (egui::FontId::monospace(14.0), format!("{text}◆◇●")),
            ] {
                for symbol in text.chars() {
                    assert!(ui.fonts_mut(|fonts| fonts.has_glyph(&font, symbol)), "{font:?} cannot draw {symbol:?}");
                }
            }
        })
        .drop_without_applying_deltas();
    }
}
