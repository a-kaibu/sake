//! 投函したメッセージの MSG の pt。
//!
//! Windows 実機 (guest/listdrag.golden の sources): PostMessageA と PostThreadMessageA で積んだ WM_MOUSEFIRST から WM_MOUSELAST
//! までのメッセージの pt は、宛先に依らず lParam の点 (下の 2 バイトが横、上の 2 バイトが縦、符号付き)。他はカーソルの位置。

use sake_geom::Point;

#[cfg(test)]
mod tests;

const MOUSE: core::ops::RangeInclusive<u32> = 0x0200..=0x020E;

/// 投函するメッセージ。
#[derive(Clone, Copy, Debug)]
pub struct Posted {
    /// 番号。
    pub message: u32,
    /// lParam。
    pub lparam: u64,
}

/// 投函するメッセージの pt。
///
/// # 契約
/// - 後: マウスのメッセージは lParam の点、他は `cursor` @test(a_posted_mouse_message_carries_its_own_point)
#[must_use]
pub fn point(posted: Posted, cursor: Point<i32>) -> Point<i32> {
    if MOUSE.contains(&posted.message) {
        let [a, b, c, d, ..] = posted.lparam.to_le_bytes();
        Point { x: i16::from_le_bytes([a, b]).into(), y: i16::from_le_bytes([c, d]).into() }
    } else {
        cursor
    }
}
