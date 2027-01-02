use sake_winapi::word::Word;
use proptest::prelude::*;

use super::{Answer, Asked, AttributeFields, Duplicate, Kind, KindNumber, Label, Level, LevelNumber, Question, Rights, ThreadRights, Token, Worn};

/// どれかの水準。
fn level() -> impl Strategy<Value = Level> {
    (0u32..4).prop_map(|number| Level::from_number(number).unwrap())
}

/// どれかのトークン。
fn token() -> impl Strategy<Value = Token> {
    let kind = prop_oneof![Just(Kind::Primary), level().prop_map(Kind::Impersonation)];
    (any::<u32>(), kind).prop_map(|(asked, kind)| Token { rights: Rights::granted(asked), kind })
}

proptest! {
    #[test]
    fn a_level_comes_back_from_its_number(level in level()) {
        prop_assert_eq!(Level::from_number(level.number()), Some(level));
        prop_assert_eq!(Worn::at(level).map(Worn::level), (level >= Level::Impersonation).then_some(level));
    }

    #[test]
    fn granted_rights_are_already_mapped(asked in any::<u32>(), source in any::<u32>()) {
        let rights = Rights::granted(asked);
        prop_assert_eq!(Asked(rights.bits()).over(rights), rights);
        let source = Rights::granted(source);
        prop_assert_eq!(Asked(asked).over(source), if asked == 0 { source } else { rights });
        prop_assert_eq!(rights.query(), asked & 0x9200_0008 != 0);
        prop_assert_eq!(rights.duplicate(), asked & 0x9200_0002 != 0);
        prop_assert_eq!(rights.adjust_privileges(), asked & 0x5200_0020 != 0);
    }

    #[test]
    fn a_copy_of_a_copy_never_climbs(source in token(), first in 0u32..4, second in 0u32..4) {
        let ask = |number| Duplicate::requested(LevelNumber(number), KindNumber::IMPERSONATION).unwrap();
        if let Ok(Kind::Impersonation(made)) = ask(first).of(source) {
            let again = ask(second).of(Token { rights: source.rights, kind: Kind::Impersonation(made) });
            prop_assert_eq!(again.is_ok(), second <= made.number());
        }
    }

    #[test]
    fn a_thread_token_needs_an_impersonation_and_a_right(asked in any::<u32>(), worn in prop_oneof![Just(None), Just(Some(Worn::Impersonation)), Just(Some(Worn::Delegation))], rights in any::<u32>()) {
        let opened = Asked(asked).open(worn);
        prop_assert_eq!(opened.is_ok(), worn.is_some() && asked != 0);
        if let Ok(token) = opened {
            prop_assert_eq!(Some(token.kind), worn.map(|worn| Kind::Impersonation(worn.level())));
        }
        prop_assert_eq!(ThreadRights(rights).opens_token(), rights & 0x840 != 0);
    }

    #[test]
    fn a_short_buffer_gets_no_value(token in token(), class in prop_oneof![Just(8u32), Just(9), Just(18), Just(20), Just(25), any::<u32>()], length in 0u32..32, elevated in any::<bool>(), word in prop::sample::select(&Word::EACH)) {
        match token.answer(Question { class, length, elevated, word }) {
            Some(Answer::Value(_)) => prop_assert!(length >= 4),
            Some(Answer::Label(_)) => prop_assert!(length >= Label::len(word)),
            Some(Answer::Short(needed)) => prop_assert!(length < needed),
            Some(Answer::Denied) => prop_assert!(!token.rights.query()),
            Some(Answer::NotImpersonation) => prop_assert_eq!(token.kind, Kind::Primary),
            None => prop_assert!(![8, 9, 18, 20, 25].contains(&class)),
        }
    }

    #[test]
    fn a_label_points_eight_bytes_into_its_buffer(buffer in any::<u32>(), level in any::<u32>()) {
        let [sid, _, _, _, part] = Label { buffer, level }.words();
        prop_assert_eq!((sid, part), (buffer.wrapping_add(8), level));
    }

    #[test]
    fn a_wide_label_keeps_the_sid_after_an_eight_byte_pointer(buffer in any::<u32>(), level in any::<u32>()) {
        let label = Label { buffer, level };
        let [_, attributes, head, authority, part] = label.words();
        prop_assert_eq!(label.places(Word::Narrow), vec![(buffer, label.words().to_vec())]);
        prop_assert_eq!(label.places(Word::Wide), vec![(buffer, vec![buffer.wrapping_add(16), 0, attributes]), (buffer.wrapping_add(16), vec![head, authority, part])]);
        prop_assert_eq!((Label::len(Word::Narrow), Label::len(Word::Wide)), (20, 28));
    }

    #[test]
    fn attribute_fields_follow_the_pointer_width(at in any::<u32>(), word in prop::sample::select(&Word::EACH)) {
        let fields = AttributeFields::of(at, word);
        let word = word.size();
        prop_assert_eq!(fields.descriptor.wrapping_sub(at), word);
        prop_assert_eq!(fields.inherit.wrapping_sub(fields.descriptor), word);
    }
}
