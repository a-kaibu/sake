//! メッセージの引数の Kani の証明。

use super::{Popups, Refused, Shape, Submenu, Thin, narrow, pack, shape, widen};
use crate::layout::halves;
use crate::names::Names;

/// 番号をそのまま使う対応。
struct Same;

impl Names for Same {
    fn narrow(&mut self, value: u32) -> Option<u16> {
        u16::try_from(value).ok()
    }

    fn wide(&self, value: u16) -> u32 {
        u32::from(value)
    }
}

impl Popups for Same {
    fn popup(&self, at: Submenu) -> Option<u32> {
        Some(u32::from(at.position))
    }

    fn position(&self, popup: u32) -> Option<u16> {
        Some(halves(popup).0)
    }
}

/// どの 16 ビットの引数も、32 ビットにできるなら、戻すと変わらない。変わるのは、lParam がハンドルだけのときの使わない上位の語だけである。
#[kani::proof]
#[kani::unwind(1)]
fn narrow_arguments_survive_both_ways() {
    let thin = Thin { message: kani::any(), word: kani::any(), long: kani::any() };
    let (lower, upper) = halves(thin.long);
    assert!(pack(lower, upper) == thin.long);
    match widen(&Same, thin) {
        Ok(wide) => {
            let alone = shape(wide.head()) == Some(Shape::LongHandle);
            let long = if alone { thin.long % 0x1_0000 } else { thin.long };
            assert!(narrow(&mut Same, wide) == Ok(Thin { long, ..thin }));
        }
        Err(refused) => assert!(refused == Refused::Unlisted && thin.message < 0x400),
    }
}
