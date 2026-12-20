use crate::db::Person;
use crate::gui::inspector::form::InspectorForm;
use crate::i18n::tr;
use egui::{Context, RawInput};

use super::super::connections::{Connections, FamilyLink, Relative};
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

#[test]
fn populated_inspector_inside_panel_keeps_default_width() {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
    let person = Person::new("Evdokia", "Borisova", "F");
    let mut form = InspectorForm {
        given_name: "Evdokia".to_string(),
        surname: "Borisova".to_string(),
        birth: "ABT 1900".to_string(),
        death: "ABT Sep 1976".to_string(),
        ..InspectorForm::default()
    };
    let connections = Connections {
        parents: vec![Relative {
            id: "parent".to_string(),
            label: "Ivan Petrovich Borisov".to_string(),
            marriage: None,
            family_id: None,
            pedigree: None,
        }],
        spouses: vec![Relative {
            id: "spouse".to_string(),
            label: "Petr Borisov".to_string(),
            marriage: Some(crate::db::MarriageInfo {
                event_id: Some("marriage-event".to_string()),
                date: Some("1920".to_string()),
                place: Some("Moscow".to_string()),
            }),
            family_id: Some("family-1".to_string()),
            pedigree: None,
        }],
        children: vec![Relative {
            id: "child".to_string(),
            label: "Anna Borisova".to_string(),
            marriage: None,
            family_id: Some("family-1".to_string()),
            pedigree: Some(crate::db::Pedigree::Birth),
        }],
        families: vec![FamilyLink {
            id: "family-1".to_string(),
            label: "Petr Borisov & Evdokia Borisova".to_string(),
        }],
        ..Connections::default()
    };
    let notes = vec![crate::db::notes::Note {
        id: "note-1".to_string(),
        body: "Long family note with a very long unbroken token: https://example.org/a/very/long/url/that/does/not/break/naturally".to_string(),
        created_at: String::new(),
        updated_at: String::new(),
    }];
    let mut names = crate::gui::names::NamesState {
        person_id: Some(person.id.clone()),
        names: vec![crate::db::names::AlternateName {
            id: "alt-1".to_string(),
            person_id: person.id.clone(),
            name_type: "married".to_string(),
            prefix: String::new(),
            given_name: "Evdokia".to_string(),
            middle_name: String::new(),
            surname: "Borisova-Petrova".to_string(),
            suffix: String::new(),
            nickname: String::new(),
            sort_order: 0,
        }],
        editing: true,
        error: None,
        loaded: true,
        ..crate::gui::names::NamesState::default()
    };
    let mut citations = crate::gui::citations::CitationsState {
        person_id: Some(person.id.clone()),
        citations: vec![crate::gui::citations::CitationDraft {
            id: "citation-1".to_string(),
            source_title:
                "A very long citation source title that must not widen the inspector panel"
                    .to_string(),
            uses: vec![crate::gui::citations::CitationUse {
                event_id: "event-1".to_string(),
                event_type: "BIRTH".to_string(),
                event_date: Some("1900".to_string()),
            }],
            usage: 2,
            page: "12".to_string(),
            date: "1900".to_string(),
            quality_source: None,
            quality_information: None,
            quality_evidence: None,
            quality_certainty: None,
        }],
        sources: vec![crate::db::sources::SourceSummary {
            id: "source-1".to_string(),
            title: "A very long source title for the citation picker".to_string(),
            template_key: None,
            citation_count: 1,
        }],
        targets: vec![crate::db::citations::CitationTarget {
            key: "BIRTH".to_string(),
            label: "Birth".to_string(),
            event_type: "BIRTH".to_string(),
            event_id: Some("event-1".to_string()),
        }],
        add_target: "BIRTH".to_string(),
        add_source: Some("source-1".to_string()),
        add_page: "12".to_string(),
        add_date: "1900".to_string(),
        choices: Vec::new(),
        choices_source: Some("source-1".to_string()),
        pending_delete: None,
        error: None,
        dirty: false,
        loaded: true,
    };
    let dates = crate::db::people::VitalDates {
        birth: Some("ABT 1900".to_string()),
        birth_place: Some("Moscow".to_string()),
        birth_event_id: Some("birth-event".to_string()),
        birth_events: 1,
        death: Some("ABT Sep 1976".to_string()),
        death_place: Some("Leningrad".to_string()),
        death_event_id: Some("death-event".to_string()),
        death_events: 1,
    };
    let associations = vec![crate::db::associations::AssociationRecord {
        id: "association-1".to_string(),
        person_id: person.id.clone(),
        associate_id: "associate-1".to_string(),
        associate_name: "A Very Long Associate Name That Should Truncate".to_string(),
        relationship: "Godparent of a very long description".to_string(),
    }];
    let groups = vec![crate::db::groups::GroupSummary {
        id: "group-1".to_string(),
        name: "A very long group name that should truncate inside the inspector".to_string(),
        description: None,
        rule: None,
        color: Some(0x336699),
        member_count: 2,
    }];
    let labels = vec![crate::db::labels::LabelSummary {
        id: "label-1".to_string(),
        name: "A very long label name that should truncate inside the inspector".to_string(),
        color: 0x336699,
        member_count: 2,
    }];
    let facts = vec![crate::db::facts::PersonFact {
        event_id: "fact-event".to_string(),
        event_type: "RESI".to_string(),
        label: "Residence".to_string(),
        date: Some("1920".to_string()),
        place: Some(
            "A very long residence place that should wrap instead of widening the panel"
                .to_string(),
        ),
        value: Some("A long fact value with several words to wrap".to_string()),
        temple: None,
        lds_status: None,
        role: None,
        principal: None,
        principal_id: None,
        participants: vec![crate::db::participants::EventParticipant {
            person_id: "participant-1".to_string(),
            person_name: "A Very Long Witness Name That Should Wrap".to_string(),
            role_key: "witness".to_string(),
            role_label: "Witness".to_string(),
            sort_order: 0,
        }],
    }];
    let privacy = crate::db::privacy::PersonPrivacy {
        private: false,
        living_override: None,
        auto_living: false,
        effective_living: false,
        events: vec![crate::db::privacy::EventPrivacy {
            event_id: "privacy-event".to_string(),
            event_type: "BIRTH".to_string(),
            label: "Birth".to_string(),
            date: Some("1900".to_string()),
            private: false,
            family_event: true,
        }],
    };
    let mut audit = crate::gui::audit::AuditDraft::default();
    let mut context = InspectorContext {
        person: Some(&person),
        dates: Some(&dates),
        connections,
        associations: &associations,
        groups: &groups,
        labels: &labels,
        bookmarked: true,
        facts: &facts,
        notes: &notes,
        privacy: Some(&privacy),
        root_relationship: None,
        is_root: false,
        surname_first: false,
        editor_mode: false,
        audit_mode: false,
        busy: false,
    };
    for locale in ["en", "de", "es", "fr", "it", "ru", "zh-Hans"] {
        crate::i18n::with_language(locale, || {
            for audit_mode in [false, true] {
                context.audit_mode = audit_mode;
                for panel_width in [300.0_f32, 340.0] {
                    let ctx = Context::default();
                    let expected_left = screen.max.x - panel_width;
                    for _ in 0..4 {
                        let mut inspector_rect = egui::Rect::NOTHING;
                        let mut central_rect = egui::Rect::NOTHING;
                        let mut output = ctx.run_ui(
                            RawInput {
                                screen_rect: Some(screen),
                                ..RawInput::default()
                            },
                            |ui| {
                                let max_inspector_width =
                                    (ui.available_width() * 0.5).clamp(300.0, 600.0);
                                let inspector = egui::Panel::right("person_inspector_test")
                                    .min_size(300.0)
                                    .default_size(panel_width)
                                    .max_size(max_inspector_width)
                                    .show(ui, |ui| {
                                        let _ = super::show(
                                            ui,
                                            &mut form,
                                            &mut citations,
                                            &mut names,
                                            &mut audit,
                                            &context,
                                        );
                                    });
                                inspector_rect = inspector.response.rect;
                                let central = egui::CentralPanel::default().show(ui, |_ui| {});
                                central_rect = central.response.rect;
                            },
                        );
                        output.textures_delta.clear();
                        assert!(
                            inspector_rect.width() <= panel_width + 0.5,
                            "inspector panel at {panel_width} grew to {}",
                            inspector_rect.width()
                        );
                        assert!(
                            inspector_rect.min.x >= expected_left - 0.5,
                            "inspector panel at {panel_width} shifted right to {} (expected {expected_left})",
                            inspector_rect.min.x
                        );
                        assert!(
                            central_rect.max.x <= expected_left + 0.5,
                            "central panel overlapped inspector at {panel_width} ({locale}, audit={audit_mode}): central right {} vs inspector left {expected_left}",
                            central_rect.max.x
                        );
                    }
                }
            }
        });
    }
}
