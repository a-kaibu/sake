//! 窓のシート。

use proptest::prelude::*;

use super::{Alert, Answer, Attaching};
use crate::appkit::views::{Child, Kind, Look, Opening, Pressed, Refused, Screen, Toggle, Wiring};

fn push() -> Kind {
    Kind::Button { title: Vec::new(), wiring: Wiring::default(), bezel: 0, toggle: Toggle::Two(false), look: Look::Push }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_sheet_blocks_the_window_under_it(count in 1_u64..5) {
        let mut screen = Screen::default();
        screen.open(Opening { window: 1, content: 2, style: 0 });
        screen.place(3, push());
        let added = screen.add(Child { parent: 2, child: 3 });
        prop_assert!(added);
        let buttons: Vec<u64> = (0..count).map(|at| at.saturating_add(10)).collect();
        for &button in &buttons {
            screen.place(button, push());
        }
        let alert = Alert { buttons: buttons.clone(), ..Alert::default() };
        let answers = alert.answers();
        let expected: Vec<Answer> = buttons.iter().zip(1000_u64..).map(|(&button, code)| Answer { button, code }).collect();
        prop_assert_eq!(&answers, &expected);
        let attaching = Attaching { window: 1, content: 4, texts: vec![(5, Vec::new())], answers: answers.clone(), handler: 0 };
        let missing = screen.attach(Attaching { window: 7, ..attaching.clone() });
        let first = screen.attach(attaching.clone());
        let again = screen.attach(attaching);
        prop_assert!(!missing && first && !again);
        let behind = screen.views.get(&3).unwrap().serial;
        prop_assert_eq!(screen.press(behind), Err(Refused::BehindSheet));
        for &Answer { button, code } in &answers {
            let serial = screen.views.get(&button).unwrap().serial;
            prop_assert_eq!(screen.answering(button), Some((1, code)));
            prop_assert_eq!(screen.answering(3), None);
            prop_assert_eq!(screen.press(serial), Ok(Pressed::Answer { window: 1, code }));
        }
        let removed = screen.dismiss(1).map(|(_, removed)| removed.len());
        prop_assert_eq!(removed, Some(buttons.len().saturating_add(2)));
        prop_assert!(buttons.iter().all(|button| !screen.views.contains_key(button)));
        let pressed = screen.press(behind);
        prop_assert!(pressed.is_ok());
        prop_assert!(screen.dismiss(1).is_none());
    }
}
