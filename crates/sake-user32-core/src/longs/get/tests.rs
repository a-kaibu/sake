//! ウィンドウの値を読む関数の性質。

use kome::ThreadId;
use proptest::prelude::*;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{Hwnd, Index};
use sake_winapi::step::{Operation, Step};

use super::{Facts, GWL_EXSTYLE, GWL_STYLE, GWL_USERDATA, GetLong, View};
use crate::testing::{no_strays, thread_of, windows_in};
use crate::window::Family;
use crate::windowmenu::WindowMenus;
use crate::windows::Windows;
use crate::windowstate::ImeThreads;
use crate::windowwords::WindowWords;

struct Plain;

impl Facts for Plain {
    fn encoding(&self, _: Hwnd) -> Option<Encoding> {
        Some(Encoding::Ansi)
    }
    fn control(&self, _: Hwnd) -> bool {
        false
    }
    fn own_edit(&self, _: Hwnd) -> bool {
        false
    }
}

impl ImeThreads for Plain {
    fn ime_thread(&self, _: Hwnd) -> Option<ThreadId> {
        None
    }
    fn default_ime(&self, _: ThreadId) -> Option<Hwnd> {
        None
    }
}

const WINDOW: Hwnd = Hwnd(0x1001_0000);
const DESKTOP: Hwnd = Hwnd(0x0001_0010);

fn view<'a>(windows: &'a Windows, words: &'a WindowWords, menus: &'a WindowMenus) -> View<'a> {
    View { windows, words, menus, facts: &Plain, strays: no_strays(), ime: &Plain, thread: thread_of(1), desktop: DESKTOP }
}

proptest! {
    #[test]
    fn a_long_reads_its_field(style in any::<u32>(), ex_style in any::<u32>(), data in any::<u64>()) {
        let mut windows = windows_in([(WINDOW, 1, Family::Top, Vec::new())]);
        if let Some(window) = windows.get_mut(WINDOW) {
            window.style = style;
            window.ex_style = ex_style;
        }
        let mut words = WindowWords::default();
        words.set_user_data(WINDOW, data);
        let held = words.user_data(WINDOW);
        let menus = WindowMenus::default();
        for (index, expected) in [(GWL_STYLE, u64::from(style)), (GWL_EXSTYLE, u64::from(ex_style)), (GWL_USERDATA, held)] {
            let step = GetLong::<false, true>::start(view(&windows, &words, &menus), (WINDOW, Index(index)));
            let Ok(Step::Done(answer)) = step else { panic!("答える") };
            prop_assert_eq!(u64::from(answer.value) | (u64::from(answer.upper.unwrap_or_default()) << 32), expected);
        }
    }
}
