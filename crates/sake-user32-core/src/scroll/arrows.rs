//! 使えなくしたスクロールバーの矢印 (EnableScrollBar)。

use sake_save::Save;

use super::Side;

/// EnableScrollBar で使えなくした矢印。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Arrows {
    /// 下の 2 ビットが SB_HORZ、次の 2 ビットが SB_VERT の ESB_* の値。
    pub(super) bits: u8,
}

impl Arrows {
    /// `side` の矢印を `disabled` (ESB_* の下の 2 ビット) にする。
    ///
    /// # 契約
    /// - 後: `side` の 2 ビットだけが `disabled` の下の 2 ビット @test(disabling_arrows_keeps_the_other_bar)
    #[must_use]
    pub const fn with(self, side: Side, disabled: u32) -> Arrows {
        let two = disabled.to_le_bytes()[0] & 3;
        let bits = match side {
            Side::Horizontal => (self.bits & !0b11) | two,
            Side::Vertical => (self.bits & !0b1100) | (two << 2),
        };
        Arrows { bits }
    }
}
