//! Focused descendant, pedigree and family graphs for large trees.

use std::collections::HashMap;

use egui::Vec2;
use egui::{Align2, FontId, Layout, PointerButton, RichText, Sense, Ui};

use crate::db::FamilyTree;
use crate::db::focused::{FocusedMode, PersonContext};
use crate::gui::canvas_hud::{self, HudAction};
use crate::gui::connectors::paint_connectors;
use crate::gui::nodes::{hit_test, paint_nodes};
use crate::gui::theme;
use crate::i18n::tr;

use super::canvas_state::CanvasState;

const PEDIGREE_GENERATIONS: [usize; 3] = [3, 5, 6];
const DESCENDANT_GENERATIONS: [usize; 6] = [2, 3, 4, 5, 6, 7];

/// What the focused graph asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum FocusedGraphAction {
    Back,
    Cancel,
    SelectPerson(String),
    SetRoot { person_id: String, name: String },
}

/// Focused graph data and viewport state.
pub(in crate::gui) struct FocusedGraphState {
    pub root_id: String,
    pub root_name: String,
    pub mode: FocusedMode,
    pub generations: usize,
    pub tree: FamilyTree,
    pub canvas: CanvasState,
    pub selected: Option<String>,
    pub context: Option<PersonContext>,
    pub dirty: bool,
    pub context_dirty: bool,
    pub tree_token: Option<u64>,
    pub context_token: Option<u64>,
    pub loading: bool,
    pub context_loading: bool,
    pub error: Option<String>,
}

impl FocusedGraphState {
    pub(super) fn new(root_id: String, root_name: String) -> Self {
        Self {
            selected: Some(root_id.clone()),
            root_id,
            root_name,
            mode: FocusedMode::Pedigree,
            generations: 3,
            tree: FamilyTree::default(),
            canvas: CanvasState::default(),
            context: None,
            dirty: true,
            context_dirty: true,
            tree_token: None,
            context_token: None,
            loading: true,
            context_loading: true,
            error: None,
        }
    }
}

fn mode_label(mode: FocusedMode) -> &'static str {
    match mode {
        FocusedMode::Pedigree => tr("pedigree.pedigree"),
        FocusedMode::Family => tr("family.mode"),
        FocusedMode::Descendants => tr("descendants.mode"),
    }
}

fn default_generations(mode: FocusedMode) -> usize {
    match mode {
        FocusedMode::Pedigree => 3,
        FocusedMode::Family => 1,
        FocusedMode::Descendants => 3,
    }
}

