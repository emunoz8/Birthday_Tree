use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

use crate::tree::{Birthday, BirthdayTree, DateField, Direction, InsertResult, Node, VisitStep};

const NODE_WIDTH: f32 = 150.0;
const NODE_HEIGHT: f32 = 62.0;
const LEVEL_HEIGHT: f32 = 105.0;

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const LEFT_COLOR: Color32 = Color32::from_rgb(90, 170, 255);
const RIGHT_COLOR: Color32 = Color32::from_rgb(255, 170, 90);
const CURSOR_COLOR: Color32 = Color32::from_rgb(255, 210, 60);

const HIGHLIGHT_DURATION: Duration = Duration::from_millis(600);
const COMPARE_DURATION: Duration = Duration::from_millis(1100);
const MOVE_DURATION: Duration = Duration::from_millis(1500);
const REVEAL_DURATION: Duration = Duration::from_millis(450);

const ZOOM_MIN: f32 = 0.4;
const ZOOM_MAX: f32 = 2.5;
const ZOOM_STEP: f32 = 0.15;

/// Smoothstep easing so the arrow eases into and out of its motion instead
/// of moving at a constant (and comparatively jarring) speed.
fn ease_in_out(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Node/level dimensions scaled by the current zoom level, computed once per
/// frame and threaded through the drawing functions so every shape, stroke,
/// and font on the canvas scales together.
#[derive(Clone, Copy)]
struct TreeLayout {
    node_width: f32,
    node_height: f32,
    level_height: f32,
    zoom: f32,
}

impl TreeLayout {
    fn new(zoom: f32) -> Self {
        Self {
            node_width: NODE_WIDTH * zoom,
            node_height: NODE_HEIGHT * zoom,
            level_height: LEVEL_HEIGHT * zoom,
            zoom,
        }
    }
}

/// Which part of a single node's "visit" the insertion animation is
/// currently showing.
enum AnimPhase {
    /// The cursor has just landed on this node.
    Highlight,
    /// Stepping through the year/month/day comparisons in order.
    Compare(usize),
    /// The direction has been decided; a marker travels toward the child.
    Move,
}

impl AnimPhase {
    fn duration(&self) -> Duration {
        match self {
            AnimPhase::Highlight => HIGHLIGHT_DURATION,
            AnimPhase::Compare(_) => COMPARE_DURATION,
            AnimPhase::Move => MOVE_DURATION,
        }
    }
}

/// The birthday being inserted and the path the search took to find its spot.
struct PendingInsertion {
    birthday: Birthday,
    trace: Vec<VisitStep>,
    parent_name: String,
}

struct InsertAnimation {
    pending: PendingInsertion,
    step_index: usize,
    phase: AnimPhase,
    phase_started: Instant,
}

pub struct BirthdayTreeApp {
    tree: BirthdayTree,
    name_input: String,
    date_month: u32,
    date_day: u32,
    date_year: i32,
    message: String,
    highlighted_id: Option<u64>,
    animation: Option<InsertAnimation>,
    auto_play: bool,
    reveal_started: Option<Instant>,
    zoom: f32,
}

impl Default for BirthdayTreeApp {
    fn default() -> Self {
        Self {
            tree: BirthdayTree::new(),
            name_input: String::new(),
            date_month: 1,
            date_day: 1,
            date_year: 2000,
            message: String::from("Add the first birthday. It will become the root."),
            highlighted_id: None,
            animation: None,
            auto_play: false,
            reveal_started: None,
            zoom: 1.0,
        }
    }
}

impl eframe::App for BirthdayTreeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.tick_animation();

        egui::Panel::top("controls").show(ui, |ui| {
            ui.add_space(8.0);

            ui.heading("Birthday Binary Search Tree");

            ui.label("Younger birthdays go left. Older birthdays go right.");

            ui.add_space(8.0);

            ui.horizontal_wrapped(|ui| {
                ui.label("Name:");

                let name_response = ui.add(
                    egui::TextEdit::singleline(&mut self.name_input)
                        .hint_text("Example: Edwin")
                        .desired_width(180.0),
                );

                let enter_pressed = name_response.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));

                ui.label("Birthday:");

                egui::ComboBox::from_id_salt("birthday_month")
                    .selected_text(MONTH_NAMES[(self.date_month - 1) as usize])
                    .show_ui(ui, |ui| {
                        for (index, name) in MONTH_NAMES.iter().enumerate() {
                            ui.selectable_value(&mut self.date_month, index as u32 + 1, *name);
                        }
                    });

                ui.add(
                    egui::DragValue::new(&mut self.date_day)
                        .range(1..=31)
                        .prefix("day "),
                );

                ui.add(
                    egui::DragValue::new(&mut self.date_year)
                        .range(1900..=2100)
                        .prefix("year "),
                );

                if ui.button("Add birthday").clicked() || enter_pressed {
                    self.add_birthday();
                }

                if ui.button("Rebalance tree").clicked() {
                    self.rebalance();
                }

                if ui.button("Clear").clicked() {
                    self.clear();
                }
            });

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(format!("Birthdays: {}", self.tree.len()));

                ui.separator();

                ui.label(format!("Tree height: {}", self.tree.height()));

                ui.separator();

                ui.colored_label(LEFT_COLOR, "Younger ← left");

                ui.separator();

                ui.colored_label(RIGHT_COLOR, "Older → right");
            });

            ui.add_space(6.0);

            if self.animation.is_some() {
                ui.horizontal(|ui| {
                    let play_pause_label = if self.auto_play {
                        "⏸ Pause"
                    } else {
                        "▶ Play"
                    };

                    if ui.button(play_pause_label).clicked() {
                        self.auto_play = !self.auto_play;
                    }

                    if ui.button("→ Step").clicked() {
                        self.step_animation();
                    }

                    ui.label("Step through the comparisons by hand, or let them play automatically.");
                });

                ui.add_space(6.0);
            }

            ui.label(&self.message);

            ui.add_space(8.0);
        });

        egui::Panel::right("birthday_list")
            .resizable(true)
            .default_size(240.0)
            .show(ui, |ui| {
                ui.heading("Insertion order");
                ui.separator();

                if self.tree.birthdays().is_empty() {
                    ui.label("No birthdays added.");
                    return;
                }

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (index, birthday) in self.tree.birthdays().iter().enumerate() {
                        ui.group(|ui| {
                            ui.label(format!("{}. {}", index + 1, birthday.name));

                            ui.small(birthday.formatted_date());
                        });

                        ui.add_space(4.0);
                    }
                });
            });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Tree visualization");

                ui.add_space(12.0);

                if ui.button("−").clicked() {
                    self.zoom = (self.zoom - ZOOM_STEP).max(ZOOM_MIN);
                }

                ui.label(format!("{:.0}%", self.zoom * 100.0));

                if ui.button("+").clicked() {
                    self.zoom = (self.zoom + ZOOM_STEP).min(ZOOM_MAX);
                }

                if ui.button("Reset zoom").clicked() {
                    self.zoom = 1.0;
                }

                ui.label("(or Ctrl + scroll over the tree)");
            });

            ui.add_space(6.0);

            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.draw_tree(ui);
                });
        });

        /*
         * Checked after every panel has run (so a click on "Add birthday"
         * earlier in this same frame is already reflected) — otherwise the
         * animation can start one frame too late to get a repaint request
         * and stalls until an unrelated input event nudges it forward.
         */
        let is_animating = self.animation.is_some()
            || self
                .reveal_started
                .is_some_and(|started| started.elapsed() < REVEAL_DURATION);

        if is_animating {
            ui.ctx().request_repaint();
        }
    }
}

