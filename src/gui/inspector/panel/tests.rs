use crate::gui::inspector::form::InspectorForm;
use crate::i18n::tr;
use egui::{Context, RawInput};

use super::can_save;
use super::cards::gender_word;
use super::editors::lifespan_summary;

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