/// Draws the focused graph and its on-demand inspector.
pub(super) fn show(
    ui: &mut Ui,
    state: &mut FocusedGraphState,
    surname_first: bool,
    root_person_id: Option<&str>,
) -> Option<FocusedGraphAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        if ui.button(tr("focused_graph.back")).clicked() {
            action = Some(FocusedGraphAction::Back);
        }
        let title = if state.root_name.is_empty() {
            tr("focused_graph.title")
        } else {
            state.root_name.as_str()
        };
        ui.heading(title);
        if state.loading || state.context_loading {
            ui.spinner();
            if ui.button(tr("common.cancel")).clicked() {
                action = Some(FocusedGraphAction::Cancel);
            }
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let mut mode = state.mode;
            ui.selectable_value(
                &mut mode,
                FocusedMode::Descendants,
                mode_label(FocusedMode::Descendants),
            );
            ui.selectable_value(
                &mut mode,
                FocusedMode::Family,
                mode_label(FocusedMode::Family),
            );
            ui.selectable_value(
                &mut mode,
                FocusedMode::Pedigree,
                mode_label(FocusedMode::Pedigree),
            );
            if mode != state.mode {
                state.mode = mode;
                state.generations = default_generations(mode);
                state.dirty = true;
            }
        });
    });

    ui.horizontal(|ui| match state.mode {
        FocusedMode::Pedigree => {
            ui.label(tr("pedigree.generations"));
            for generations in PEDIGREE_GENERATIONS {
                if ui
                    .selectable_value(&mut state.generations, generations, generations.to_string())
                    .changed()
                {
                    state.dirty = true;
                }
            }
        }
        FocusedMode::Descendants => {
            ui.label(tr("descendants.generations"));
            for generations in DESCENDANT_GENERATIONS {
                if ui
                    .selectable_value(&mut state.generations, generations, generations.to_string())
                    .changed()
                {
                    state.dirty = true;
                }
            }
        }
        FocusedMode::Family => {}
    });

    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }

    egui::Panel::right("focused_graph_inspector")
        .resizable(true)
        .min_size(240.0)
        .show(ui, |ui| {
            inspector(ui, state, surname_first, &mut action);
        });

    let (response, painter) =
        ui.allocate_painter(ui.available_size_before_wrap(), Sense::click_and_drag());
    let viewport_rect = response.rect;
    if viewport_rect.width() <= 0.0 || viewport_rect.height() <= 0.0 {
        return action;
    }
    if state.canvas.pending_framing {
        state.canvas.fit_scene(viewport_rect);
        state.canvas.pending_framing = false;
    }

    let palette = theme::canvas_palette(ui.visuals().dark_mode);
    painter.rect_filled(viewport_rect, 0.0, palette.background);
    let center_available = state
        .canvas
        .scene
        .nodes
        .iter()
        .any(|node| node.person_id == state.root_id);
    let hud = canvas_hud::show(ui, viewport_rect, None, center_available);
    match hud.action {
        Some(HudAction::ZoomIn) => {
            state
                .canvas
                .viewport
                .zoom_at(1.25, viewport_rect.center(), viewport_rect);
        }
        Some(HudAction::ZoomOut) => {
            state
                .canvas
                .viewport
                .zoom_at(0.8, viewport_rect.center(), viewport_rect);
        }
        Some(HudAction::FitToScreen) => state.canvas.fit_scene(viewport_rect),
        Some(HudAction::CenterOnRoot) => {
            if let Some(node) = state
                .canvas
                .scene
                .nodes
                .iter()
                .find(|node| node.person_id == state.root_id)
            {
                state.canvas.viewport.pan =
                    super::loading::pan_centering(node.bounds.center(), state.canvas.viewport.zoom);
            }
        }
        Some(HudAction::FocusDepth(_)) | Some(HudAction::ShowAll) | None => {}
    }
    let pointer_over_hud = ui
        .input(|input| input.pointer.hover_pos())
        .is_some_and(|pos| hud.rect.contains(pos));

    let (scroll_y, pointer_pos) =
        ui.input(|input| (input.smooth_scroll_delta.y, input.pointer.hover_pos()));
    if response.hovered()
        && !pointer_over_hud
        && let Some(cursor) = pointer_pos
    {
        state
            .canvas
            .viewport
            .apply_scroll_y(scroll_y, cursor, viewport_rect);
    }
    if !pointer_over_hud
        && response.drag_started_by(PointerButton::Primary)
        && let Some(pos) = response.interact_pointer_pos()
    {
        let canvas_pos = state.canvas.viewport.screen_to_canvas(pos, viewport_rect);
        state.canvas.drag_started_on_node = hit_test(&state.canvas.scene, canvas_pos).is_some();
    }
    let pointer_delta = ui.input(|input| input.pointer.delta());
    let pans = !pointer_over_hud
        && ((response.dragged_by(PointerButton::Primary) && !state.canvas.drag_started_on_node)
            || response.dragged_by(PointerButton::Middle));
    if pans && pointer_delta != Vec2::ZERO {
        state.canvas.viewport.pan_by(pointer_delta);
    }

    let hit = if pointer_over_hud {
        None
    } else {
        response.interact_pointer_pos().and_then(|pos| {
            let canvas_pos = state.canvas.viewport.screen_to_canvas(pos, viewport_rect);
            hit_test(&state.canvas.scene, canvas_pos).map(|node| node.person_id.clone())
        })
    };
    if let Some(person_id) = hit {
        if response.double_clicked() {
            let name = state
                .canvas
                .scene
                .nodes
                .iter()
                .find(|node| node.person_id == person_id)
                .map(|node| node.display_name.clone())
                .unwrap_or_default();
            action = Some(FocusedGraphAction::SetRoot { person_id, name });
        } else if response.clicked() {
            action = Some(FocusedGraphAction::SelectPerson(person_id));
        }
    }

    paint_connectors(
        &painter,
        &state.canvas.connectors,
        &state.canvas.viewport,
        viewport_rect,
        palette.connector,
    );
    let badges = HashMap::new();
    paint_nodes(
        &painter,
        &state.canvas.scene,
        &state.canvas.viewport,
        viewport_rect,
        crate::gui::nodes::NodeHighlights {
            selected: state.selected.as_deref(),
            root: root_person_id,
        },
        &badges,
        &palette,
    );
    if state.canvas.scene.nodes.is_empty() && !state.loading {
        painter.text(
            viewport_rect.center(),
            Align2::CENTER_CENTER,
            tr("focused_graph.empty"),
            FontId::proportional(16.0),
            super::HINT_COLOR,
        );
    }
    action
}

