use crate::gui::inspector::form::InspectorForm;
use crate::i18n::tr;

use super::can_save;
use super::cards::gender_word;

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