impl BirthdayTreeApp {
    fn add_birthday(&mut self) {
        if self.animation.is_some() {
            return;
        }

        let name = self.name_input.trim();

        if name.is_empty() {
            self.message = "Enter the person's name.".to_string();
            return;
        }

        let Some(date) = NaiveDate::from_ymd_opt(self.date_year, self.date_month, self.date_day)
        else {
            self.message = String::from("That's not a valid calendar date.");
            return;
        };

        let result = self.tree.insert(name.to_string(), date);

        match result {
            InsertResult::Root => {
                self.message = format!("{name} became the root.");

                self.highlighted_id = self.tree.root().map(|node| node.birthday.id);
                self.reveal_started = Some(Instant::now());
            }

            InsertResult::LeftLeaf { parent_name, trace } => {
                self.start_insert_animation(parent_name, trace);
            }

            InsertResult::RightLeaf { parent_name, trace } => {
                self.start_insert_animation(parent_name, trace);
            }

            InsertResult::DuplicateDate { existing_name } => {
                self.message = format!(
                    "That birthday is already used by \
                     {existing_name}."
                );

                return;
            }
        }

        self.name_input.clear();
    }

    fn start_insert_animation(&mut self, parent_name: String, trace: Vec<VisitStep>) {
        let birthday = self
            .tree
            .birthdays()
            .last()
            .expect("a birthday was just inserted")
            .clone();

        self.highlighted_id = None;
        self.reveal_started = None;

        self.message = Self::describe_phase(&trace, 0, &AnimPhase::Highlight);

        self.animation = Some(InsertAnimation {
            pending: PendingInsertion {
                birthday,
                trace,
                parent_name,
            },
            step_index: 0,
            phase: AnimPhase::Highlight,
            phase_started: Instant::now(),
        });
    }

