//! 見える一覧の大きさが替わるときの見出しの置き直し: HDM_LAYOUT の HDLAYOUT と、その答えの置き方 (Windows 実機 guest/listgrow.golden)。
//!
//! 一覧は見出しへ自分のクライアントの長方形と WINDOWPOS を渡し、見出しは長方形の上から見出しの高さを取って WINDOWPOS に置き場所を書く。
//! 一覧はその置き場所へ、見出しの旗に SWP_SHOWWINDOW を足した SetWindowPos をする。

use sake_geom::Rect;

/// HDM_LAYOUT。
pub const HDM_LAYOUT: u32 = 0x1205;
/// SWP_NOZORDER | SWP_NOACTIVATE。
const LAID_FLAGS: u32 = 0x0014;
/// SWP_SHOWWINDOW。
const SWP_SHOWWINDOW: u32 = 0x0040;
/// 渡す中身の語の数: HDLAYOUT (2)、RECT (4)、WINDOWPOS (7)。
pub const WORDS: usize = 13;
/// 渡す中身のバイト数。
pub const BYTES: u32 = 52;

/// 番地 `base` に置く HDLAYOUT と、幅と高さが `client` の長方形と、空の WINDOWPOS。
///
/// # 契約
/// - 後: 二つの番地は後ろの長方形と WINDOWPOS を指す @test(a_layout_points_at_its_rect_and_position)
#[must_use]
pub const fn asked(base: u32, client: sake_geom::Size<u32>) -> [u32; WORDS] {
    let mut words = [0; WORDS];
    words[0] = base.wrapping_add(8);
    words[1] = base.wrapping_add(24);
    words[4] = client.width;
    words[5] = client.height;
    words
}

/// 高さ `height` の見出しの答え: 上を `height` 下げた長方形と、その上の帯の WINDOWPOS (hwnd と後ろの窓は 0)。
///
/// # 契約
/// - 後: 上の通り @test(a_header_takes_the_top_of_the_area) @test(sake::guests listgrow::the_default_host_matches_windows)
#[must_use]
pub const fn answered(area: Rect<i32>, height: u32) -> (Rect<i32>, [u32; 7]) {
    let below = Rect { top: area.top.saturating_add_unsigned(height), ..area };
    let width = area.right.saturating_sub(area.left);
    (below, [0, 0, area.left.cast_unsigned(), area.top.cast_unsigned(), width.cast_unsigned(), height, LAID_FLAGS])
}

/// 見出しの置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    /// SetWindowPos の x、y、cx、cy。
    pub given: [i32; 4],
    /// SetWindowPos の旗。
    pub flags: u32,
    /// 置いた長方形 (画面の座標)。
    pub target: Rect<i32>,
}

/// 見出しが書いた中身 `words` の WINDOWPOS を、クライアントの長方形が `client` (画面の座標) の一覧の中に置く置き方。
///
/// # 契約
/// - 後: 旗に SWP_SHOWWINDOW を足す @test(the_header_is_shown_where_it_answered) @test(sake::guests listgrow::the_default_host_matches_windows)
#[must_use]
pub const fn placed(words: [u32; WORDS], client: Rect<i32>) -> Move {
    let [_, _, _, _, _, _, _, _, x, y, width, height, flags] = words;
    let given = [x.cast_signed(), y.cast_signed(), width.cast_signed(), height.cast_signed()];
    let left = client.left.saturating_add(given[0]);
    let top = client.top.saturating_add(given[1]);
    let target = Rect { left, top, right: left.saturating_add(given[2]), bottom: top.saturating_add(given[3]) };
    Move { given, flags: flags | SWP_SHOWWINDOW, target }
}

#[cfg(test)]
mod tests {
    use super::{WORDS, answered, asked, placed};
    use proptest::prelude::*;
    use sake_geom::{Rect, Size};

    proptest! {
        #[test]
        fn a_layout_points_at_its_rect_and_position(base in 0u32..0x7000_0000, width in 0u32..4000, height in 0u32..4000) {
            let words = asked(base, Size { width, height });
            prop_assert_eq!(words[0], base.saturating_add(8));
            prop_assert_eq!(words[1], base.saturating_add(24));
            prop_assert_eq!(&words[2..6], &[0, 0, width, height]);
        }

        #[test]
        fn a_header_takes_the_top_of_the_area(width in 0i32..4000, height in 0i32..4000, tall in 0u32..100) {
            let (below, position) = answered(Rect { left: 0, top: 0, right: width, bottom: height }, tall);
            prop_assert_eq!(below.top, tall.cast_signed());
            prop_assert_eq!(position, [0, 0, 0, 0, width.cast_unsigned(), tall, 0x14]);
        }

        #[test]
        fn the_header_is_shown_where_it_answered(left in 0i32..4000, top in 0i32..4000, width in 0u32..4000, tall in 0u32..100) {
            let mut words = [0; WORDS];
            words[10] = width;
            words[11] = tall;
            words[12] = 0x14;
            let moved = placed(words, Rect { left, top, right: left, bottom: top });
            prop_assert_eq!(moved.flags, 0x54);
            prop_assert_eq!(moved.target, Rect { left, top, right: left.saturating_add(width.cast_signed()), bottom: top.saturating_add(tall.cast_signed()) });
        }
    }
}
