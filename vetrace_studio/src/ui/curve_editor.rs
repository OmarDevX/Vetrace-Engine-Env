use super::*;
use egui::{pos2, vec2, Color32, Pos2, Rect, Sense, Shape, Stroke, StrokeKind};

const HANDLE: f32 = 5.0;

/// Edits a list of `[time, value]` points by dragging them.
pub(super) fn curve_editor(ui: &mut egui::Ui, id: egui::Id, label: &str, value: &mut DynamicValue) -> bool {
    let mut points = read_points::<2>(value);
    if points.is_empty() { points.push([0.0, 1.0]); }
    let mut selected = selection(ui, id, points.len());
    let highest = points.iter().fold(1.0_f32, |highest, point| highest.max(point[1].abs()));
    let top = nice_limit(highest);
    let bottom = if points.iter().any(|point| point[1] < 0.0) { -top } else { 0.0 };

    ui.horizontal(|ui| {
        ui.label(label);
        ui.weak(format!("{bottom} to {top}"));
    });
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width().max(80.0), 84.0), Sense::click_and_drag());
    let plot = area.shrink(HANDLE + 1.0);
    let to_screen = |point: &[f32; 2]| {
        pos2(plot.left() + point[0] * plot.width(), plot.bottom() - (point[1] - bottom) / (top - bottom) * plot.height())
    };
    let from_screen = |place: Pos2| {
        [
            ((place.x - plot.left()) / plot.width()).clamp(0.0, 1.0),
            (bottom + (plot.bottom() - place.y) / plot.height() * (top - bottom)).clamp(bottom, top),
        ]
    };

    let handles: Vec<Pos2> = points.iter().map(to_screen).collect();
    let mut changed = edit_points(&response, &handles, &mut points, &mut selected, from_screen, |point, to| *point = to);

    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 3.0, visuals.extreme_bg_color);
    let faint = Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.35));
    for quarter in 0..=4 {
        let share = quarter as f32 / 4.0;
        painter.vline(plot.left() + share * plot.width(), plot.y_range(), faint);
        painter.hline(plot.x_range(), plot.top() + share * plot.height(), faint);
    }
    let (first, last) = (points[0], points[points.len() - 1]);
    let line = std::iter::once([0.0, first[1]]).chain(points.iter().copied()).chain(std::iter::once([1.0, last[1]]));
    painter.add(Shape::line(line.map(|point| to_screen(&point)).collect(), Stroke::new(2.0, visuals.selection.bg_fill)));
    for (index, point) in points.iter().enumerate() {
        let fill = if index == selected { visuals.strong_text_color() } else { visuals.selection.bg_fill };
        painter.circle(to_screen(point), HANDLE - 1.0, fill, Stroke::new(1.0, visuals.extreme_bg_color));
    }

    ui.horizontal(|ui| {
        changed |= time_drag(ui, &mut points, selected);
        ui.label("Value");
        changed |= ui.add(egui::DragValue::new(&mut points[selected][1]).speed(0.01)).changed();
        changed |= remove_button(ui, &mut points, &mut selected);
    });
    finish(ui, id, points, selected, changed, value)
}

