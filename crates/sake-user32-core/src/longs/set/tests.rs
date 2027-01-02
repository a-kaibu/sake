//! ウィンドウの値を書く関数の性質。

use proptest::prelude::*;
use sake_winapi::args::{Hwnd, Index, WindowWord, Ansi};
use sake_winapi::step::{Operation, Step};

use super::{Described, GWL_USERDATA, LongAsk, SetLong, View};
use crate::testing::{no_strays, windows_in};
use crate::window::Family;
use crate::windowwords::WindowWords;

const WINDOW: Hwnd = Hwnd(0x1001_0000);

proptest! {
    #[test]
    fn a_user_value_is_exchanged(first in any::<u32>(), second in any::<u32>()) {
        let mut windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        let mut words = WindowWords::default();
        let mut old = 0;
        for value in [first, second] {
            let args = (WINDOW, Index(GWL_USERDATA), WindowWord(value));
            let asked = SetLong::<Ansi>::start(View { windows: &mut windows, words: &mut words, strays: no_strays() }, args);
            let Ok(Step::Ask(LongAsk::Describe(hwnd), next)) = asked else { panic!("尋ねる") };
            prop_assert_eq!(hwnd, WINDOW);
            let described = Described { encoding: None, control: false, guest: true };
            let done = SetLong::<Ansi>::resume(View { windows: &mut windows, words: &mut words, strays: no_strays() }, next, described);
            let Ok(Step::Done(answer)) = done else { panic!("答える") };
            prop_assert_eq!(answer.value, old);
            old = value;
        }
    }
}
