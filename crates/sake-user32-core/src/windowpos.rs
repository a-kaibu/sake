//! 送るメッセージの引数の WINDOWPOS、NCCALCSIZE_PARAMS、WM_ACTIVATE の wParam。

#[cfg(test)]
mod tests;

use sake_geom::Rect;
use sake_save::Save;
use sake_winapi::args::Hwnd;

use crate::masks::Less;

/// WM_ACTIVATE の wParam の、最小化したウィンドウの印 (Windows 実機 guest/minimize.golden)。
const ACTIVATE_MINIMIZED: u32 = 0x0020_0000;

/// NCCALCSIZE_PARAMS の lppos の指す位置 (三つの RECT と lppos の後)。
pub const CALC_POS: usize = 48;

/// 非活性にする WM_ACTIVATE の wParam (WA_INACTIVE は 0)。
///
/// # 契約
/// - 後: 最小化したウィンドウには上の語の印が付く @test(inactive_carries_the_minimized_mark)
#[must_use]
pub const fn inactive_wparam(minimized: bool) -> u32 {
    if minimized { ACTIVATE_MINIMIZED } else { 0 }
}

/// 長方形の WINDOWPOS の位置と大きさ (x、y、cx、cy)。
///
/// # 契約
/// - 後: 左上と幅と高さ (飽和する) @test(a_position_is_the_corner_and_the_size) @test(sake::translated guest::sdlwindow::the_translated_run_matches_windows)
#[must_use]
pub const fn position(rect: Rect<i32>) -> [i32; 4] {
    [rect.left, rect.top, Less { from: rect.right, by: rect.left }.value(), Less { from: rect.bottom, by: rect.top }.value()]
}

/// WINDOWPOS。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct WindowPos {
    /// ウィンドウ。
    pub hwnd: Hwnd,
    /// Z 順で前に置くウィンドウ (0 なら HWND_TOP)。
    pub after: u32,
    /// 位置と大きさ。
    pub rect: [i32; 4],
    /// SWP_* の組。
    pub flags: u32,
}

impl WindowPos {
    /// 28 バイトの形。
    ///
    /// # 契約
    /// - 後: WINDOWPOS の 28 バイトの形 (hwnd、後ろの窓、x、y、cx、cy、flags) @test(a_window_position_is_seven_words) @test(the_window_scenario_translated_matches_windows)
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        let [x, y, cx, cy] = self.rect.map(i32::cast_unsigned);
        [self.hwnd.0, self.after, x, y, cx, cy, self.flags].iter().flat_map(|word| word.to_le_bytes()).collect()
    }
}

/// WM_NCCALCSIZE の送る NCCALCSIZE_PARAMS の中身 (受け取り手の座標)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalcSize {
    /// 移す先の長方形 (rgrc\[0\])。
    pub proposed: Rect<i32>,
    /// 移す前のウィンドウの長方形 (rgrc\[1\])。
    pub window: Rect<i32>,
    /// 移す前のクライアントの長方形 (rgrc\[2\])。
    pub client: Rect<i32>,
}

impl CalcSize {
    /// 三つの RECT、lppos (0、送る側が番地を書く)、その先の WINDOWPOS の順の形。
    ///
    /// # 契約
    /// - 後: 上の並びで 80 バイト。WINDOWPOS は [`CALC_POS`] の後の 4 バイトから @test(the_calculation_block_holds_the_rects_and_the_position)
    #[must_use]
    pub fn bytes(self, pos: WindowPos) -> Vec<u8> {
        let mut bytes: Vec<u8> = [self.proposed, self.window, self.client].iter().flat_map(|rect| rect.bytes()).collect();
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&pos.bytes());
        bytes
    }
}
