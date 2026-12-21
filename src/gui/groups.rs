//! Static named groups editor.

use egui::{RichText, Ui};

use crate::db::Person;
use crate::db::groups::{GroupDraft, GroupMember, GroupSummary};
use crate::gui::drawer;
use crate::gui::person_criteria::PersonCriteriaFields;
use crate::gui::watchlist::PersonRow;
use crate::i18n::{tr, tr_args};
use crate::model::person_search::PersonSearchCriteria;

/// A group buffered for editing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupEdit {
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub rule_mode: bool,
    pub rule: PersonCriteriaFields,
    pub color: Option<u32>,
}

impl GroupEdit {
    pub fn from_record(record: &crate::db::groups::GroupRecord) -> Self {
        let mut rule = PersonCriteriaFields::default();
        if let Some(criteria) = &record.rule {
            rule.load(criteria);
        }
        Self {
            id: Some(record.id.clone()),
            name: record.name.clone(),
            description: record.description.clone().unwrap_or_default(),
            rule_mode: record.rule.is_some(),
            rule,
            color: record.color,
        }
    }

    pub fn to_draft(&self, rule: Option<PersonSearchCriteria>) -> GroupDraft {
        GroupDraft {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            rule,
            color: self.color,
        }
    }
}

/// Members matching a dynamic group rule in the current People index.
pub fn rule_members(rows: &[PersonRow], criteria: &PersonSearchCriteria) -> Vec<GroupMember> {
    let mut members: Vec<GroupMember> = rows
        .iter()
        .filter(|row| row.search_document().matches(criteria))
        .map(|row| GroupMember {
            person_id: row.id.clone(),
            name: row.display_name.clone(),
        })
        .collect();
    members.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.person_id.cmp(&right.person_id))
    });
    members
}

/// What the group view asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupEvent {
    New,
    Select(String),
    Save(Box<GroupDraft>),
    Delete(String),
    AddMember(String),
    RemoveMember(String),
    Print,
}

/// State owned by the window while the Groups sub-tab is visible.
#[derive(Debug, Default)]
pub struct GroupsState {
    pub groups: Vec<GroupSummary>,
    pub selected: Option<String>,
    pub draft: GroupEdit,
    pub members: Vec<GroupMember>,
    pub filter: String,
    pub search: String,
    pub editing: bool,
    pub error: Option<String>,
    pub loaded: bool,
    pub counts_dirty: bool,
    pub rule_members: Vec<GroupMember>,
    pub rule_signature: Option<PersonSearchCriteria>,
}

/// Draws the group list and editor.
pub fn show(
    ui: &mut Ui,
    state: &mut GroupsState,
    people: &[Person],
    surname_first: bool,
    rows: &[PersonRow],
) -> Option<GroupEvent> {
    let mut event = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("common.filter"));
        ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text(tr("groups.filter_hint")));
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
        }
        if ui
            .add(egui::Button::new(RichText::new(tr("groups.new")).strong()))
            .clicked()
        {
            event = Some(GroupEvent::New);
        }
    });
    ui.separator();
    if drawer::stacks_vertically(ui) {
        ui.vertical(|ui| {
            group_list(ui, state, &mut event, true);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("group_editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    group_editor(ui, state, people, surname_first, rows, &mut event)
                });
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| group_list(ui, state, &mut event, false));
            ui.separator();
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("group_editor")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        group_editor(ui, state, people, surname_first, rows, &mut event)
                    });
            });
        });
    }
    event
}

