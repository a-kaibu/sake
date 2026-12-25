//! 列の送る WINDOWPOS。

use sake_save::Save;
use crate::win::args::Hwnd;

/// SWP_NOCLIENTSIZE (WINDOWPOS の flags の、クライアントの大きさが変わらない印)。
pub const SWP_NOCLIENTSIZE: u32 = 0x0800;
/// SWP_NOCLIENTMOVE (WINDOWPOS の flags の、クライアントの位置が変わらない印)。
pub const SWP_NOCLIENTMOVE: u32 = 0x1000;

/// WINDOWPOS。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct WindowPos {
    /// ウィンドウ。
    #[save(1)]
    pub hwnd: Hwnd,
    /// Z 順で前に置くウィンドウ (0 なら HWND_TOP)。
    #[save(2)]
    pub after: u32,
    /// 位置と大きさ。
    #[save(3)]
    pub rect: [i32; 4],
    /// SWP_* の組。
    #[save(4)]
    pub flags: u32,
}

impl WindowPos {
    /// 28 バイトの形。
    ///
    /// # 契約
    /// - 後: WINDOWPOS の 28 バイトの形 (hwnd、後ろの窓、x、y、cx、cy、flags) @test(the_window_scenario_translated_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub fn bytes(self) -> Vec<u8> {
        let [x, y, cx, cy] = self.rect.map(i32::cast_unsigned);
        crate::guest::le_bytes(&[self.hwnd.0, self.after, x, y, cx, cy, self.flags])
    }
}
