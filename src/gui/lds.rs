//! LDS ordinance list and editor window.

use egui::{Context, RichText, Ui, Window};

use crate::db::FamilyTree;
use crate::db::lds::{LdsOrdinanceDraft, LdsOrdinanceRecord};
use crate::gui::date_picker::date_edit;
use crate::gui::inspector::person_label;
use crate::i18n::{fact_label, tr, tr_args};
use crate::model::lds::LdsOrdinanceKind;

/// One parent or spouse family offered by the ordinance editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LdsFamilyChoice {
    pub id: String,
    pub label: String,
}

/// State of the LDS ordinances window.
#[derive(Debug, Default)]
pub struct LdsOrdinanceState {
    pub person_id: String,
    pub title: String,
    pub ordinances: Vec<LdsOrdinanceRecord>,
    pub parent_families: Vec<LdsFamilyChoice>,
    pub spouse_families: Vec<LdsFamilyChoice>,
    pub editing: Option<LdsOrdinanceDraft>,
    pub editing_new: bool,
    pub confirm_delete: Option<String>,
    pub error: Option<String>,
}

impl LdsOrdinanceState {
    pub fn open(
        person_id: String,
        title: String,
        ordinances: Vec<LdsOrdinanceRecord>,
        parent_families: Vec<LdsFamilyChoice>,
        spouse_families: Vec<LdsFamilyChoice>,
    ) -> Self {
        Self {
            person_id,
            title,
            ordinances,
            parent_families,
            spouse_families,
            ..Self::default()
        }
    }

    pub fn set_data(
        &mut self,
        ordinances: Vec<LdsOrdinanceRecord>,
        parent_families: Vec<LdsFamilyChoice>,
        spouse_families: Vec<LdsFamilyChoice>,
    ) {
        self.ordinances = ordinances;
        self.parent_families = parent_families;
        self.spouse_families = spouse_families;
        self.editing = None;
        self.editing_new = false;
        self.confirm_delete = None;
        self.error = None;
    }

    pub fn begin_new(&mut self) {
        self.editing = Some(LdsOrdinanceDraft {
            event_type: LdsOrdinanceKind::Baptism.event_type().to_string(),
            ..LdsOrdinanceDraft::default()
        });
        self.editing_new = true;
        self.confirm_delete = None;
        self.error = None;
    }

    pub fn begin_edit(&mut self, record: &LdsOrdinanceRecord) {
        self.editing = Some(draft_from_record(record));
        self.editing_new = false;
        self.confirm_delete = None;
        self.error = None;
    }
}

/// What the LDS window asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LdsEvent {
    Save(Box<LdsOrdinanceDraft>),
    Delete(String),
    Close,
}