fn group_list(ui: &mut Ui, state: &mut GroupsState, event: &mut Option<GroupEvent>, compact: bool) {
    if compact {
        ui.set_width(ui.available_width());
    } else {
        ui.set_width(300.0);
    }
    let needle = state.filter.trim().to_lowercase();
    let mut list = egui::ScrollArea::vertical()
        .id_salt("group_list")
        .auto_shrink([false, false]);
    if compact {
        list = list.max_height(180.0);
    }
    list.show(ui, |ui| {
        if state.groups.is_empty() {
            ui.label(RichText::new(tr("groups.empty")).weak().small());
        }
        for group in &state.groups {
            if !needle.is_empty() && !group.name.to_lowercase().contains(&needle) {
                continue;
            }
            let selected = state.selected.as_deref() == Some(group.id.as_str());
            let label = tr_args(
                "groups.list_item",
                &[
                    ("name", group.name.clone()),
                    ("count", group.member_count.to_string()),
                ],
            );
            ui.horizontal(|ui| {
                if let Some(color) = group.color {
                    crate::gui::symbols::color_swatch(ui, color32(color));
                }
                if ui.selectable_label(selected, label).clicked() {
                    *event = Some(GroupEvent::Select(group.id.clone()));
                }
            });
        }
    });
}

fn color32(value: u32) -> egui::Color32 {
    egui::Color32::from_rgb(
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    )
}

fn color_value(color: egui::Color32) -> u32 {
    ((color.r() as u32) << 16) | ((color.g() as u32) << 8) | color.b() as u32
}

