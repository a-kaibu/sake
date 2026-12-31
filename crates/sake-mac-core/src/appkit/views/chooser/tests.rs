use proptest::prelude::*;
use proptest::sample::select;

use super::{FAMILIES, faces, style};
use crate::appkit::fonts::{Face, Family};
use crate::appkit::views::{Opening, Pressed, Screen};

fn opened() -> Screen {
    let mut screen = Screen::default();
    screen.open_chooser(Opening { window: 1, content: 2, style: 3 }, None);
    screen.show(1);
    screen
}

proptest! {
    /// 家族を選んでから書体を選ぶと、その書体。別の家族を選ぶと太字と斜体を持ち越す。
    #[test]
    fn a_family_keeps_the_traits_of_the_face(family in select(FAMILIES.to_vec()), index in 0_usize..6, next in select(FAMILIES.to_vec())) {
        let mut screen = opened();
        let chooser = screen.chooser.unwrap();
        let at = FAMILIES.iter().position(|&known| known == family).unwrap();
        let listed = faces(family);
        prop_assert_eq!(screen.press(chooser.family_item(at)), Ok(Pressed::Chose(listed[0])));
        let at_face = index.checked_rem(listed.len()).unwrap();
        let face = listed.get(at_face).copied().unwrap();
        prop_assert_eq!(screen.press(chooser.face_item(at_face)), Ok(Pressed::Chose(face)));
        let to = FAMILIES.iter().position(|&known| known == next).unwrap();
        let pressed = screen.press(chooser.family_item(to));
        if family == next {
            prop_assert_eq!(pressed, Ok(Pressed::Chose(face)));
        } else if face.family == Family::HelveticaLight {
            prop_assert_eq!(pressed, Err(crate::appkit::views::Refused::Unmeasured));
        } else {
            prop_assert_eq!(pressed, Ok(Pressed::Chose(Face { family: next, bold: face.bold, italic: face.italic })));
        }
    }

    /// アプリが決めた書体は、一覧にある家族なら選ばれ、無い家族なら前の選びのまま。
    #[test]
    fn a_set_font_is_shown_when_listed(face in select(Face::ALL.to_vec())) {
        let mut screen = opened();
        screen.follow(face);
        let mut opened_with = Screen::default();
        opened_with.open_chooser(Opening { window: 1, content: 2, style: 3 }, Some(face));
        prop_assert_eq!(opened_with.chooser.unwrap().chosen, screen.chooser.unwrap().chosen);
        let shown = screen.chooser.unwrap().chosen;
        prop_assert_eq!(shown, (!faces(face.family).is_empty()).then_some(face));
        if let Some(shown) = shown {
            prop_assert!(faces(shown.family).contains(&shown));
            prop_assert!(!style(shown).is_empty());
        }
    }
}