    /// Auto-advances the in-progress insertion animation once its current
    /// phase's timer has elapsed. Does nothing while paused, with no
    /// animation running, or before the current phase has finished.
    fn tick_animation(&mut self) {
        if !self.auto_play {
            return;
        }

        let ready = self
            .animation
            .as_ref()
            .is_some_and(|anim| anim.phase_started.elapsed() >= anim.phase.duration());

        if ready {
            self.advance_animation();
        }
    }

    /// Advances the animation by exactly one phase regardless of timing,
    /// for the "→ Step" button — lets someone step through the comparisons
    /// by hand, whether or not auto-play is running.
    fn step_animation(&mut self) {
        self.advance_animation();
    }

    fn advance_animation(&mut self) {
        let Some(mut anim) = self.animation.take() else {
            return;
        };

        let comparisons_len = anim.pending.trace[anim.step_index].comparisons.len();

        let finished = match anim.phase {
            AnimPhase::Highlight => {
                anim.phase = AnimPhase::Compare(0);
                false
            }

            AnimPhase::Compare(index) => {
                anim.phase = if index + 1 < comparisons_len {
                    AnimPhase::Compare(index + 1)
                } else {
                    AnimPhase::Move
                };
                false
            }

            AnimPhase::Move => {
                if anim.step_index + 1 < anim.pending.trace.len() {
                    anim.step_index += 1;
                    anim.phase = AnimPhase::Highlight;
                    false
                } else {
                    true
                }
            }
        };

        if finished {
            self.message = format!(
                "{} was placed under {}.",
                anim.pending.birthday.name, anim.pending.parent_name
            );

            self.highlighted_id = Some(anim.pending.birthday.id);
            self.reveal_started = Some(Instant::now());
        } else {
            self.message = Self::describe_phase(&anim.pending.trace, anim.step_index, &anim.phase);

            anim.phase_started = Instant::now();
            self.animation = Some(anim);
        }
    }

    fn describe_phase(trace: &[VisitStep], step_index: usize, phase: &AnimPhase) -> String {
        let step = &trace[step_index];

        match phase {
            AnimPhase::Highlight => {
                format!("Checking {} ({})...", step.node_name, step.node_date)
            }

            AnimPhase::Compare(index) => {
                let comparison = step.comparisons[*index];

                let field_name = match comparison.field {
                    DateField::Year => "year",
                    DateField::Month => "month",
                    DateField::Day => "day",
                };

                if comparison.equal {
                    format!(
                        "{field_name} matches ({} = {}) — checking the next field...",
                        comparison.new_value, comparison.current_value
                    )
                } else if comparison.new_value > comparison.current_value {
                    format!(
                        "{field_name} {} is later than {} ← younger",
                        comparison.new_value, comparison.current_value
                    )
                } else {
                    format!(
                        "{field_name} {} is earlier than {} → older",
                        comparison.new_value, comparison.current_value
                    )
                }
            }

            AnimPhase::Move => match step.direction {
                Direction::Left => format!("← younger than {}, moving left", step.node_name),
                Direction::Right => format!("older than {}, moving right →", step.node_name),
            },
        }
    }

