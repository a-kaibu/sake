//! `GL_VERTEX_PROGRAM_TWO_SIDE` が描画に効いているか。互換パックは、入り切りを変えただけでは頂点の色の選び方を作り直さず、
//! `glFrontFace` か `glShadeModel` を変えた後の描画で作り直す (guest/gl2backcolor.golden)。

use sake_save::Save;

use crate::enable::Cap;
use crate::names::{Shade, Winding};
use crate::state::Groups;

/// 描くときの、両面の色の選び方に関わる状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Setting {
    /// `GL_VERTEX_PROGRAM_TWO_SIDE` が入っている。
    pub(crate) two: bool,
    /// 表の向き。
    pub(crate) front: Winding,
    /// 陰の描き方。
    pub(crate) shade: Shade,
}

impl Setting {
    /// 状態 `groups` の今の値。
    pub(crate) const fn of(groups: &Groups) -> Setting {
        Setting { two: groups.enables.has(Cap::VertexProgramTwoSide), front: groups.polygon.front, shade: groups.shade }
    }
}

/// 最後の描画で効いていた両面の色の入り切り。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct Latch {
    /// 最後の描画の状態と、効いていた入り切り。効いていた値が分からなければ `None`。
    held: Option<(Setting, Option<bool>)>,
}

impl Latch {
    /// 状態 `now` で描くときに効く入り切り。入り切りだけを変えた後は分からないので `None`。
    ///
    /// # 契約
    /// - 後: 初めの描画と、表の向きか陰の描き方が変わった描画では今の値 @test(toggles_take_effect_after_the_rasterizer_changes)
    pub(crate) fn settled(self, now: Setting) -> Option<bool> {
        match self.held {
            Some((then, two)) if then.front == now.front && then.shade == now.shade => two.filter(|&two| two == now.two),
            Some(_) | None => Some(now.two),
        }
    }

    /// 状態 `now` で描いた。
    ///
    /// # 契約
    /// - 後: 次の [`Latch::settled`] は、この描画で効いた値を元にする @test(toggles_take_effect_after_the_rasterizer_changes)
    pub(crate) fn drawn(&mut self, now: Setting) {
        self.held = Some((now, self.settled(now)));
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Latch, Setting};
    use crate::names::{Shade, Winding};

    proptest! {
        /// 効く値は今の入り切りか、分からないかのどちらか。表の向きを変えた描画の後は今の値。
        #[test]
        fn toggles_take_effect_after_the_rasterizer_changes(steps in proptest::collection::vec((any::<bool>(), any::<bool>()), 1..12)) {
            let mut latch = Latch::default();
            let mut clockwise = false;
            let mut last: Option<(bool, bool)> = None;
            for (two, turn) in steps {
                clockwise ^= turn;
                let now = Setting { two, front: if clockwise { Winding::Cw } else { Winding::Ccw }, shade: Shade::Smooth };
                let settled = latch.settled(now);
                prop_assert!(settled.is_none_or(|held| held == two));
                let fresh = last.is_none() || turn;
                if fresh {
                    prop_assert_eq!(settled, Some(two));
                }
                if last.is_some_and(|(before, known)| !turn && (before != two || !known)) {
                    prop_assert_eq!(settled, None);
                }
                latch.drawn(now);
                last = Some((two, settled.is_some()));
            }
        }
    }
}