/// Draws the LDS ordinances window.
pub fn show(
    ctx: &Context,
    state: &mut LdsOrdinanceState,
    tree: &FamilyTree,
    surname_first: bool,
) -> Option<LdsEvent> {
    let mut open = true;
    let mut event = None;
    Window::new(tr_args("lds.title", &[("name", state.title.clone())]))
        .id(egui::Id::unique("lds_ordinances_window"))
        .collapsible(false)
        .resizable(true)
        .vscroll(true)
        .default_width(720.0)
        .default_height(620.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(RichText::new(tr("lds.description")).weak().small());
            ui.horizontal(|ui| {
                if state.editing.is_none() && ui.button(tr("lds.add")).clicked() {
                    state.begin_new();
                }
                if ui.button(tr("common.close")).clicked() {
                    event = Some(LdsEvent::Close);
                }
            });
            if let Some(error) = &state.error {
                ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
            }
            ui.separator();

            if state.ordinances.is_empty() && state.editing.is_none() {
                ui.label(RichText::new(tr("lds.empty")).weak());
            }
            for kind in LdsOrdinanceKind::ALL {
                let matching: Vec<LdsOrdinanceRecord> = state
                    .ordinances
                    .iter()
                    .filter(|record| record.event_type == kind.event_type())
                    .cloned()
                    .collect();
                if matching.is_empty() {
                    continue;
                }
                ui.label(
                    RichText::new(fact_label(kind.event_type(), matching[0].label.as_str()))
                        .strong(),
                );
                for record in &matching {
                    record_row(ui, state, record, tree, surname_first);
                }
                ui.separator();
            }

            if let Some(mut draft) = state.editing.take() {
                match editor(
                    ui,
                    &mut draft,
                    state.editing_new,
                    &state.parent_families,
                    &state.spouse_families,
                ) {
                    Some(EditorAction::Save) => {
                        state.editing = Some(draft.clone());
                        event = Some(LdsEvent::Save(Box::new(draft)));
                    }
                    Some(EditorAction::Delete) => {
                        if let Some(id) = draft.id.clone() {
                            state.confirm_delete = Some(id);
                            state.editing = Some(draft);
                        }
                    }
                    Some(EditorAction::Cancel) => {
                        state.error = None;
                    }
                    None => state.editing = Some(draft),
                }
            }

            if let Some(id) = state.confirm_delete.clone() {
                ui.separator();
                ui.label(
                    RichText::new(tr("lds.delete_confirm"))
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
                ui.horizontal(|ui| {
                    if ui.button(tr("common.delete")).clicked() {
                        event = Some(LdsEvent::Delete(id));
                    }
                    if ui.button(tr("common.cancel")).clicked() {
                        state.confirm_delete = None;
                    }
                });
            }
        });
    if !open {
        event = Some(LdsEvent::Close);
    }
    event
}

fn record_row(
    ui: &mut Ui,
    state: &mut LdsOrdinanceState,
    record: &LdsOrdinanceRecord,
    tree: &FamilyTree,
    surname_first: bool,
) {
    ui.push_id(&record.event_id, |ui| {
        ui.horizontal_wrapped(|ui| {
            let date = record
                .date
                .as_deref()
                .map(str::trim)
                .filter(|date| !date.is_empty())
                .unwrap_or("\u{2014}");
            ui.label(RichText::new(date).strong());
            if let Some(place) = record
                .place
                .as_deref()
                .map(str::trim)
                .filter(|place| !place.is_empty())
            {
                ui.label(RichText::new(place).weak().small());
            }
            if let Some(temple) = record
                .temple
                .as_deref()
                .map(str::trim)
                .filter(|temple| !temple.is_empty())
            {
                ui.label(
                    RichText::new(tr_args("lds.temple_label", &[("temple", temple)]))
                        .weak()
                        .small(),
                );
            }
            if let Some(status) = record
                .lds_status
                .as_deref()
                .map(str::trim)
                .filter(|status| !status.is_empty())
            {
                ui.label(
                    RichText::new(tr_args("lds.status_label", &[("status", status)]))
                        .weak()
                        .small(),
                );
            }
            if let Some(family_id) = record
                .family_id
                .as_deref()
                .or(record.sealing_family_id.as_deref())
            {
                ui.label(
                    RichText::new(tr_args(
                        "lds.family_label",
                        &[("family", family_label(tree, family_id, surname_first))],
                    ))
                    .weak()
                    .small(),
                );
            }
            if record.private {
                ui.label(RichText::new(tr("lds.private")).weak().small());
            }
            if state.editing.is_none() {
                if ui.small_button(tr("common.edit")).clicked() {
                    state.begin_edit(record);
                }
                if ui.small_button(tr("common.delete")).clicked() {
                    state.confirm_delete = Some(record.event_id.clone());
                }
            }
        });
    });
}

enum EditorAction {
    Save,
    Delete,
    Cancel,
}

