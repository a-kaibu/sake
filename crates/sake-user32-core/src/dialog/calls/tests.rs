//! ダイアログの項目を探す規則と、数の文字列の性質の試験。

use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_geom::Rect;
use sake_host::screen::Screen;
use sake_text::Wide;
use sake_winapi::args::{Hwnd, Number};

use super::{child_by_id, first_item, number_text};
use crate::dialog::number::number;
use crate::testing::thread_of;
use crate::window::{Family, Life, NewWindow};
use crate::windows::Windows;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 並びを一つずつ見た、番号の当たる最初の子。
    #[test]
    fn the_first_child_with_the_number_is_found(families in proptest::collection::vec((0_u32..3, 0_u32..3), 0..8), parent in 0_u32..3, id in 0_u32..3) {
        let children: Vec<(Hwnd, Family)> = families.iter().zip(10..).map(|(&(of, number), hwnd)| (Hwnd(hwnd), Family::Child { parent: Hwnd(of), id: number })).collect();
        let expected = families.iter().position(|&entry| entry == (parent, id)).and_then(|at| children.get(at)).map(|(child, _)| *child);
        prop_assert_eq!(first_item(&children, Hwnd(parent), id), expected);
    }

    /// 書いた文字列は 0 で終わり、読むと同じ値になる。
    #[test]
    fn a_written_number_is_decimal_text(value: u32, signed: bool) {
        let text = number_text(value, Number(u32::from(signed)));
        prop_assert_eq!(text.last(), Some(&0));
        let expected = if signed && value == 0x8000_0000 { (0, true) } else { (value, true) };
        prop_assert_eq!(number(&text, signed), expected);
    }
}

/// 子の並びが `children` で家族が `family` のウィンドウ。
fn window(family: Family, children: Vec<Hwnd>) -> NewWindow {
    let at = Rect { left: 0, top: 0, right: 1, bottom: 1 };
    NewWindow { atom: 0xC001, thread: thread_of(1), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: false, text: Wide::default(), life: Life::Alive, family, children }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 表の子の並びを順に見た、番号の当たる最初の子。無い親には子が無い。
    #[test]
    fn a_child_is_looked_up_in_the_parents_order(ids in proptest::collection::vec(0_u32..3, 0..6), id in 0_u32..3) {
        let parent = Hwnd(2);
        let hwnds: Vec<Hwnd> = (0..ids.len()).zip(10..).map(|(_, hwnd)| Hwnd(hwnd)).collect();
        let mut windows = Windows::default();
        let mut surfaces = WindowSurfaces::new(Screen::Xga);
        windows.open(&mut surfaces, parent, window(Family::Top, hwnds.clone()));
        for (&hwnd, &number) in hwnds.iter().zip(&ids) {
            windows.open(&mut surfaces, hwnd, window(Family::Child { parent, id: number }, Vec::new()));
        }
        let expected = ids.iter().position(|&number| number == id).and_then(|at| hwnds.get(at)).copied();
        prop_assert_eq!(child_by_id(&windows, parent, id), expected);
        prop_assert_eq!(child_by_id(&windows, Hwnd(4), id), None);
    }
}
