use crate::db::Person;
use crate::gui::inspector::form::InspectorForm;
use crate::i18n::tr;
use egui::{Context, RawInput};

use super::super::connections::Connections;
use super::InspectorContext;
use super::can_save;
use super::cards::gender_word;
use super::editors::{lifespan_summary, name_editors, profile_card, vital_editors};
use crate::gui::date_picker::date_edit_width;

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

#[test]
fn form_rows_fit_narrow_inspector_width() {
    let ctx = Context::default();
    let mut form = InspectorForm {
        given_name: "Ada".to_string(),
        surname: "King".to_string(),
        birth: "12 JAN 1815".to_string(),
        birth_place: "London".to_string(),
        death: "1852".to_string(),
        death_place: "Cuckfield".to_string(),
        ..InspectorForm::default()
    };
    let mut used = 0.0;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.0);
        name_editors(ui, &mut form);
        vital_editors(ui, &mut form);
        used = ui.min_rect().width();
    });
    output.textures_delta.clear();
    assert!(
        used <= 300.5,
        "inspector form rows overflowed narrow width: {used}"
    );
}

#[test]
fn date_editor_fits_requested_width() {
    let ctx = Context::default();
    let mut text = "12 JAN 1850".to_string();
    let mut used = 0.0;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(220.0);
        ui.scope(|ui| {
            date_edit_width(ui, &mut text, "date_width_test", 180.0);
            used = ui.min_rect().width();
        });
    });
    output.textures_delta.clear();
    assert!(used <= 180.5, "date editor overflowed: {used}");
}

#[test]
fn inspector_scroll_does_not_expand_width() {
    let ctx = Context::default();
    let mut form = InspectorForm {
        given_name: "Ada".to_string(),
        surname: "King".to_string(),
        birth: "12 JAN 1815".to_string(),
        ..InspectorForm::default()
    };
    for _ in 0..4 {
        let mut content_width = 0.0;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(340.0);
            let scroll = egui::ScrollArea::vertical()
                .auto_shrink([true, false])
                .max_width(340.0)
                .show(ui, |ui| {
                    super::card(ui, "Profile", |ui| {
                        name_editors(ui, &mut form);
                    });
                    content_width = ui.min_rect().width();
                });
            assert!(
                scroll.inner_rect.width() <= 340.5,
                "scroll area expanded to {}",
                scroll.inner_rect.width()
            );
        });
        output.textures_delta.clear();
        assert!(
            content_width <= 340.5,
            "inspector content expanded to {content_width}"
        );
    }
}

#[test]
fn header_rows_fit_narrow_inspector_width() {
    let ctx = Context::default();
    let mut used = 0.0;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.0);
        ui.scope(|ui| {
            super::card_with_action(
                ui,
                "A deliberately long inspector card title that must not widen the panel",
                |ui| {
                    let _ = ui.small_button(tr("inspector.manage_media"));
                    None
                },
                |_ui| None,
            );
            used = ui.min_rect().width();
        });
    });
    output.textures_delta.clear();
    assert!(used <= 300.5, "card header overflowed narrow width: {used}");
}

#[test]
fn long_profile_header_fits_narrow_inspector_width() {
    let ctx = Context::default();
    let person = Person::new(
        "Alexandria Wilhelmina Bartholomew",
        "Featherstonehaugh-Montgomery",
        "F",
    );
    let mut form = InspectorForm {
        birth: "12 JAN 1815".to_string(),
        death: "1852".to_string(),
        ..InspectorForm::default()
    };
    let context = InspectorContext {
        person: Some(&person),
        dates: None,
        connections: Connections::default(),
        associations: &[],
        groups: &[],
        labels: &[],
        bookmarked: true,
        facts: &[],
        notes: &[],
        privacy: None,
        root_relationship: None,
        is_root: true,
        surname_first: false,
        editor_mode: false,
        audit_mode: false,
        busy: false,
    };
    let mut used = 0.0;
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.set_width(300.0);
        ui.scope(|ui| {
            let _ = profile_card(ui, &person, &mut form, &context);
            used = ui.min_rect().width();
        });
    });
    output.textures_delta.clear();
    assert!(
        used <= 300.5,
        "profile header overflowed narrow width: {used}"
    );
}

#[test]
fn full_inspector_show_does_not_expand_width() {
    let ctx = Context::default();
    let person = Person::new("Ada", "King", "F");
    let mut form = InspectorForm {
        given_name: "Ada".to_string(),
        surname: "King".to_string(),
        birth: "12 JAN 1815".to_string(),
        birth_place: "London".to_string(),
        death: "1852".to_string(),
        ..InspectorForm::default()
    };
    let mut citations = crate::gui::citations::CitationsState::default();
    let mut names = crate::gui::names::NamesState::default();
    let mut audit = crate::gui::audit::AuditDraft::default();
    let context = InspectorContext {
        person: Some(&person),
        dates: None,
        connections: Connections::default(),
        associations: &[],
        groups: &[],
        labels: &[],
        bookmarked: false,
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
    for _ in 0..4 {
        let mut used = 0.0;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(340.0);
            ui.scope(|ui| {
                let _ = super::show(
                    ui,
                    &mut form,
                    &mut citations,
                    &mut names,
                    &mut audit,
                    &context,
                );
                used = ui.min_rect().width();
            });
        });
        output.textures_delta.clear();
        assert!(
            used <= 340.5,
            "full inspector expanded beyond panel width: {used}"
        );
    }
}
