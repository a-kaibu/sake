//! クラスの値の性質。

use proptest::prelude::*;
use sake_geom::Point;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hwnd, Index, Number};
use sake_winapi::error::WinError;
use sake_winapi::step::Answer;

use super::set::SetClassLong;
use super::{Field, store, value, View, get_class_long_a, get_class_word, set_class_word};
use sake_winapi::args::WindowWord;
use sake_winapi::step::{Operation, Step};
use crate::classes::{Class, ClassExtra, ClassIcons, Usage};
use crate::testing::{no_strays, visible_window};
use crate::windows::Windows;
use sake_kernel32_core::encoding::Encoding;

const WINDOW: Hwnd = Hwnd(2);
/// `visible_window` のクラスのアトム。
const ATOM: u16 = 0xC001;

fn class(style: u32) -> Class {
    Class { encoding: Encoding::Ansi, key: Box::default(), name: Vec::new(), atom: ATOM, instance: 0x40_0000, proc_addr: 1, style, window_extra: 0, icons: ClassIcons::NONE, background: 0, cursor: 0, menu_name: None, windows: Usage::default() }
}

fn view<'a>(windows: &'a Windows, classes: &'a mut BTreeMap<u16, Class>, extras: &'a mut BTreeMap<u16, ClassExtra>) -> View<'a> {
    View { windows, classes, extras, strays: no_strays(), arrow: 1 }
}

proptest! {
    /// 様式は読んだまま、アトムの番号はアトム、収まらない位置は失敗。
    #[test]
    fn a_class_long_follows_its_field(style: u32) {
        let windows = visible_window(WINDOW, Point { x: 10, y: 10 });
        let mut classes = BTreeMap::new();
        classes.insert(ATOM, class(style));
        let mut extras = BTreeMap::new();
        let read = |index: i32, classes: &mut _, extras: &mut _| get_class_long_a(view(&windows, classes, extras), (WINDOW, Index(index.cast_unsigned())));
        prop_assert!(read(-26, &mut classes, &mut extras) == Ok(Answer::new(style)));
        prop_assert!(read(-32, &mut classes, &mut extras) == Ok(Answer::new(u32::from(ATOM))));
        prop_assert!(read(0, &mut classes, &mut extras) == Ok(Answer::fail(WinError::INVALID_INDEX, 0)));
    }

    /// 語を書けば前の語が返り、次に読めば書いた語になる。
    #[test]
    fn a_class_word_is_exchanged(word: u16, offset in 0_u32..6) {
        let windows = visible_window(WINDOW, Point { x: 10, y: 10 });
        let mut classes = BTreeMap::new();
        classes.insert(ATOM, class(0));
        let mut extras = BTreeMap::new();
        extras.insert(ATOM, ClassExtra::zeroed(8));
        let at = (WINDOW, Index(offset));
        let first = set_class_word(view(&windows, &mut classes, &mut extras), (WINDOW, Index(offset), Number(u32::from(word))));
        prop_assert!(first == Ok(Answer::new(0)));
        prop_assert!(get_class_word(view(&windows, &mut classes, &mut extras), at) == Ok(Answer::new(u32::from(word))));
    }

    /// 替えた値は読めばそのまま返る。
    #[test]
    fn a_stored_value_is_read_back(new: u32) {
        for field in [Field::Background, Field::Cursor, Field::Module, Field::Proc] {
            let mut class = class(0);
            prop_assert!(store(&mut class, (field, new)).is_ok());
            if class.instance != 0 {
                prop_assert!(value(&class, None, Encoding::Ansi, field) == Ok(Ok(new)));
            }
        }
    }

    /// 書けば前の値が返り、次に読めば書いた値になる。
    #[test]
    fn a_set_class_long_returns_the_previous_value(old: u32, new: u32) {
        let windows = visible_window(WINDOW, Point { x: 10, y: 10 });
        let mut classes = BTreeMap::new();
        let mut before = class(0);
        before.background = old;
        classes.insert(ATOM, before);
        let mut extras = BTreeMap::new();
        let index = Index((-10_i32).cast_unsigned());
        let set = SetClassLong::<false>::start(view(&windows, &mut classes, &mut extras), (WINDOW, index, WindowWord(new)));
        let returned = matches!(set, Ok(Step::Done(answer)) if answer == Answer::new(old));
        prop_assert!(returned);
        prop_assert!(get_class_long_a(view(&windows, &mut classes, &mut extras), (WINDOW, index)) == Ok(Answer::new(new)));
    }
}
