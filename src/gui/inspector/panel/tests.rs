use crate::db::Person;
use crate::gui::inspector::form::InspectorForm;
use crate::i18n::tr;
use egui::{Context, RawInput};

use super::super::connections::Connections;
use super::InspectorContext;
use super::can_save;
use super::cards::gender_word;
use super::editors::{lifespan_summary, profile_card};

#[test]
fn can_save_requires_a_name_and_valid_dates() {
    let mut form = InspectorForm::default();
    assert!(!can_save(&form, false), "empty form cannot save");

    form.given_name = "Ada".to_string();
    assert!(can_save(&form, false), "named form can save");

    form.birth = "not a date".to_string();
    assert!(!can_save(&form, false), "invalid dates block saving");

    form.birth = "1 JAN 1900".to_string();
    assert!(can_save(&form, false), "valid dates allow saving");
    assert!(!can_save(&form, true), "busy app blocks saving");
}

#[test]
fn gender_words_cover_the_three_codes() {
    assert_eq!(gender_word("M"), tr("inspector.male"));
    assert_eq!(gender_word("F"), tr("inspector.female"));
    assert_eq!(gender_word("X"), tr("inspector.unknown"));
}

#[test]
fn lifespan_summary_formats_known_years() {
    let mut form = InspectorForm {
        birth: "12 JAN 1815".to_string(),
        death: "1852".to_string(),
        ..InspectorForm::default()
    };
    assert_eq!(lifespan_summary(&form).as_deref(), Some("1815–1852"));

    form.death.clear();
    assert_eq!(lifespan_summary(&form).as_deref(), Some("b. 1815"));

    form.birth.clear();
    form.death = "ABT 1852".to_string();
    assert_eq!(lifespan_summary(&form).as_deref(), Some("d. 1852"));

    form.death.clear();
    assert_eq!(lifespan_summary(&form), None);
}

#[test]
fn cards_fill_available_width() {
    let ctx = Context::default();
    let mut inner_width = 0.0;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(320.0);
        let outer = ui.available_width();
        super::card(ui, "Title", |ui| {
            inner_width = ui.available_width();
        });
        assert!(inner_width < outer);
        assert!(
            inner_width > outer - 40.0,
            "card content should fill the container: {inner_width} vs {outer}"
        );
    });
    output.textures_delta.clear();
    assert!(!output.shapes.is_empty());
}

#[test]
fn profile_header_renders_bookmark_star_states() {
    let person = Person::new("Ada", "King", "F");
    let mut form = InspectorForm::default();
    for bookmarked in [false, true] {
        let ctx = Context::default();
        let context = InspectorContext {
            person: Some(&person),
            dates: None,
            connections: Connections::default(),
            associations: &[],
            groups: &[],
            labels: &[],
            bookmarked,
            facts: &[],
            notes: &[],
            privacy: None,
            root_relationship: None,
            is_root: false,
            surname_first: false,
            editor_mode: false,
            audit_mode: false,
            busy: false,
        };
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(320.0);
            assert!(profile_card(ui, &person, &mut form, &context).is_none());
        });
        output.textures_delta.clear();
        assert!(
            !output.shapes.is_empty(),
            "header paints with bookmarked={bookmarked}"
        );
    }
}
