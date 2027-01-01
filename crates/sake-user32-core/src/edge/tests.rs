use proptest::prelude::*;

use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Hdc};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{ADJUST, DrawEdge, Drawing, FLAT, MIDDLE, MONO, SOFT, diagonal, edge};
use crate::testing::guest_of;

proptest! {
    #[test]
    fn a_valid_edge_keeps_its_paint_inside_the_rect(
        left in -100i32..100, top in -100i32..100, width in 4i32..100, height in 4i32..100,
        shape in 0u8..16, sides in 0u32..16, style in prop::sample::select(vec![0, SOFT, FLAT, MONO]), middle in prop::bool::ANY,
    ) {
        let rect = [left, top, left.saturating_add(width), top.saturating_add(height)];
        let flags = sides | style | ADJUST | if middle { MIDDLE } else { 0 };
        let done = edge(rect, shape, flags);
        let [l, t, r, b] = rect;
        for ([fill_left, fill_top, fill_right, fill_bottom], _) in &done.fills {
            prop_assert!(*fill_left >= l && *fill_top >= t && *fill_right <= r && *fill_bottom <= b);
        }
        let [new_left, new_top, new_right, new_bottom] = done.rect;
        prop_assert!(new_left >= rect[0] && new_top >= rect[1] && new_right <= rect[2] && new_bottom <= rect[3]);
    }
}

proptest! {
    #[test]
    fn a_diagonal_edge_paints_inside_the_rect(
        left in -100i32..100, top in -100i32..100, width in -2i32..90, height in -2i32..90,
        shape in 0u8..16, sides in 0u32..16, style in prop::sample::select(vec![0, SOFT, FLAT, MONO]), middle in prop::bool::ANY,
    ) {
        let rect = [left, top, left.saturating_add(width), top.saturating_add(height)];
        let flags = sides | style | if middle { MIDDLE } else { 0 };
        let done = diagonal(rect, shape & 0b11, flags, true).expect("画面より短い");
        let [l, t, r, b] = rect;
        for ([fill_left, fill_top, fill_right, fill_bottom], _) in &done.fills {
            prop_assert!(*fill_left >= l && *fill_top >= t && *fill_right <= r && *fill_bottom <= b);
        }
        prop_assert!(done.fills.is_empty() || (width > 0 && height > 0));
    }
}

proptest! {
    /// BF_ADJUST のときだけ塗った後に残りの矩形を書き、測っていない旗は読む前に扱わない。
    #[test]
    fn the_edge_writes_the_rest_only_when_adjusting(left in -100_i32..100, top in -100_i32..100, shape in 0_u32..16, adjust in any::<bool>(), extra in prop_oneof![Just(0_u32), Just(0x20_u32)]) {
        let rect = [left, top, left.saturating_add(20), top.saturating_add(20)];
        let mut memory: BTreeMap<u32, u8> = (0x1000..).zip(rect.iter().flat_map(|side| side.to_le_bytes())).collect();
        let flags = 0x000F | extra | if adjust { super::ADJUST } else { 0 };
        let drawing = Drawing { guest: guest_of(&mut memory) };
        let started = DrawEdge::start(drawing, (Hdc(1), Va::new(0x1000), Flags(shape), Flags(flags)));
        if extra != 0 {
            prop_assert!(matches!(started, Err(Halt::Refused(_))));
            return Ok(());
        }
        let Ok(Step::Ask(asked, rest)) = started else { return Err(TestCaseError::fail("塗らない")) };
        prop_assert_eq!(asked.dc, 1);
        prop_assert_eq!(rest.adjust, adjust.then_some(0x1000));
        let wanted = rest.rect;
        let drawing = Drawing { guest: guest_of(&mut memory) };
        let finished = DrawEdge::resume(drawing, rest, ());
        prop_assert!(matches!(finished, Ok(Step::Done(_))));
        let written: Vec<u8> = (0x1000..0x1010).filter_map(|at| memory.get(&at).copied()).collect();
        let expected: Vec<u8> = if adjust { wanted } else { rect }.iter().flat_map(|side| side.to_le_bytes()).collect();
        prop_assert_eq!(written, expected);
    }
}
