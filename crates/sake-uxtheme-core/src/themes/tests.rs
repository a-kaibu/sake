//! テーマの有無と暗い色の性質。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_winapi::args::ValueType;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::{Themes, flush_menu_themes, get_is_immersive_color_using_high_contrast, get_theme_app_properties, is_app_themed, is_theme_active, refresh_immersive_color_policy_state, set_preferred_app_mode, should_apps_use_dark_mode};
use crate::cases::UxthemeCase;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn only_the_first_question_answers_false(more in 1..5u32) {
        let mut themes = Themes::default();
        prop_assert_eq!(is_app_themed(&mut themes, ()), Ok(Answer::fail(WinError::SUCCESS, 0)));
        for _ in 0..more {
            prop_assert_eq!(is_app_themed(&mut themes, ()), Ok(Answer::fail(WinError::SUCCESS, 1)));
        }
    }

    #[test]
    fn the_first_question_after_another_function_is_refused(properties: bool) {
        let mut themes = Themes::default();
        let answer = if properties { get_theme_app_properties(&mut themes, ()) } else { is_theme_active(&mut themes, ()) };
        prop_assert_eq!(answer, Ok(Answer::fail(WinError::SUCCESS, if properties { 3 } else { 1 })));
        prop_assert_eq!(is_app_themed(&mut themes, ()), Err(Halt::Refused(UxthemeCase::FirstAppThemedAfterOthers.into())));
    }

    #[test]
    fn setting_a_mode_returns_the_previous_one(modes in proptest::collection::vec(0..6u32, 1..8)) {
        let mut themes = Themes::default();
        let mut held = 0;
        for mode in modes {
            let answer = set_preferred_app_mode(&mut themes, (ValueType(mode),));
            if mode < 4 {
                prop_assert_eq!(answer, Ok(Answer::new(held)));
                held = mode;
            } else {
                prop_assert_eq!(answer, Err(Halt::Refused(UxthemeCase::UnmeasuredAppMode.into())));
            }
            prop_assert_eq!(should_apps_use_dark_mode(&mut themes, ()), Ok(Answer::new(u32::from(held == 2))));
        }
    }

    #[test]
    fn initializing_makes_the_first_question_true(refresh: bool, cache in 0..2u32) {
        let mut themes = Themes::default();
        prop_assert_eq!(flush_menu_themes((), ()), Ok(Answer::new(0)));
        let answer = if refresh {
            refresh_immersive_color_policy_state(&mut themes, ())
        } else {
            get_is_immersive_color_using_high_contrast(&mut themes, (ValueType(cache),))
        };
        prop_assert_eq!(answer, Ok(Answer::new(0)));
        prop_assert_eq!(is_app_themed(&mut themes, ()), Ok(Answer::fail(WinError::SUCCESS, 1)));
    }
}