fn group_editor(
    ui: &mut Ui,
    state: &mut GroupsState,
    people: &[Person],
    surname_first: bool,
    rows: &[PersonRow],
    event: &mut Option<GroupEvent>,
) {
    if !state.editing {
        ui.label(RichText::new(tr("groups.select_prompt")).weak());
        return;
    }
    ui.heading(if state.draft.id.is_some() {
        tr("groups.edit_title")
    } else {
        tr("groups.new_title")
    });
    egui::Grid::new("group_fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr("groups.name_required")).strong());
            ui.text_edit_singleline(&mut state.draft.name);
            ui.end_row();

            ui.label(tr("groups.description"));
            ui.add(
                egui::TextEdit::multiline(&mut state.draft.description)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
        });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut state.draft.rule_mode,
            false,
            tr("groups.manual_members"),
        );
        ui.radio_value(&mut state.draft.rule_mode, true, tr("groups.rule_members"));
    });
    ui.horizontal(|ui| {
        let mut colored = state.draft.color.is_some();
        if ui
            .checkbox(&mut colored, tr("groups.colour_code"))
            .changed()
        {
            state.draft.color = colored.then_some(0x3B82F6);
        }
        if let Some(value) = state.draft.color {
            let mut color = color32(value);
            if ui.color_edit_button_srgba(&mut color).changed() {
                state.draft.color = Some(color_value(color));
            }
        }
    });

    let mut rule = None;
    let mut rule_problem = None;
    if state.draft.rule_mode {
        state.draft.rule.show(ui, "group_rule");
        match state.draft.rule.criteria() {
            Some(criteria) if !criteria.is_empty() => {
                if state.rule_signature.as_ref() != Some(&criteria) {
                    state.rule_members = rule_members(rows, &criteria);
                    state.rule_signature = Some(criteria.clone());
                }
                rule = Some(criteria);
            }
            Some(_) => {
                state.rule_members.clear();
                state.rule_signature = None;
                rule_problem = Some(tr("groups.rule_need_criterion"));
            }
            None => {
                state.rule_members.clear();
                state.rule_signature = None;
                rule_problem = Some(tr("groups.rule_invalid"));
            }
        }
    } else {
        state.rule_members.clear();
        state.rule_signature = None;
    }

    if let Some(problem) = rule_problem {
        ui.label(
            RichText::new(problem)
                .color(ui.visuals().error_fg_color)
                .small(),
        );
    }
    if let Some(error) = &state.error {
        ui.label(
            RichText::new(error)
                .color(ui.visuals().error_fg_color)
                .small(),
        );
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !state.draft.name.trim().is_empty() && (!state.draft.rule_mode || rule.is_some()),
                egui::Button::new(RichText::new(tr("common.save")).strong()),
            )
            .clicked()
        {
            *event = Some(GroupEvent::Save(Box::new(
                state.draft.to_draft(rule.clone()),
            )));
        }
        if let Some(id) = state.draft.id.clone()
            && ui.button(tr("common.delete")).clicked()
        {
            *event = Some(GroupEvent::Delete(id));
        }
        if state.draft.id.is_some()
            && ui
                .add_enabled(
                    !state.draft.rule_mode || rule.is_some(),
                    egui::Button::new(tr("groups.print")),
                )
                .clicked()
        {
            *event = Some(GroupEvent::Print);
        }
    });

    if state.draft.id.is_none() {
        return;
    }
    ui.separator();
    if state.draft.rule_mode {
        ui.label(
            RichText::new(tr_args(
                "groups.rule_matches",
                &[("count", state.rule_members.len().to_string())],
            ))
            .strong(),
        );
        if state.rule_members.is_empty() {
            ui.label(RichText::new(tr("common.no_matches")).weak().small());
        }
        for member in &state.rule_members {
            ui.label(RichText::new(&member.name).strong());
        }
        return;
    }

    ui.label(
        RichText::new(tr_args(
            "groups.members",
            &[("count", state.members.len().to_string())],
        ))
        .strong(),
    );
    if state.members.is_empty() {
        ui.label(RichText::new(tr("inspector.none")).weak().small());
    }
    for member in &state.members {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&member.name).strong());
            if ui.small_button(tr("common.remove")).clicked() {
                *event = Some(GroupEvent::RemoveMember(member.person_id.clone()));
            }
        });
    }
    ui.separator();
    ui.label(RichText::new(tr("groups.add_person")).strong());
    ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(tr("media.search_people_hint")));
    let needle = state.search.trim().to_lowercase();
    let choices: Vec<&Person> = people
        .iter()
        .filter(|person| {
            !state
                .members
                .iter()
                .any(|member| member.person_id == person.id)
        })
        .filter(|person| {
            needle.is_empty()
                || crate::gui::inspector::person_label(person, surname_first)
                    .to_lowercase()
                    .contains(&needle)
        })
        .take(12)
        .collect();
    egui::ScrollArea::vertical()
        .id_salt("group_people")
        .max_height(150.0)
        .show(ui, |ui| {
            if choices.is_empty() {
                ui.label(RichText::new(tr("common.no_matches")).weak().small());
            }
            for person in choices {
                ui.horizontal(|ui| {
                    ui.label(crate::gui::inspector::person_label(person, surname_first));
                    if ui.small_button(tr("common.add")).clicked() {
                        *event = Some(GroupEvent::AddMember(person.id.clone()));
                    }
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Person;
    use egui::{Context, RawInput};

    fn state() -> GroupsState {
        GroupsState {
            groups: vec![GroupSummary {
                id: "g1".to_string(),
                name: "Friends".to_string(),
                description: None,
                rule: None,
                color: None,
                member_count: 1,
            }],
            selected: Some("g1".to_string()),
            draft: GroupEdit {
                id: Some("g1".to_string()),
                name: "Friends".to_string(),
                description: String::new(),
                rule_mode: false,
                rule: PersonCriteriaFields::default(),
                color: None,
            },
            members: vec![GroupMember {
                person_id: "p1".to_string(),
                name: "Ada King".to_string(),
            }],
            editing: true,
            ..GroupsState::default()
        }
    }

    #[test]
    fn rule_members_match_the_people_index() {
        use crate::db::FamilyTree;
        use crate::model::person_search::PersonSearchCriteria;
        use std::collections::HashMap;

        let mut tree = FamilyTree::default();
        tree.people.push(Person::new("Ada", "King", "F"));
        tree.people.push(Person::new("Charles", "Babbage", "M"));
        let rows = crate::gui::watchlist::rows(
            &tree,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            None,
            false,
            true,
        );
        let members = rule_members(
            &rows,
            &PersonSearchCriteria {
                name: "ada".to_string(),
                ..PersonSearchCriteria::default()
            },
        );
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].name, "Ada King");
    }

    #[test]
    fn group_view_renders_headless() {
        let ctx = Context::default();
        let mut state = state();
        let people = vec![
            Person::new("Ada", "King", "F"),
            Person::new("Charles", "Babbage", "M"),
        ];
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            show(ui, &mut state, &people, false, &[]);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the group view paints");
    }
}
