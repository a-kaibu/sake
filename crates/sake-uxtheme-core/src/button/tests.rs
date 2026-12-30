//! テーマのハンドルの開閉を、クラスごとの回数だけの素朴な数え方と比べる性質。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_raster::gdi::region::Area;
use sake_winapi::args::{FromArg as _, Htheme, Hwnd, TextIn};
use sake_winapi::guest::Guest;

use super::{BUTTON, Buttons, Open, PROGRESS, close_theme_data, open_theme_data, square};
use crate::themes::Themes;

/// 名前を置く番地。
const NAME: u32 = 0x1000;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どの順で開け閉めしても、閉じられるのは開いた回数だけで、他のクラスの回数は変わらない。
    #[test]
    fn themes_close_as_often_as_they_opened(calls in prop::collection::vec((0..3usize, any::<bool>()), 0..40)) {
        const NAMES: [(&str, u32); 2] = [("Button", BUTTON), ("Progress", PROGRESS)];
        let mut memory = BTreeMap::new();
        let (mut themes, mut open, mut counts) = (Themes::default(), Open::default(), [0u32; 2]);
        for (class, opens) in calls {
            macro_rules! view {
                () => {
                    Buttons { guest: Guest::sole(&mut memory), themes: &mut themes, open: &mut open }
                };
            }
            let Some((name, handle)) = NAMES.get(class).copied() else {
                prop_assert!(close_theme_data(view!(), (Htheme(0x7777),)).is_err());
                continue;
            };
            let count = counts.get_mut(class).expect("二つのクラス");
            if opens {
                memory.extend((NAME..).zip(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes)));
                let answer = open_theme_data(view!(), (Hwnd(0), TextIn::from_arg(NAME))).expect("知るクラス");
                prop_assert_eq!(answer.value, handle);
                *count = count.saturating_add(1);
            } else {
                prop_assert_eq!(close_theme_data(view!(), (Htheme(handle),)).is_ok(), *count > 0);
                *count = count.saturating_sub(1);
            }
        }
    }

    /// 13 × 13 の長方形だけが、ボタンの絵を描ける。
    #[test]
    fn only_thirteen_pixel_squares_take_a_button(left in -100i64..100, top in -100i64..100, width in 0i64..30, height in 0i64..30) {
        let area = Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) };
        prop_assert_eq!(square(area), (width, height) == (13, 13));
    }
}
