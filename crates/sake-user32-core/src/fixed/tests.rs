use proptest::prelude::*;
use sake_winapi::args::Bool32;
use sake_winapi::step::Answer;

use super::*;

#[test]
fn the_fixed_answers() {
    assert_eq!(get_desktop_window((), ()), Ok(Answer::new(DESKTOP)));
    assert_eq!(disable_ghosting((), ()), Ok(Answer::new(0)));
    assert_eq!(get_double_click_time((), ()), Ok(Answer::new(500)));
    assert_eq!(get_caret_blink_time((), ()), Ok(Answer::new(530)));
    assert_eq!(get_dpi_for_system((), ()), Ok(Answer::new(96)));
}

proptest! {
    #[test]
    fn only_the_unswapped_form_is_answered(swap in any::<u32>()) {
        let answer = swap_mouse_button((), (Bool32(swap),));
        if swap == 0 {
            prop_assert_eq!(answer, Ok(Answer::new(0)));
        } else {
            prop_assert!(answer.is_err());
        }
    }
}
