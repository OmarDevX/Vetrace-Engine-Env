use super::*;
use vetrace_core::VetraceComponent;
use vetrace_particles::{ParticleBundle, ParticleEmitter};

/// Buttons for the particle effects to start from. Returns the clicked one.
pub(super) fn particle_preset_menu(ui: &mut egui::Ui) -> Option<&'static str> {
    let clicked = ParticleBundle::PRESETS.into_iter().map(|(name, _)| name).filter(|name| ui.button(*name).clicked()).last();
    if clicked.is_some() { ui.close(); }
    clicked
}

impl StudioEguiTool {
    pub(super) fn component_ui(
        &mut self,
        ui: &mut egui::Ui,
        entity: vetrace_core::Entity,
        component: &ReflectedComponentSnapshot,
        snapshot: &StudioSnapshot,
    ) {
        let title = format!("{}  ·  {}", component.schema.display_name, component.schema.category);
        egui::CollapsingHeader::new(title)
            .id_salt(("component", &component.schema.stable_id))
            .default_open(
                component.schema.stable_id == "vetrace.core.transform"
                    || component.schema.stable_id == LUA_SCRIPT_COMPONENT_ID,
            )
            .show(ui, |ui| {
                if let Some(description) = &component.schema.description {
                    ui.label(egui::RichText::new(description).small());
                }
                if component.schema.stable_id == ParticleEmitter::STABLE_ID {
                    ui.menu_button("Use a preset", |ui| {
                        if let Some(preset) = particle_preset_menu(ui) {
                            self.command(StudioCommand::ApplyParticlePreset { entity, preset });
                        }
                    });
                }
                for fields in component.fields.chunk_by(|a, b| a.schema.group == b.schema.group) {
                    let Some(group) = &fields[0].schema.group else {
                        for field in fields { self.field_ui(ui, entity, &component.schema.stable_id, field, snapshot); }
                        continue;
                    };
                    egui::CollapsingHeader::new(group)
                        .id_salt(("group", &component.schema.stable_id, group))
                        .default_open(true)
                        .show(ui, |ui| {
                            for field in fields { self.field_ui(ui, entity, &component.schema.stable_id, field, snapshot); }
                        });
                }
                if component.schema.removable {
                    if ui.small_button("Remove component").clicked() {
                        self.command(StudioCommand::RemoveComponent {
                            entity,
                            component: component.schema.stable_id.clone(),
                        });
                    }
                }
            });
    }

    fn field_ui(
        &mut self,
        ui: &mut egui::Ui,
        entity: vetrace_core::Entity,
        component: &str,
        field: &ReflectedFieldSnapshot,
        snapshot: &StudioSnapshot,
    ) {
        if is_lua_script_field(component, &field.path.to_string()) {
            for command in self.script_assets.field_ui(ui, entity, field, snapshot) {
                self.command(command);
            }
            return;
        }

        let mut value = field.value.clone();
        let drawn = ui.scope(|ui| draw_dynamic_value(ui, component, &field.schema, &field.path, &mut value));
        if let Some(description) = &field.schema.description { drawn.response.on_hover_text(description); }
        if drawn.inner {
            self.command(StudioCommand::SetField {
                entity,
                component: component.to_string(),
                path: field.path.clone(),
                value,
            });
        }
    }
}
