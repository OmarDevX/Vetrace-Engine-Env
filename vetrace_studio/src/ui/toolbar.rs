use super::*;

const MODEL_EXTENSIONS: &[&str] = &["glb", "gltf", "obj"];

impl StudioEguiTool {
    pub(super) fn draw_toolbar(
        &mut self,
        ctx: &egui::Context,
        snapshot: &StudioSnapshot,
    ) -> egui::InnerResponse<()> {
        ctx.root_ui(|root| {
            egui::Panel::top("vetrace_studio_toolbar")
                .resizable(false)
                .show(root, |ui| {
                    ui.horizontal(|ui| {
                        ui.strong("Vetrace Studio");
                        ui.separator();
                        self.draw_recovery_controls(ui, snapshot);
                        self.draw_file_menu(ui, snapshot);
                        self.draw_history_controls(ui, snapshot);
                        self.draw_player_controls(ui, snapshot);
                        self.draw_creation_controls(ui, snapshot);
                        self.draw_scene_status_and_navigation(ui, snapshot);
                    });
                })
        })
    }

    fn draw_recovery_controls(&self, ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
        if !snapshot.recovery_available {
            return;
        }
        ui.colored_label(egui::Color32::YELLOW, "Unsaved recovery available");
        if ui.button("Recover").clicked() {
            self.command(StudioCommand::RecoverSession);
        }
        if ui.button("Discard").clicked() {
            self.command(StudioCommand::DiscardRecovery);
        }
        ui.separator();
    }