fn editor(
    ui: &mut Ui,
    draft: &mut LdsOrdinanceDraft,
    is_new: bool,
    parent_families: &[LdsFamilyChoice],
    spouse_families: &[LdsFamilyChoice],
) -> Option<EditorAction> {
    let mut action = None;
    ui.separator();
    ui.label(
        RichText::new(if is_new {
            tr("lds.new_title")
        } else {
            tr("lds.edit_title")
        })
        .strong(),
    );
    let mut kind =
        LdsOrdinanceKind::from_event_type(&draft.event_type).unwrap_or(LdsOrdinanceKind::Baptism);
    egui::Grid::new("lds_editor_fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(tr("lds.type"));
            if is_new {
                let mut selected = kind;
                egui::ComboBox::from_id_salt("lds_type")
                    .selected_text(fact_label(kind.event_type(), kind.gedcom_tag()))
                    .show_ui(ui, |ui| {
                        for option in LdsOrdinanceKind::ALL {
                            ui.selectable_value(
                                &mut selected,
                                option,
                                fact_label(option.event_type(), option.gedcom_tag()),
                            );
                        }
                    });
                if selected != kind {
                    kind = selected;
                    draft.event_type = kind.event_type().to_string();
                    draft.family_id = None;
                    draft.sealing_family_id = None;
                }
            } else {
                ui.label(RichText::new(fact_label(kind.event_type(), kind.gedcom_tag())).strong());
            }
            ui.end_row();

            ui.label(tr("lds.date"));
            date_edit(ui, &mut draft.date, "lds_date");
            ui.end_row();

            ui.label(tr("lds.place"));
            ui.text_edit_singleline(&mut draft.place);
            ui.end_row();

            ui.label(tr("lds.temple"));
            ui.text_edit_singleline(&mut draft.temple);
            ui.end_row();

            ui.label(tr("lds.status"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut draft.status);
                egui::ComboBox::from_id_salt("lds_status_choice")
                    .selected_text("…")
                    .show_ui(ui, |ui| {
                        for value in kind.status_values() {
                            if ui
                                .selectable_label(draft.status == *value, *value)
                                .clicked()
                            {
                                draft.status = (*value).to_string();
                            }
                        }
                    });
            });
            ui.end_row();

            if kind.is_family_ordinance() {
                ui.label(tr("lds.spouse_family"));
                family_combo(
                    ui,
                    "lds_spouse_family",
                    &mut draft.family_id,
                    spouse_families,
                );
                ui.end_row();
            } else if kind.needs_sealing_family() {
                ui.label(tr("lds.parent_family"));
                family_combo(
                    ui,
                    "lds_parent_family",
                    &mut draft.sealing_family_id,
                    parent_families,
                );
                ui.end_row();
            }
        });
    ui.checkbox(&mut draft.private, tr("lds.private"));
    if (kind.is_family_ordinance() && draft.family_id.is_none())
        || (kind.needs_sealing_family() && draft.sealing_family_id.is_none())
    {
        ui.label(RichText::new(tr("lds.family_required")).weak().small());
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                (!kind.is_family_ordinance() || draft.family_id.is_some())
                    && (!kind.needs_sealing_family() || draft.sealing_family_id.is_some()),
                egui::Button::new(RichText::new(tr("common.save")).strong()),
            )
            .clicked()
        {
            action = Some(EditorAction::Save);
        }
        if ui.button(tr("common.cancel")).clicked() {
            action = Some(EditorAction::Cancel);
        }
        if !is_new && ui.button(tr("common.delete")).clicked() {
            action = Some(EditorAction::Delete);
        }
    });
    action
}

fn family_combo(
    ui: &mut Ui,
    id_salt: &str,
    selected: &mut Option<String>,
    choices: &[LdsFamilyChoice],
) {
    let current = selected
        .as_deref()
        .and_then(|id| choices.iter().find(|choice| choice.id == id))
        .map(|choice| choice.label.clone())
        .unwrap_or_else(|| tr("lds.choose_family").to_string());
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for choice in choices {
                if ui
                    .selectable_label(
                        selected.as_deref() == Some(choice.id.as_str()),
                        &choice.label,
                    )
                    .clicked()
                {
                    *selected = Some(choice.id.clone());
                }
            }
        });
}

