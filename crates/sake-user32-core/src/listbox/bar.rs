//! 一覧の非クライアントの縦の棒 (テーマの無いプロセスの、細い指し示しの棒) の塗り。値は Windows 実機 (guest/listplain.golden) で測った。

use sake_gdi32_core::surface::Area;
use sake_geom::{Point, Size};
use core::num::TryFromIntError;

/// 矢印の分の、上下の余白。
const ARROW: u32 = 17;
/// つまみの左端の、棒の左端からの距離。
const INSET: i64 = 8;
/// つまみの幅。
const WIDE: i64 = 2;
/// 棒の左の 1 画素の白。
const WHITE: u32 = 0x00FF_FFFF;
/// 棒の地 (COLOR_SCROLLBAR)。
const FACE: u32 = 0x00F0_F0F0;
/// つまみの中ほどの色。
const BODY: u32 = 0x0085_8585;
/// つまみの端の左の画素の色。
const END_LEFT: u32 = 0x0092_9292;
/// つまみの端の右の画素の色。
const END_RIGHT: u32 = 0x0093_9393;

/// 棒の中のつまみの、上端の位置と長さ (画素)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thumb {
    /// 棒の上端からの位置。
    pub top: u32,
    /// 長さ。
    pub length: u32,
}

/// 一覧のスクロールの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrolled {
    /// 項目の数。
    pub total: usize,
    /// 見える行の数。
    pub page: usize,
    /// 一番上の項目。
    pub first: usize,
}

/// 高さ `height` の棒の、様子 `scrolled` のつまみ。
///
/// # 契約
/// - 拒む: 溢れないか、上下の矢印の分より低い棒は `None`
/// - 後: 矢印の間の長さを、項目の数の比で分けたつまみ @test(the_thumb_stays_between_the_arrows)
#[must_use]
pub fn thumb(height: u32, Scrolled { total, page, first }: Scrolled) -> Option<Thumb> {
    let track = u64::from(height.checked_sub(ARROW.saturating_mul(2))?);
    let total = u64::try_from(total).ok()?;
    let page = u64::try_from(page).ok()?;
    if total <= page {
        return None;
    }
    let length = track.saturating_mul(page).checked_div(total)?;
    let first = u64::try_from(first).ok()?.min(total.saturating_sub(page));
    let offset = track.saturating_mul(first).saturating_add(total >> 1).checked_div(total)?;
    Some(Thumb { top: ARROW.saturating_add(u32::try_from(offset).ok()?), length: u32::try_from(length).ok()? })
}

/// 棒の長方形 `bar` につまみ `thumb` を描く塗り (下の塗りから順)。色は COLORREF。
///
/// # 契約
/// - 後: 左の 1 画素の白、地、つまみの順 @test(the_thumb_stays_between_the_arrows)
#[must_use]
pub fn bar_paint(bar: Area, thumb: Option<Thumb>) -> Vec<(Area, u32)> {
    let strip = |at: i64, down: i64, size: Size<i64>| Area::at(Point { x: bar.left.saturating_add(at), y: bar.top.saturating_add(down) }, size);
    let height = bar.bottom.saturating_sub(bar.top);
    let width = bar.right.saturating_sub(bar.left);
    let mut fills = vec![(strip(0, 0, Size { width, height }), FACE), (strip(0, 0, Size { width: 1, height }), WHITE)];
    if let Some(Thumb { top, length }) = thumb.filter(|thumb| thumb.length >= 2) {
        let top = i64::from(top);
        fills.push((strip(INSET, top, Size { width: WIDE, height: i64::from(length) }), BODY));
        for end in [top, top.saturating_add(i64::from(length)).saturating_sub(1)] {
            fills.push((strip(INSET, end, Size { width: 1, height: 1 }), END_LEFT));
            fills.push((strip(INSET.saturating_add(1), end, Size { width: 1, height: 1 }), END_RIGHT));
        }
    }
    fills
}

/// 棒の長方形 `bar` の、様子 `scrolled` の一覧の棒の塗り。
///
/// # 契約
/// - 後: 棒の高さの [`thumb`] を [`bar_paint`] したもの。高さが負なら高さ 0 の棒 @test(the_thumb_stays_between_the_arrows)
#[must_use]
pub fn scroll_bar(bar: Area, scrolled: Scrolled) -> Vec<(Area, u32)> {
    // 高さが u32 に収まらない (負の) 棒は、つまみの無い高さ 0。
    let height = match u32::try_from(bar.bottom.saturating_sub(bar.top)) {
        Ok(height) => height,
        Err(TryFromIntError { .. }) => 0,
    };
    bar_paint(bar, thumb(height, scrolled))
}
