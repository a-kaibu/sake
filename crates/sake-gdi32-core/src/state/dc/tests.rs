//! SaveDC と RestoreDC の積み方と、DC に選んだフォントの跡。

use proptest::prelude::*;
use sake_raster::gdi::path::Bracket;

use crate::dash::ChosenPen;
use crate::dc::{Attributes, Hgdi};
use crate::state::{ChosenFont, Dc, DcState, Made, Surface, Trace};

/// ビットマップ `bitmap` を描く先にする DC。
fn dc(bitmap: u32) -> Dc {
    Dc::new(DcState::new(Made {
        surface: Surface::Bitmap(Hgdi(bitmap)),
        brush: Hgdi(1),
        palette: Hgdi(2),
        pen: ChosenPen::new(Hgdi(3)),
        attributes: Attributes::new(Hgdi(4)),
        font: ChosenFont::new(Hgdi(5)),
        system: None,
    }))
}

proptest! {
    /// 積んだ数は 1 から増え、`level` が正なら 1 始まり、負なら末尾からの位置へ戻る。戻した位置とその上は捨て、戻す前と捨てた
    /// 状態のビットマップを返す。指すものが無ければ何も変えない。
    #[test]
    fn restore_takes_the_saved_state_and_drops_above(count in 1u32..6, level in -7i32..7) {
        let mut dc = dc(100);
        for at in 0..count {
            prop_assert_eq!(dc.save(), at.wrapping_add(1));
            dc.state_mut().draw_on(Hgdi(101u32.wrapping_add(at)));
            dc.state_mut().path = Bracket::None;
        }
        let depth = i32::try_from(count).expect("小さい数");
        let index = match level {
            1.. if level <= depth => Some(level.wrapping_sub(1)),
            ..=-1 if level >= depth.wrapping_neg() => Some(depth.wrapping_add(level)),
            _ => None,
        };
        let index = index.map(|at| u32::try_from(at).expect("位置"));
        prop_assert_eq!(dc.snapshot(level).and_then(DcState::bitmap), index.map(|at| Hgdi(100u32.wrapping_add(at))));
        let before: Vec<_> = dc.states().map(DcState::bitmap).collect();
        match (index, dc.restore(level)) {
            (Some(at), Some(dropped)) => {
                prop_assert_eq!(dc.state().bitmap(), Some(Hgdi(100u32.wrapping_add(at))));
                let above: Vec<_> = (at.wrapping_add(1)..count).map(|up| Hgdi(100u32.wrapping_add(up))).collect();
                let expected: Vec<_> = core::iter::once(Hgdi(100u32.wrapping_add(count))).chain(above).collect();
                prop_assert_eq!(dropped, expected);
                prop_assert_eq!(u32::try_from(dc.states().count()), Ok(at.wrapping_add(1)));
            }
            (None, None) => prop_assert_eq!(dc.states().map(DcState::bitmap).collect::<Vec<_>>(), before),
            (expected, found) => prop_assert!(false, "{:?} {:?}", expected, found),
        }
    }

    /// 同じフォントを選び直すと跡は残り、違うフォントはまだ使っていない。
    #[test]
    fn choosing_the_same_font_keeps_its_trace(first in 1u32..4, next in 1u32..4) {
        let mut font = ChosenFont::new(Hgdi(first));
        font.trace = Trace::Kept;
        let chosen = font.chosen(Hgdi(next));
        prop_assert_eq!(chosen.handle(), Hgdi(next));
        prop_assert_eq!(chosen.trace, if first == next { Trace::Kept } else { Trace::Fresh });
    }
}