    fn rebalance(&mut self) {
        let Some(new_root) = self.tree.rebalance() else {
            self.message = String::from("Add at least one birthday before rebalancing.");
            return;
        };

        self.animation = None;
        self.highlighted_id = Some(new_root.id);
        self.reveal_started = Some(Instant::now());

        self.message = format!(
            "Tree rebalanced. {} ({}) is now the root.",
            new_root.name,
            new_root.formatted_date()
        );
    }

    fn clear(&mut self) {
        self.tree.clear();
        self.name_input.clear();
        self.highlighted_id = None;
        self.animation = None;
        self.reveal_started = None;

        self.message = String::from("Tree cleared. Add a birthday to create a new root.");
    }

    fn draw_tree(&mut self, ui: &mut egui::Ui) {
        let layout = TreeLayout::new(self.zoom);

        let height = self.tree.height();

        let required_width = (900.0_f32 * layout.zoom)
            .max(220.0 * layout.zoom * 2.0_f32.powi(height.saturating_sub(3) as i32));

        let required_height = 100.0 * layout.zoom + height as f32 * layout.level_height;

        let canvas_size = Vec2::new(required_width, required_height.max(300.0 * layout.zoom));

        let (response, painter) = ui.allocate_painter(canvas_size, Sense::hover());

        if response.hovered() {
            let zoom_delta = ui.input(|input| input.zoom_delta());

            if zoom_delta != 1.0 {
                self.zoom = (self.zoom * zoom_delta).clamp(ZOOM_MIN, ZOOM_MAX);
            }
        }

        let canvas = response.rect;

        painter.rect_filled(canvas, 8.0, ui.visuals().faint_bg_color);

        let Some(root) = self.tree.root() else {
            painter.text(
                canvas.center(),
                Align2::CENTER_CENTER,
                "The tree is empty",
                FontId::proportional(20.0 * layout.zoom),
                ui.visuals().weak_text_color(),
            );

            return;
        };

        let mut positions = HashMap::new();

        Self::calculate_positions(
            root,
            0,
            canvas.left() + layout.node_width,
            canvas.right() - layout.node_width,
            canvas.top() + 60.0 * layout.zoom,
            layout.level_height,
            &mut positions,
        );

        /*
         * While a birthday is mid-insertion, its node already exists in the
         * tree (so layout doesn't jump when it appears) but must stay
         * invisible — along with the edge leading to it — until the
         * traversal animation reaches it.
         */
        let pending_id = self.animation.as_ref().map(|anim| anim.pending.birthday.id);

        Self::draw_edges(
            root,
            &positions,
            &painter,
            ui.visuals().weak_text_color(),
            pending_id,
            layout,
        );

        self.draw_nodes(&positions, &painter, ui, pending_id, layout);

        if let Some(anim) = &self.animation {
            self.draw_insert_cursor(anim, &positions, &painter, layout);
        }
    }

    fn calculate_positions(
        node: &Node,
        depth: usize,
        minimum_x: f32,
        maximum_x: f32,
        top: f32,
        level_height: f32,
        positions: &mut HashMap<u64, Pos2>,
    ) {
        let x = (minimum_x + maximum_x) / 2.0;
        let y = top + depth as f32 * level_height;

        positions.insert(node.birthday.id, Pos2::new(x, y));

        if let Some(left) = node.left.as_deref() {
            Self::calculate_positions(left, depth + 1, minimum_x, x, top, level_height, positions);
        }

        if let Some(right) = node.right.as_deref() {
            Self::calculate_positions(right, depth + 1, x, maximum_x, top, level_height, positions);
        }
    }

    fn draw_edges(
        node: &Node,
        positions: &HashMap<u64, Pos2>,
        painter: &Painter,
        text_color: Color32,
        pending_id: Option<u64>,
        layout: TreeLayout,
    ) {
        let Some(parent_position) = positions.get(&node.birthday.id) else {
            return;
        };

        if let Some(left) = node.left.as_deref()
            && Some(left.birthday.id) != pending_id
        {
            if let Some(child_position) = positions.get(&left.birthday.id) {
                Self::draw_edge(
                    painter,
                    *parent_position,
                    *child_position,
                    "younger",
                    text_color,
                    layout,
                );
            }

            Self::draw_edges(left, positions, painter, text_color, pending_id, layout);
        }

        if let Some(right) = node.right.as_deref()
            && Some(right.birthday.id) != pending_id
        {
            if let Some(child_position) = positions.get(&right.birthday.id) {
                Self::draw_edge(
                    painter,
                    *parent_position,
                    *child_position,
                    "older",
                    text_color,
                    layout,
                );
            }

            Self::draw_edges(right, positions, painter, text_color, pending_id, layout);
        }
    }

