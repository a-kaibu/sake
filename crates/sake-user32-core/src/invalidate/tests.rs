//! 更新の領域の性質。

use proptest::prelude::*;
use sake_geom::Point;
use sake_raster::gdi::region::Area;
use sake_winapi::args::{Bool32, Flags, Hwnd};
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;
use sake_winapi::word::{FALSE, TRUE};

use super::regions::{GetUpdateRgn, InvalidateRgn, UpdateAsk, ValidateRgn};
use super::{Screens, View, client_area, get_update_rect, invalidate_rect, redraw_window, update_sides, validate_rect};
use sake_winapi::args::Hrgn;
use sake_winapi::step::{Operation, Step};
use crate::paints::Paints;
use crate::testing::{Styled, guest_of, memory_at, no_strays, thread_of, visible_window, windows_styled};
use crate::window::Family;
use crate::windows::Windows;

const RECT: u32 = 0x0001_0000;
const WINDOW: Hwnd = Hwnd(2);

struct NoScreen;

impl Screens for NoScreen {
    fn is_screen(&self, _: Hwnd) -> bool {
        false
    }
}

fn view<'a>(windows: &'a Windows, paints: &'a mut Paints, memory: &'a mut sake_ordered::BTreeMap<u32, u8>) -> View<'a> {
    View { windows, paints, strays: no_strays(), screens: &NoScreen, thread: thread_of(1), guest: guest_of(memory) }
}

proptest! {
    /// 足した矩形はクライアントに切り詰めた範囲になり、全体を減らせば空になる。
    #[test]
    fn a_rectangle_is_clipped_to_the_client(left in -50_i32..50, top in -50_i32..50, right in -50_i32..50, bottom in -50_i32..50) {
        let windows = visible_window(WINDOW, Point { x: 40, y: 30 });
        let mut paints = Paints::default();
        paints.open(WINDOW);
        let words = [left, top, right, bottom].map(i32::cast_unsigned);
        let mut memory = memory_at(RECT, &words);
        let added = invalidate_rect(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(RECT), Bool32(0)));
        prop_assert!(added == Ok(Answer::new(TRUE)));
        let client = client_area(&windows, WINDOW).ok();
        let asked = Area { left: left.min(right).into(), top: top.min(bottom).into(), right: left.max(right).into(), bottom: top.max(bottom).into() };
        let wanted = client.map(|client| asked.intersect(client)).filter(|area| !area.is_empty());
        let told = if wanted.is_some() { TRUE } else { FALSE };
        let got = get_update_rect(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(RECT), Bool32(0)));
        prop_assert!(got == Ok(Answer::new(told)));
        let sides: Vec<u8> = update_sides(wanted).unwrap_or_default().iter().flat_map(|side| side.to_le_bytes()).collect();
        let written: Vec<u8> = (RECT..RECT + 16).filter_map(|at| memory.get(&at).copied()).collect();
        prop_assert!(written == sides);
        prop_assert!(validate_rect(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(0))) == Ok(Answer::new(TRUE)));
        prop_assert!(paints.get(WINDOW).is_some_and(|paint| paint.update.bounds().is_none()));
    }

    #[test]
    fn a_whole_client_is_invalidated(width in 1_i32..200, height in 1_i32..200) {
        let windows = visible_window(WINDOW, Point { x: width, y: height });
        let mut paints = Paints::default();
        paints.open(WINDOW);
        let mut memory = memory_at(RECT, &[]);
        let added = InvalidateRgn::start(view(&windows, &mut paints, &mut memory), (WINDOW, Hrgn(0), Bool32(0)));
        prop_assert!(matches!(added, Ok(Step::Done(answer)) if answer.value == TRUE));
        prop_assert_eq!(paints.get(WINDOW).and_then(|paint| paint.update.bounds()), client_area(&windows, WINDOW).ok());
        let cut = ValidateRgn::start(view(&windows, &mut paints, &mut memory), (WINDOW, Hrgn(0)));
        prop_assert!(matches!(cut, Ok(Step::Done(answer)) if answer.value == TRUE));
        prop_assert!(paints.get(WINDOW).is_some_and(|paint| paint.update.bounds().is_none()));
    }

    #[test]
    fn an_erase_is_sent_after_storing(erase in any::<bool>()) {
        let windows = visible_window(WINDOW, Point { x: 40, y: 30 });
        let mut paints = Paints::default();
        paints.open(WINDOW);
        let mut memory = memory_at(RECT, &[]);
        let added = InvalidateRgn::start(view(&windows, &mut paints, &mut memory), (WINDOW, Hrgn(0), Bool32(1)));
        prop_assert!(matches!(added, Ok(Step::Done(_))));
        let Ok(Step::Ask(UpdateAsk::Store { update, .. }, next)) = GetUpdateRgn::start(view(&windows, &mut paints, &mut memory), (WINDOW, Hrgn(5), Bool32(u32::from(erase)))) else { panic!("尋ねる") };
        prop_assert!(!update.is_empty());
        let after = GetUpdateRgn::resume(view(&windows, &mut paints, &mut memory), next, true);
        if erase {
            let asked = matches!(after, Ok(Step::Ask(UpdateAsk::Erase { .. }, _)));
            prop_assert!(asked);
        } else {
            let done = matches!(after, Ok(Step::Done(_)));
            prop_assert!(done);
        }
    }
}

proptest! {
    /// 通るのは、隠れたウィンドウの全体への三つの旗だけ。
    #[test]
    fn only_a_hidden_whole_window_redraws_nothing(visible in any::<bool>(), rect in prop_oneof![Just(0u32), Just(RECT)], region in 0u32..2, flags in prop_oneof![Just(0x5u32), Just(0x485), Just(0x585), any::<u32>()]) {
        let window = Styled { thread: 1, family: Family::Top, children: Vec::new(), style: 0, ex_style: 0, visible };
        let windows = windows_styled([(WINDOW, window)]);
        let (mut paints, mut memory) = (Paints::default(), sake_ordered::BTreeMap::new());
        let answered = redraw_window(view(&windows, &mut paints, &mut memory), (WINDOW, Va::new(rect), Hrgn(region), Flags(flags)));
        prop_assert_eq!(answered.is_ok(), !visible && rect == 0 && region == 0 && [0x5, 0x485, 0x585].contains(&flags));
    }
}