    fn draw_file_menu(&self, ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
        ui.menu_button("File", |ui| {
            let scenes = snapshot.project_root.join("assets/scenes");
            let can_switch = !snapshot.dirty && !snapshot.scripts_dirty;
            if ui
                .add_enabled(can_switch, egui::Button::new("New Scene…"))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_directory(&scenes)
                    .add_filter("Vetrace Scene", &["vscene"])
                    .set_file_name("new_scene.vscene")
                    .save_file()
                {
                    self.command(StudioCommand::NewScene(path));
                }
                ui.close();
            }
            if ui
                .add_enabled(can_switch, egui::Button::new("Open Scene…"))
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_directory(&scenes)
                    .add_filter("Vetrace Scene", &["vscene"])
                    .pick_file()
                {
                    self.command(StudioCommand::OpenScene(path));
                }
                ui.close();
            }
            if ui.button("Save Scene As…").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_directory(&scenes)
                    .add_filter("Vetrace Scene", &["vscene"])
                    .set_file_name("scene.vscene")
                    .save_file()
                {
                    self.command(StudioCommand::SaveSceneAs(path));
                }
                ui.close();
            }
            ui.separator();
            if ui.button("Set Current as Main Scene").clicked() {
                self.command(StudioCommand::SetCurrentSceneAsMain);
                ui.close();
            }
        });
    }

    fn draw_history_controls(&mut self, ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
        if ui.button("Save").clicked() {
            self.command(StudioCommand::SaveAllScripts);
            self.command(StudioCommand::SaveScene);
        }
        if ui
            .add_enabled(snapshot.can_undo, egui::Button::new("Undo"))
            .on_hover_text("Ctrl+Z")
            .clicked()
        {
            self.command(StudioCommand::Undo);
        }
        if ui
            .add_enabled(snapshot.can_redo, egui::Button::new("Redo"))
            .on_hover_text("Ctrl+Shift+Z")
            .clicked()
        {
            self.command(StudioCommand::Redo);
        }
        if ui.button("Reload").clicked() {
            if snapshot.dirty || snapshot.scripts_dirty {
                self.confirmation = Some(Confirmation::Reload);
            } else {
                self.command(StudioCommand::ReloadScene);
            }
        }
        ui.separator();
    }

    fn draw_player_controls(&mut self, ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
        if !snapshot.player_running {
            if ui.button("▶ Play").on_hover_text("Save and run the game (F6)").clicked() {
                self.bottom_tab = BottomTab::Console;
                self.command(StudioCommand::PlayProject);
            }
            if ui
                .button("Debug")
                .on_hover_text("Save and run with the Lua debugger")
                .clicked()
            {
                self.bottom_tab = BottomTab::Scripts;
                self.command(StudioCommand::DebugProject);
            }
        } else {
            if ui.button("■ Stop").clicked() {
                self.command(StudioCommand::StopProject);
            }
            self.draw_debugger_controls(ui, snapshot);
        }
        if ui.button("Export").clicked() {
            self.bottom_tab = BottomTab::Build;
        }
        if ui.button("Script").clicked() {
            self.bottom_tab = BottomTab::Scripts;
        }
        ui.separator();
    }

    fn draw_debugger_controls(&self, ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
        if !snapshot.debugger.connected {
            return;
        }
        if snapshot.debugger.paused.is_some() {
            for (label, command) in [
                ("Continue", LuaDebuggerCommand::Continue),
                ("Into", LuaDebuggerCommand::StepInto),
                ("Over", LuaDebuggerCommand::StepOver),
                ("Out", LuaDebuggerCommand::StepOut),
            ] {
                if ui.button(label).clicked() {
                    self.command(StudioCommand::DebugCommand(command));
                }
            }
        } else if ui.button("Pause").clicked() {
            self.command(StudioCommand::DebugCommand(LuaDebuggerCommand::Pause));
        }
    }

    fn draw_creation_controls(&self, ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
        #[cfg(feature = "raytracing")]
        {
            self.draw_ray_tracing_menu(ui, snapshot.ray_tracing);
            ui.separator();
        }
        #[cfg(feature = "render_2d")]
        {
            let is_2d = snapshot.viewport_mode == vetrace_editor::EditorViewportMode::TwoD;
            if ui.selectable_label(is_2d, "2D").clicked() {
                self.command(StudioCommand::SetViewportMode(vetrace_editor::EditorViewportMode::TwoD));
            }
            if ui.selectable_label(!is_2d, "3D").clicked() {
                self.command(StudioCommand::SetViewportMode(vetrace_editor::EditorViewportMode::ThreeD));
            }
            ui.separator();
        }
        ui.menu_button("Add", |ui| {
            if ui.button("Empty Entity").clicked() {
                self.command(StudioCommand::SpawnEmpty);
                ui.close();
            }
            if ui.button("Model…").on_hover_text("Import a .glb, .gltf or .obj file and place it").clicked() {
                ui.close();
                if let Some(path) = rfd::FileDialog::new().set_title("Add Model").add_filter("Models", MODEL_EXTENSIONS).pick_file() {
                    self.command(StudioCommand::SpawnModel { path, screen_position: None });
                }
            }
            #[cfg(feature = "render_2d")]
            if ui.button("Sprite 2D").clicked() {
                self.command(StudioCommand::SpawnSprite2D);
                ui.close();
            }
            ui.menu_button("Light", |ui| {
                for kind in LightKind::ALL {
                    if ui.button(kind.label()).clicked() {
                        self.command(StudioCommand::SpawnLight(kind));
                        ui.close();
                    }
                }
            });
            let hover = "Exposure, colours and glow for the whole scene";
            if ui.button(crate::lights::POST_PROCESSING).on_hover_text(hover).clicked() {
                self.command(StudioCommand::SpawnPostProcessing);
                ui.close();
            }
            ui.menu_button("Particles", |ui| {
                if let Some(preset) = inspector::particle_preset_menu(ui) { self.command(StudioCommand::SpawnParticles(preset)); }
            });
            ui.separator();
            for (label, kind) in [
                ("Cube", vetrace_primitives::PrimitiveKind::Cube),
                ("Sphere", vetrace_primitives::PrimitiveKind::Sphere),
                ("Capsule", vetrace_primitives::PrimitiveKind::Capsule),
                ("Plane", vetrace_primitives::PrimitiveKind::Plane),
                ("Quad", vetrace_primitives::PrimitiveKind::Quad),
            ] {
                if ui.button(label).clicked() {
                    self.command(StudioCommand::SpawnPrimitive(kind));
                    ui.close();
                }
            }
        });
        if ui.button("Delete").clicked() {
            self.command(StudioCommand::DeleteSelected);
        }
        ui.separator();
    }

    #[cfg(feature = "raytracing")]
    fn draw_ray_tracing_menu(&self, ui: &mut egui::Ui, view: RayTracingView) {
        let label = match view.mode {
            None => "Ray tracing: Off",
            Some(RaytracingMode::Dlss) if view.dlss == DlssSupport::Supported => "Ray tracing: DLSS",
            Some(RaytracingMode::Dlss) => "Ray tracing: no DLSS",
            Some(_) => "Ray tracing: On",
        };
        // Stays open, to compare settings.
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        ui.add_enabled_ui(view.supported, |ui| {
            egui::containers::menu::MenuButton::new(label).config(config).ui(ui, |ui| {
                for (mode, name) in [
                    (None, "Off"),
                    (Some(RaytracingMode::Dlss), "DLSS"),
                    (Some(RaytracingMode::Denoised), "Engine denoiser"),
                ] {
                    let built = mode != Some(RaytracingMode::Dlss) || view.dlss != DlssSupport::NotBuilt;
                    if ui.add_enabled(built, egui::Button::selectable(view.mode == mode, name)).clicked() {
                        self.command(StudioCommand::SetRayTracedView(mode));
                        ui.close();
                    }
                }
                if view.mode == Some(RaytracingMode::Dlss) && view.dlss == DlssSupport::Supported {
                    ui.separator();
                    ui.weak("DLSS quality").on_hover_text("How much is ray traced. The less, the faster and the softer.");
                    for (quality, name) in [
                        (DlssQuality::Quality, "Quality"),
                        (DlssQuality::Balanced, "Balanced"),
                        (DlssQuality::Performance, "Performance"),
                    ] {
                        if ui.radio(view.dlss_quality == quality, name).clicked() {
                            self.command(StudioCommand::SetDlssQualityView(quality));
                        }
                    }
                }
                ui.separator();
                let mut light_cache = view.light_cache;
                if ui.checkbox(&mut light_cache, "Remember bounced light")
                    .on_hover_text("Faster. Bounced light takes a moment to follow lights that change.")
                    .changed()
                {
                    self.command(StudioCommand::SetLightCacheView(light_cache));
                }
                let mut caustics = view.caustics;
                if ui.checkbox(&mut caustics, "Caustics (experimental)").changed() {
                    self.command(StudioCommand::SetCausticsView(caustics));
                }
                let note = match view.dlss {
                    DlssSupport::Supported => return,
                    DlssSupport::NotBuilt => "This Studio was built without DLSS, see docs/ray-tracing.md.",
                    DlssSupport::Unsupported => {
                        "DLSS isn't available and looks like Engine denoiser. Often DLSS_SDK is not set; the terminal says more once DLSS is chosen."
                    }
                };
                ui.separator();
                ui.set_max_width(220.0);
                ui.weak(note);
            })
            .0
            .on_hover_text("How Studio shows the scene. Project settings decide how the game looks.")
            .on_disabled_hover_text("This graphics card or its driver has no ray tracing.");
        });
    }

    fn draw_scene_status_and_navigation(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: &StudioSnapshot,
    ) {
        let dirty = if snapshot.dirty || snapshot.scripts_dirty {
            " • modified"
        } else {
            ""
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Quit").clicked() {
                if snapshot.dirty || snapshot.scripts_dirty {
                    self.confirmation = Some(Confirmation::Quit);
                } else {
                    self.command(StudioCommand::Quit);
                }
            }
            if ui.button("Projects").clicked() {
                if snapshot.dirty || snapshot.scripts_dirty {
                    self.confirmation = Some(Confirmation::ProjectManager);
                } else {
                    self.command(StudioCommand::OpenProjectManager);
                }
            }
            ui.label(&snapshot.project_name);
            draw_frame_rate(ui, snapshot);
            // Last, because it can do with less room.
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(format!("{}{}", snapshot.scene_path, dirty)).truncate());
            });
        });
    }
}

fn draw_frame_rate(ui: &mut egui::Ui, snapshot: &StudioSnapshot) {
    if snapshot.frame_seconds <= 0.0 { return; }
    ui.weak(format!("{:.0} fps", 1.0 / snapshot.frame_seconds)).on_hover_ui(|ui| {
        ui.label(format!("{:.1} ms per frame", snapshot.frame_seconds * 1000.0));
        #[cfg(feature = "raytracing")]
        {
            let view = snapshot.ray_tracing;
            let times = [("Ray tracing", view.trace_us), ("DLSS", view.dlss_us.filter(|_| view.mode == Some(RaytracingMode::Dlss)))];
            for (name, us) in times.into_iter().filter(|_| view.mode.is_some()) {
                if let Some(us) = us { ui.label(format!("{name}: {:.1} ms on the graphics card", us as f32 / 1000.0)); }
            }
        }
    });
}