    fn draw_edge(
        painter: &Painter,
        parent: Pos2,
        child: Pos2,
        label: &str,
        text_color: Color32,
        layout: TreeLayout,
    ) {
        let start = Pos2::new(parent.x, parent.y + layout.node_height / 2.0);

        let end = Pos2::new(child.x, child.y - layout.node_height / 2.0);

        painter.line_segment([start, end], Stroke::new(2.0 * layout.zoom, Color32::GRAY));

        let middle = Pos2::new((start.x + end.x) / 2.0, (start.y + end.y) / 2.0);

        painter.text(
            middle,
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0 * layout.zoom),
            text_color,
        );
    }

    fn draw_nodes(
        &self,
        positions: &HashMap<u64, Pos2>,
        painter: &Painter,
        ui: &egui::Ui,
        pending_id: Option<u64>,
        layout: TreeLayout,
    ) {
        fn visit(
            app: &BirthdayTreeApp,
            node: &Node,
            positions: &HashMap<u64, Pos2>,
            painter: &Painter,
            ui: &egui::Ui,
            pending_id: Option<u64>,
            layout: TreeLayout,
        ) {
            if Some(node.birthday.id) == pending_id {
                return;
            }

            let Some(position) = positions.get(&node.birthday.id) else {
                return;
            };

            app.draw_node(node, *position, painter, ui, layout);

            if let Some(left) = node.left.as_deref() {
                visit(app, left, positions, painter, ui, pending_id, layout);
            }

            if let Some(right) = node.right.as_deref() {
                visit(app, right, positions, painter, ui, pending_id, layout);
            }
        }

        if let Some(root) = self.tree.root() {
            visit(self, root, positions, painter, ui, pending_id, layout);
        }
    }

    fn draw_node(
        &self,
        node: &Node,
        position: Pos2,
        painter: &Painter,
        ui: &egui::Ui,
        layout: TreeLayout,
    ) {
        let is_highlighted = self.highlighted_id == Some(node.birthday.id);

        /*
         * A freshly-placed node grows in from a smaller scale for a moment,
         * so its arrival reads as an event rather than a silent pop-in.
         */
        let reveal_scale = match self.reveal_started {
            Some(started) if is_highlighted => {
                let t = (started.elapsed().as_secs_f32() / REVEAL_DURATION.as_secs_f32()).clamp(0.0, 1.0);

                0.5 + 0.5 * t
            }
            _ => 1.0,
        };

        let rectangle = Rect::from_center_size(
            position,
            Vec2::new(layout.node_width, layout.node_height) * reveal_scale,
        );

        let fill_color = if is_highlighted {
            ui.visuals().selection.bg_fill
        } else {
            ui.visuals().extreme_bg_color
        };

        let border_color = if is_highlighted {
            ui.visuals().selection.stroke.color
        } else {
            ui.visuals().widgets.inactive.bg_stroke.color
        };

        let border_width = if is_highlighted { 3.0 } else { 1.5 } * layout.zoom;

        painter.rect(
            rectangle,
            10.0 * layout.zoom,
            fill_color,
            Stroke::new(border_width, border_color),
            StrokeKind::Middle,
        );

        painter.text(
            Pos2::new(position.x, position.y - 10.0 * layout.zoom),
            Align2::CENTER_CENTER,
            &node.birthday.name,
            FontId::proportional(15.0 * layout.zoom),
            ui.visuals().text_color(),
        );

        painter.text(
            Pos2::new(position.x, position.y + 12.0 * layout.zoom),
            Align2::CENTER_CENTER,
            node.birthday.formatted_date(),
            FontId::monospace(13.0 * layout.zoom),
            ui.visuals().weak_text_color(),
        );
    }

    /// Draws the traveling cursor for an in-progress insertion: a tinted
    /// overlay directly on top of the node currently being checked (rather
    /// than a marker floating apart from it), a caption bubble attached to
    /// its top edge describing the current comparison, and — during the
    /// `Move` phase — a single arrow that eases its way toward whichever
    /// child (or the new node's future spot) the search is heading to.
    fn draw_insert_cursor(
        &self,
        anim: &InsertAnimation,
        positions: &HashMap<u64, Pos2>,
        painter: &Painter,
        layout: TreeLayout,
    ) {
        let step = &anim.pending.trace[anim.step_index];

        let Some(node_position) = positions.get(&step.node_id).copied() else {
            return;
        };

        let node_rect =
            Rect::from_center_size(node_position, Vec2::new(layout.node_width, layout.node_height));

        painter.rect_filled(node_rect, 10.0 * layout.zoom, CURSOR_COLOR.gamma_multiply(0.28));

        let pulse = 1.0 + 0.06 * (anim.phase_started.elapsed().as_secs_f32() * 3.0).sin().abs();
        let ring_padding = 12.0 * layout.zoom;
        let ring_size =
            Vec2::new(layout.node_width + ring_padding, layout.node_height + ring_padding) * pulse;

        painter.rect_stroke(
            Rect::from_center_size(node_position, ring_size),
            12.0 * layout.zoom,
            Stroke::new(3.0 * layout.zoom, CURSOR_COLOR),
            StrokeKind::Outside,
        );

        Self::draw_caption(painter, node_position, &self.message, layout);

        if let AnimPhase::Move = anim.phase {
            let next_id = anim
                .pending
                .trace
                .get(anim.step_index + 1)
                .map(|next_step| next_step.node_id)
                .unwrap_or(anim.pending.birthday.id);

            if let Some(target_position) = positions.get(&next_id) {
                let color = match step.direction {
                    Direction::Left => LEFT_COLOR,
                    Direction::Right => RIGHT_COLOR,
                };

                let t = ease_in_out(
                    (anim.phase_started.elapsed().as_secs_f32() / MOVE_DURATION.as_secs_f32())
                        .clamp(0.0, 1.0),
                );

                let start = Pos2::new(node_position.x, node_position.y + layout.node_height / 2.0);
                let end = Pos2::new(target_position.x, target_position.y - layout.node_height / 2.0);

                Self::draw_arrow(painter, start, end, t, color, layout.zoom);
            }
        }
    }

    /// Draws a caption bubble whose bottom edge overlaps the top of the
    /// node, so it reads as attached to the node rather than floating
    /// separately above it.
    fn draw_caption(painter: &Painter, node_position: Pos2, text: &str, layout: TreeLayout) {
        let bubble_size = Vec2::new(280.0, 30.0) * layout.zoom;

        let bubble_center = Pos2::new(
            node_position.x,
            node_position.y - layout.node_height / 2.0 - bubble_size.y / 2.0 + 8.0 * layout.zoom,
        );

        let bubble_rect = Rect::from_center_size(bubble_center, bubble_size);

        painter.rect(
            bubble_rect,
            8.0 * layout.zoom,
            Color32::from_rgba_unmultiplied(20, 20, 20, 235),
            Stroke::new(1.5 * layout.zoom, CURSOR_COLOR),
            StrokeKind::Middle,
        );

        painter.text(
            bubble_center,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(14.0 * layout.zoom),
            CURSOR_COLOR,
        );
    }

    /// Draws a shaft-and-arrowhead from `start` toward `start.lerp(end, t)`.
    /// Rendering only the traveled portion of the shaft (instead of a full
    /// static line with a marker sliding along it) makes each frame read as
    /// the arrow being drawn step by step toward its target.
    fn draw_arrow(painter: &Painter, start: Pos2, end: Pos2, t: f32, color: Color32, zoom: f32) {
        let tip = start + (end - start) * t;

        painter.line_segment([start, tip], Stroke::new(3.5 * zoom, color));

        if (tip - start).length() < 1.0 {
            return;
        }

        let direction = (tip - start).normalized();
        let back = direction * (-14.0 * zoom);
        let side = direction.rot90() * (6.0 * zoom);

        painter.add(egui::Shape::convex_polygon(
            vec![tip, tip + back + side, tip + back - side],
            color,
            Stroke::NONE,
        ));
    }
}
