//! コントロールなどの絵を組み立てるときに使う、文字の寸法と画素の決め方と枠の分け方。

#[cfg(kani)]
mod proofs;

use sake_raster::gdi::region::Area;

/// 文字列の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSize {
    /// 幅 (文字の進みの和)。
    pub width: i64,
    /// 行の高さ (tmHeight)。
    pub height: i64,
    /// 行の上の高さ (tmAscent)。
    pub ascent: i64,
}

/// 文字の画素の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoothing {
    /// フォントの品質の通り。
    Font,
    /// 品質によらず、白黒の画素 (使えないコントロールの文字は、白黒の面に描いてから色を付けて写される)。
    Never,
}

/// 矩形の幅 1 の枠を、重ならない四つの辺に分ける。
///
/// # 契約
/// - 後: 上の辺・下の辺 (幅の全体) と、その間の左の辺・右の辺 @kani(gdi_look_edges_do_not_overlap)
///
/// 篩型で絞らない: 座標はどの値でも (端で止まる足し算)
#[must_use]
pub const fn edges(area: Area) -> [Area; 4] {
    let Area { left, top, right, bottom } = area;
    let (inner_top, inner_bottom) = (top.saturating_add(1), bottom.saturating_sub(1));
    [
        Area { left, top, right, bottom: inner_top },
        Area { left, top: inner_top, right: left.saturating_add(1), bottom: inner_bottom },
        Area { left: right.saturating_sub(1), top: inner_top, right, bottom: inner_bottom },
        Area { left, top: inner_bottom, right, bottom },
    ]
}
