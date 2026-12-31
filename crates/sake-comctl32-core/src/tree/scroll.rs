//! 縦の送りの頼みと、ホイールの回し。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// ホイールの 1 目盛りの回し (WHEEL_DELTA) と、1 目盛りで送る行 (SPI_GETWHEELSCROLLLINES の既定)。
const NOTCH: i32 = 120;
const LINES: i32 = 3;

/// 行に変え残したホイールの回し。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Wheel(i32);

impl Wheel {
    /// `delta` の回しを足し、満ちた目盛りの分の送る行を取り出す (正は下へ)。
    ///
    /// # 契約
    /// - 後: 残りの大きさは 1 目盛り未満 @test(tests::wheel_turns_add_up_to_whole_notches)
    pub fn turn(&mut self, delta: i16) -> i32 {
        let total = self.0.saturating_add(i32::from(delta));
        let notches = total.checked_div(NOTCH).absent(Absent::DividedByZero, 0);
        self.0 = total.saturating_sub(notches.saturating_mul(NOTCH));
        notches.saturating_mul(LINES).saturating_neg()
    }
}

/// WM_VSCROLL の送り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    /// SB_LINEUP。
    LineUp,
    /// SB_LINEDOWN。
    LineDown,
    /// SB_PAGEUP。
    PageUp,
    /// SB_PAGEDOWN。
    PageDown,
    /// つまみの位置の行。
    To(u16),
    /// SB_TOP。
    First,
    /// SB_BOTTOM。
    Last,
    /// ホイールの行 (正は下へ)。
    Lines(i32),
}