fn draft_from_record(record: &LdsOrdinanceRecord) -> LdsOrdinanceDraft {
    LdsOrdinanceDraft {
        id: Some(record.event_id.clone()),
        event_type: record.event_type.clone(),
        date: record.date.clone().unwrap_or_default(),
        place: record.place.clone().unwrap_or_default(),
        temple: record.temple.clone().unwrap_or_default(),
        status: record.lds_status.clone().unwrap_or_default(),
        family_id: record.family_id.clone(),
        sealing_family_id: record.sealing_family_id.clone(),
        private: record.private,
    }
}

/// Builds the parent and spouse family choices for one person.
pub fn family_choices(
    tree: &FamilyTree,
    person_id: &str,
    surname_first: bool,
) -> (Vec<LdsFamilyChoice>, Vec<LdsFamilyChoice>) {
    let mut parents = Vec::new();
    for (family_id, child_id) in &tree.child_links {
        if child_id == person_id {
            parents.push(LdsFamilyChoice {
                id: family_id.clone(),
                label: family_label(tree, family_id, surname_first),
            });
        }
    }
    let mut spouses = Vec::new();
    for family in &tree.families {
        if family.husband_id.as_deref() == Some(person_id)
            || family.wife_id.as_deref() == Some(person_id)
        {
            spouses.push(LdsFamilyChoice {
                id: family.id.clone(),
                label: family_label(tree, &family.id, surname_first),
            });
        }
    }
    parents.sort_by(|left, right| left.label.cmp(&right.label));
    spouses.sort_by(|left, right| left.label.cmp(&right.label));
    (parents, spouses)
}

/// Human-readable label for one family.
pub fn family_label(tree: &FamilyTree, family_id: &str, surname_first: bool) -> String {
    let Some(family) = tree.families.iter().find(|family| family.id == family_id) else {
        return family_id.to_string();
    };
    let names: Vec<String> = [family.husband_id.as_deref(), family.wife_id.as_deref()]
        .into_iter()
        .flatten()
        .filter_map(|id| {
            tree.people
                .iter()
                .find(|person| person.id == id)
                .map(|person| person_label(person, surname_first))
        })
        .collect();
    if names.is_empty() {
        family_id.to_string()
    } else {
        names.join(" & ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Family, Person};
    use egui::{Context, RawInput};

    fn tree() -> FamilyTree {
        let mut child = Person::new("Ada", "King", "F");
        child.id = "p1".to_string();
        let mut parent = Person::new("Otto", "King", "M");
        parent.id = "p2".to_string();
        let mut spouse = Person::new("Bo", "King", "M");
        spouse.id = "p3".to_string();
        FamilyTree {
            people: vec![child, parent, spouse],
            families: vec![
                Family {
                    id: "f1".to_string(),
                    husband_id: Some("p2".to_string()),
                    wife_id: None,
                    created_at: String::new(),
                },
                Family {
                    id: "f2".to_string(),
                    husband_id: Some("p3".to_string()),
                    wife_id: Some("p1".to_string()),
                    created_at: String::new(),
                },
            ],
            child_links: vec![("f1".to_string(), "p1".to_string())],
        }
    }

    #[test]
    fn builds_parent_and_spouse_choices() {
        let (parents, spouses) = family_choices(&tree(), "p1", false);
        assert_eq!(parents.len(), 1);
        assert_eq!(parents[0].id, "f1");
        assert_eq!(spouses.len(), 1);
        assert_eq!(spouses[0].id, "f2");
    }

    #[test]
    fn window_renders_with_an_ordinance() {
        let ctx = Context::default();
        let mut state = LdsOrdinanceState {
            person_id: "p1".to_string(),
            title: "Ada King".to_string(),
            ordinances: vec![LdsOrdinanceRecord {
                event_id: "e1".to_string(),
                event_type: "BAPTISM_LDS".to_string(),
                label: "LDS Baptism".to_string(),
                date: Some("1900".to_string()),
                place_id: None,
                place: Some("Salt Lake City".to_string()),
                temple: Some("SLAKE".to_string()),
                lds_status: Some("COMPLETED".to_string()),
                private: false,
                family_id: None,
                sealing_family_id: None,
            }],
            ..LdsOrdinanceState::default()
        };
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui.ctx(), &mut state, &tree(), false).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}