/// Edits a list of `[time, red, green, blue, alpha]` stops.
pub(super) fn gradient_editor(ui: &mut egui::Ui, id: egui::Id, label: &str, value: &mut DynamicValue) -> bool {
    let mut stops = read_points::<5>(value);
    if stops.is_empty() { stops.push([0.0, 1.0, 1.0, 1.0, 1.0]); }
    let mut selected = selection(ui, id, stops.len());

    ui.label(label);
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width().max(80.0), 32.0), Sense::click_and_drag());
    let bar = Rect::from_min_max(area.min + vec2(HANDLE, 0.0), area.max - vec2(HANDLE, HANDLE * 2.0));
    let to_screen = |time: f32| bar.left() + time * bar.width();
    let handles: Vec<Pos2> = stops.iter().map(|stop| pos2(to_screen(stop[0]), bar.bottom() + HANDLE)).collect();
    let before = stops.clone();
    let from_screen = |place: Pos2| {
        let time = ((place.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
        let [red, green, blue, alpha] = color_at(&before, time);
        [time, red, green, blue, alpha]
    };
    // Dragging only moves a stop in time.
    let mut changed = edit_points(&response, &handles, &mut stops, &mut selected, from_screen, |stop, to| stop[0] = to[0]);

    let painter = ui.painter_at(area);
    const SQUARE: f32 = 6.0;
    for column in 0..(bar.width() / SQUARE).ceil() as u32 {
        for row in 0..(bar.height() / SQUARE).ceil() as u32 {
            let shade = if (column + row) % 2 == 0 { Color32::from_gray(70) } else { Color32::from_gray(120) };
            let corner = bar.min + vec2(column as f32, row as f32) * SQUARE;
            painter.rect_filled(Rect::from_min_size(corner, vec2(SQUARE, SQUARE)).intersect(bar), 0.0, shade);
        }
    }
    let mut mesh = egui::Mesh::default();
    const STEPS: u32 = 64;
    for step in 0..=STEPS {
        let time = step as f32 / STEPS as f32;
        for y in [bar.top(), bar.bottom()] { mesh.colored_vertex(pos2(to_screen(time), y), shown_color(color_at(&stops, time))); }
        if step > 0 {
            let corner = step * 2;
            mesh.add_triangle(corner - 2, corner - 1, corner);
            mesh.add_triangle(corner - 1, corner + 1, corner);
        }
    }
    painter.add(Shape::mesh(mesh));
    let visuals = ui.visuals();
    for (index, stop) in stops.iter().enumerate() {
        let mark = Rect::from_center_size(pos2(to_screen(stop[0]), bar.bottom() + HANDLE), vec2(HANDLE * 1.8, HANDLE * 1.8));
        let [red, green, blue, _] = color_at(&stops[index..=index], 0.0);
        let edge = if index == selected { visuals.strong_text_color() } else { visuals.weak_text_color() };
        painter.rect(mark, 2.0, shown_color([red, green, blue, 1.0]), Stroke::new(1.5, edge), StrokeKind::Inside);
    }

    ui.horizontal(|ui| {
        changed |= time_drag(ui, &mut stops, selected);
        // Apart from its alpha, or a color that is see-through would be lost.
        let [_, red, green, blue, alpha] = &mut stops[selected];
        let mut color = [*red, *green, *blue];
        if ui.color_edit_button_rgb(&mut color).changed() {
            [*red, *green, *blue] = color;
            changed = true;
        }
        ui.label("Alpha");
        changed |= ui.add(egui::DragValue::new(alpha).speed(0.01).range(0.0..=1.0)).changed();
        changed |= remove_button(ui, &mut stops, &mut selected);
    });
    finish(ui, id, stops, selected, changed, value)
}

/// Selects, drags, adds and removes points with the mouse.
fn edit_points<const N: usize>(
    response: &egui::Response,
    handles: &[Pos2],
    points: &mut Vec<[f32; N]>,
    selected: &mut usize,
    from_screen: impl Fn(Pos2) -> [f32; N],
    move_to: impl Fn(&mut [f32; N], [f32; N]),
) -> bool {
    let Some(pointer) = response.interact_pointer_pos() else { return false; };
    let near = handles
        .iter()
        .enumerate()
        .map(|(index, handle)| (index, handle.distance(pointer)))
        .filter(|(_, distance)| *distance <= HANDLE * 2.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index);
    if response.secondary_clicked() {
        let Some(index) = near.filter(|_| points.len() > 1) else { return false; };
        points.remove(index);
        *selected = (*selected).min(points.len() - 1);
        return true;
    }
    if response.is_pointer_button_down_on() && response.ctx.input(|input| input.pointer.primary_pressed()) {
        match near {
            Some(index) => *selected = index,
            None => {
                let point = from_screen(pointer);
                *selected = points.iter().position(|other| other[0] > point[0]).unwrap_or(points.len());
                points.insert(*selected, point);
                return true;
            }
        }
    }
    if !response.dragged_by(egui::PointerButton::Primary) { return false; }
    let mut to = from_screen(pointer);
    // A point stays between its neighbours.
    let earliest = selected.checked_sub(1).map_or(0.0, |before| points[before][0]);
    let latest = points.get(*selected + 1).map_or(1.0, |after| after[0]);
    to[0] = to[0].clamp(earliest, latest.max(earliest));
    move_to(&mut points[*selected], to);
    true
}

fn time_drag<const N: usize>(ui: &mut egui::Ui, points: &mut [[f32; N]], selected: usize) -> bool {
    let earliest = selected.checked_sub(1).map_or(0.0, |before| points[before][0]);
    let latest = points.get(selected + 1).map_or(1.0, |after| after[0]);
    ui.label("Time");
    ui.add(egui::DragValue::new(&mut points[selected][0]).speed(0.005).range(earliest..=latest.max(earliest))).changed()
}

fn remove_button<const N: usize>(ui: &mut egui::Ui, points: &mut Vec<[f32; N]>, selected: &mut usize) -> bool {
    let clicked = ui
        .add_enabled(points.len() > 1, egui::Button::new("Remove").small())
        .on_hover_text("Click an empty place to add a point, and right-click one to remove it.")
        .clicked();
    if clicked {
        points.remove(*selected);
        *selected = (*selected).min(points.len() - 1);
    }
    clicked
}

fn selection(ui: &egui::Ui, id: egui::Id, count: usize) -> usize {
    ui.data(|data| data.get_temp::<usize>(id)).unwrap_or(0).min(count - 1)
}

fn finish<const N: usize>(ui: &egui::Ui, id: egui::Id, points: Vec<[f32; N]>, selected: usize, changed: bool, value: &mut DynamicValue) -> bool {
    ui.data_mut(|data| data.insert_temp(id, selected));
    if changed { *value = write_points(&points); }
    changed
}

/// The smallest of 1, 2, 5, 10, 20 and so on that is not below the value.
fn nice_limit(value: f32) -> f32 {
    let mut limit = 1.0;
    for step in [2.0, 2.5, 2.0].into_iter().cycle().take(30) {
        if limit >= value { break; }
        limit *= step;
    }
    limit
}

fn color_at(stops: &[[f32; 5]], time: f32) -> [f32; 4] {
    let after = stops.iter().position(|stop| stop[0] > time).unwrap_or(stops.len());
    let (a, b) = (stops[after.saturating_sub(1)], stops[after.min(stops.len() - 1)]);
    let share = if b[0] > a[0] { ((time - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0) } else { 0.0 };
    std::array::from_fn(|channel| a[channel + 1] + (b[channel + 1] - a[channel + 1]) * share)
}

fn shown_color([red, green, blue, alpha]: [f32; 4]) -> Color32 {
    egui::Rgba::from_rgba_unmultiplied(red.clamp(0.0, 1.0), green.clamp(0.0, 1.0), blue.clamp(0.0, 1.0), alpha.clamp(0.0, 1.0)).into()
}

fn read_points<const N: usize>(value: &DynamicValue) -> Vec<[f32; N]> {
    let DynamicValue::Array(points) = value else { return Vec::new(); };
    points
        .iter()
        .filter_map(|point| {
            let DynamicValue::Array(numbers) = point else { return None; };
            let numbers: Vec<f32> = numbers
                .iter()
                .filter_map(|number| match number {
                    DynamicValue::F64(number) => Some(*number as f32),
                    DynamicValue::I64(number) => Some(*number as f32),
                    DynamicValue::U64(number) => Some(*number as f32),
                    _ => None,
                })
                .collect();
            numbers.try_into().ok()
        })
        .collect()
}

fn write_points<const N: usize>(points: &[[f32; N]]) -> DynamicValue {
    DynamicValue::Array(
        points.iter().map(|point| DynamicValue::Array(point.iter().map(|number| DynamicValue::F64(f64::from(*number))).collect())).collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_survive_editing_and_limits_are_round() {
        let points = [[0.0, 1.0], [0.25, 3.5]];
        assert_eq!(read_points::<2>(&write_points(&points)), points);
        assert_eq!([0.3, 1.0, 1.1, 3.5, 7.0, 180.0].map(nice_limit), [1.0, 1.0, 2.0, 5.0, 10.0, 200.0]);
    }

    /// Runs the editor for a frame at a time with the mouse doing something.
    struct Mouse {
        context: egui::Context,
        value: DynamicValue,
        area: Rect,
    }

    impl Mouse {
        fn new(points: &[[f32; 2]]) -> Self {
            let mut mouse = Self { context: egui::Context::default(), value: write_points(points), area: Rect::NOTHING };
            mouse.frame(Vec::new());
            mouse
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))), events, ..Default::default() };
            let (value, area) = (&mut self.value, &mut self.area);
            let mut output = self.context.clone().run_ui(input, |ui| {
                let top = ui.cursor().top() + ui.text_style_height(&egui::TextStyle::Body).max(ui.spacing().interact_size.y) + ui.spacing().item_spacing.y;
                curve_editor(ui, egui::Id::unique("curve"), "Size", value);
                *area = Rect::from_min_size(pos2(ui.min_rect().left(), top), vec2(ui.min_rect().width(), 84.0)).shrink(HANDLE + 1.0);
            });
            output.textures_delta.clear();
        }

        fn at(&self, time: f32, share: f32) -> Pos2 {
            pos2(self.area.left() + time * self.area.width(), self.area.bottom() - share * self.area.height())
        }

        fn button(&mut self, pos: Pos2, button: egui::PointerButton, pressed: bool) {
            self.frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE },
            ]);
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.frame(vec![egui::Event::PointerMoved(from)]);
            self.button(from, egui::PointerButton::Primary, true);
            self.frame(vec![egui::Event::PointerMoved(from.lerp(to, 0.5))]);
            self.frame(vec![egui::Event::PointerMoved(to)]);
            self.button(to, egui::PointerButton::Primary, false);
        }

        fn points(&self) -> Vec<[f32; 2]> { read_points(&self.value) }
    }

    #[test]
    fn points_can_be_added_dragged_and_removed_with_the_mouse() {
        let mut mouse = Mouse::new(&[[0.0, 1.0], [1.0, 1.0]]);
        // A press on an empty place adds a point, which then follows the mouse.
        mouse.drag(mouse.at(0.5, 0.5), mouse.at(0.25, 0.75));
        let points = mouse.points();
        assert_eq!(points.len(), 3, "{points:?}");
        assert!((points[1][0] - 0.25).abs() < 0.03 && (points[1][1] - 0.75).abs() < 0.06, "{points:?}");
        // It cannot pass its neighbours.
        mouse.drag(mouse.at(points[1][0], points[1][1]), mouse.at(1.4, 0.2));
        assert_eq!(mouse.points()[1][0], 1.0);

        let place = mouse.at(0.0, 1.0);
        mouse.frame(vec![egui::Event::PointerMoved(place)]);
        mouse.button(place, egui::PointerButton::Secondary, true);
        mouse.button(place, egui::PointerButton::Secondary, false);
        assert_eq!(mouse.points().len(), 2);
    }
}