fn inspector(
    ui: &mut Ui,
    state: &FocusedGraphState,
    surname_first: bool,
    action: &mut Option<FocusedGraphAction>,
) {
    ui.heading(tr("focused_graph.inspector"));
    let Some(context) = state.context.as_ref() else {
        if state.context_loading {
            ui.spinner();
            ui.label(RichText::new(tr("focused_graph.loading")).weak());
        } else {
            ui.label(RichText::new(tr("focused_graph.no_person")).weak());
        }
        return;
    };
    let name = crate::model::name::format_name(
        &context.person.name_prefix,
        &context.person.given_name,
        &context.person.middle_name,
        &context.person.surname,
        &context.person.name_suffix,
        surname_first,
    );
    ui.heading(if name.is_empty() {
        tr("focused_graph.title")
    } else {
        name.as_str()
    });
    ui.label(format!(
        "{}: {}",
        tr("people.column_gender"),
        crate::gui::watchlist::display_gender(&context.person.gender)
    ));
    if let Some(date) = context.vitals.birth.as_deref() {
        ui.label(format!("{}: {}", tr("people.column_birth_date"), date));
    }
    if let Some(place) = context.vitals.birth_place.as_deref() {
        ui.label(format!("{}: {}", tr("people.column_birth_place"), place));
    }
    if let Some(date) = context.vitals.death.as_deref() {
        ui.label(format!("{}: {}", tr("people.column_death_date"), date));
    }
    if let Some(place) = context.vitals.death_place.as_deref() {
        ui.label(format!("{}: {}", tr("people.column_death_place"), place));
    }
    if state.selected.as_deref() != Some(state.root_id.as_str())
        && ui.button(tr("focused_graph.center")).clicked()
    {
        *action = Some(FocusedGraphAction::SetRoot {
            person_id: context.person.id.clone(),
            name,
        });
    }
    ui.separator();
    relative_list(ui, tr("inspector.parents"), &context.parents, action);
    relative_list(ui, tr("inspector.spouses"), &context.spouses, action);
    relative_list(ui, tr("inspector.children"), &context.children, action);
}

fn relative_list(
    ui: &mut Ui,
    label: &str,
    people: &[crate::db::focused::RelatedPerson],
    action: &mut Option<FocusedGraphAction>,
) {
    if people.is_empty() {
        return;
    }
    ui.label(RichText::new(label).strong());
    for person in people {
        if ui.selectable_label(false, &person.name).clicked() {
            *action = Some(FocusedGraphAction::SelectPerson(person.id.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Person;
    use crate::db::focused::{PersonContext, RelatedPerson};
    use crate::db::people::VitalDates;
    use egui::{Context, RawInput};

    fn person(id: &str, given: &str) -> Person {
        let mut person = Person::new(given, "Root", "F");
        person.id = id.to_string();
        person
    }

    #[test]
    fn focused_graph_renders_an_empty_scene() {
        let ctx = Context::default();
        let mut state = FocusedGraphState::new("root".to_string(), "Ada Root".to_string());
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let action = show(ui, &mut state, false, None);
            assert!(action.is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the focused graph paints");
    }

    #[test]
    fn inspector_lists_relatives_and_can_center_the_graph() {
        let ctx = Context::default();
        let mut state = FocusedGraphState::new("root".to_string(), "Ada Root".to_string());
        state.selected = Some("child".to_string());
        state.context = Some(PersonContext {
            person: person("child", "Cara"),
            vitals: VitalDates::default(),
            parents: vec![RelatedPerson {
                id: "root".to_string(),
                name: "Ada Root".to_string(),
            }],
            spouses: Vec::new(),
            children: Vec::new(),
        });
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let _ = show(ui, &mut state, false, Some("root"));
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the inspector paints");
    }
}
