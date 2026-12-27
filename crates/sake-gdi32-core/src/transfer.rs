//! 画素の転送 (BitBlt・StretchBlt・StretchDIBits・SetDIBitsToDevice) の矩形と行と走査線の計算。

use core::ops::Range;

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent, host_len};

use crate::surface::Area;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// HALFTONE で一度に作る画素の数の上限。
pub const HALFTONE_PIXELS: usize = 1 << 24;

/// 左上の点と大きさの矩形。端が `i64` に収まらなければ `None`。
#[must_use]
pub fn sized_area(at: Point<i64>, size: Size<i64>) -> Option<Area> {
    Some(Area { left: at.x, top: at.y, right: at.x.checked_add(size.width)?, bottom: at.y.checked_add(size.height)? })
}

/// 矩形の幅を画素の数にする。負なら `None`。
#[must_use]
pub fn row_len(area: Area) -> Option<usize> {
    usize::try_from(area.right.saturating_sub(area.left)).ok()
}

/// 転送先の点と、それに写る転送元の点。
#[derive(Clone, Copy, Debug)]
pub struct Move {
    /// 転送先。
    pub to: Point<i64>,
    /// 転送元。
    pub from: Point<i64>,
}

impl Move {
    /// 転送先の点に足すと転送元の点になるずれ。
    #[must_use]
    pub const fn shift(self) -> (i64, i64) {
        (self.from.x.saturating_sub(self.to.x), self.from.y.saturating_sub(self.to.y))
    }
}

/// 転送先の矩形と、転送元の範囲。
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// 転送先の矩形。
    pub area: Area,
    /// 転送元の範囲。
    pub bounds: Area,
}

impl Reach {
    /// 転送先の矩形のうち、`shift` だけずらした画素が転送元の範囲の中にある部分 (Windows 実機 guest/bltedge.golden: 転送元の
    /// ビットマップの外に当たる転送先の画素は、ROP によらず変わらない)。
    #[must_use]
    pub fn within(self, Point { x: dx, y: dy }: Point<i64>) -> Area {
        self.area.intersect(self.bounds.shift(Point { x: dx.saturating_neg(), y: dy.saturating_neg() }))
    }
}

/// 始まりと長さで表す、行か列の範囲。
#[derive(Clone, Copy, Debug)]
pub struct Cut {
    /// 始まり。
    pub from: u32,
    /// 長さ。
    pub len: u32,
}

impl Cut {
    /// 範囲。終わりが 32 ビットを越えれば `None`。
    #[must_use]
    pub fn range(self) -> Option<Range<u32>> {
        Some(self.from..self.from.checked_add(self.len)?)
    }

    /// 走査線 `scanline` の、この範囲の上の端から数えた下からの順 (下から数える走査線は上の行ほど番号が大きい)。
    #[must_use]
    pub fn from_top(self, scanline: u32) -> Option<u32> {
        self.from.checked_add(self.len)?.checked_sub(1)?.checked_sub(scanline)
    }
}

/// 転送先の列を転送元の列にする。
#[derive(Clone, Copy, Debug)]
pub struct Columns {
    /// 転送先の矩形の左の端。
    pub left: i64,
    /// 転送元の始まりの列。
    pub start: i64,
}

impl Columns {
    /// 転送先の列 `at` の転送元の列。
    #[must_use]
    pub fn source(self, at: i64) -> Option<i64> {
        at.checked_sub(self.left)?.checked_add(self.start)
    }
}

/// DIB のメモリの、一度に読む行の並び。
#[derive(Clone, Copy, Debug)]
pub struct DibRows {
    /// 最初の行。
    pub row: u32,
    /// 行の数。
    pub count: u32,
    /// 一行のバイト数。
    pub stride: u32,
}

impl DibRows {
    /// 画素の先頭が番地 `bits` の DIB の中の、読む番地。32 ビットを越えれば `None`。
    #[must_use]
    pub fn address(self, bits: u32) -> Option<u32> {
        self.row.checked_mul(self.stride).and_then(|offset| bits.checked_add(offset))
    }

    /// 読むバイト数。ホストの大きさを越えれば `None`。
    #[must_use]
    pub fn bytes(self) -> Option<usize> {
        self.count.checked_mul(self.stride).map(host_len)
    }
}

/// SetDIBitsToDevice が写す走査線と答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanLines {
    /// 返す数。
    pub answer: u32,
    /// 写す最初の走査線。
    pub first: u32,
    /// 写す終わりの走査線の次 (`first` 以下なら写さない)。
    pub end: u32,
}

/// 画像の走査線 `asked` を、走査線の範囲 `buffer` を持つバッファから写すときの走査線と答え。
///
/// 答えは min(バッファの終わり, 画像の範囲の終わり) - バッファの始まり (0 未満なら 0) でバッファの行数以下。
#[must_use]
pub fn scan_lines(asked: Cut, buffer: Cut) -> ScanLines {
    let image_end = asked.from.cast_signed().checked_add(asked.len.cast_signed()).and_then(|end| u32::try_from(end).ok()).absent(Absent::OutOfRange, 0);
    let end = buffer.from.saturating_add(buffer.len).min(image_end);
    ScanLines { answer: end.saturating_sub(buffer.from), first: asked.from.max(buffer.from), end: asked.from.saturating_add(asked.len).min(end) }
}

/// 走査線 `scanline` を持つ、走査線の範囲 `buffer` のバッファのメモリの行。`flipped` は上の行から並ぶ画像。バッファに
/// 無ければ `None`。
#[must_use]
pub fn buffer_row(scanline: u32, buffer: Cut, flipped: bool) -> Option<u32> {
    let row = scanline.checked_sub(buffer.from).filter(|row| *row < buffer.len)?;
    if flipped { buffer.len.checked_sub(1)?.checked_sub(row) } else { Some(row) }
}

/// `count` 個の TRIVERTEX のバイト数。
#[must_use]
pub fn vertex_bytes(count: u32) -> usize {
    host_len(count.saturating_mul(16))
}

/// GradientFill の要素の並び: 要素の数と、要素ごとの頂点の番号の数。
#[derive(Clone, Copy, Debug)]
pub struct Elements {
    /// 要素の数。
    pub count: u32,
    /// 要素ごとの番号の数。
    pub corners: u32,
}

impl Elements {
    /// 番号の並びのバイト数。
    #[must_use]
    pub fn bytes(self) -> usize {
        host_len(self.count.saturating_mul(self.corners.saturating_mul(4)))
    }
}

/// HALFTONE で作れる大きさか。
#[must_use]
pub fn halftone_fits(size: Size<usize>) -> bool {
    size.width.checked_mul(size.height).is_some_and(|count| count <= HALFTONE_PIXELS)
}

/// 矩形の画素の数。
#[must_use]
pub fn cells(area: Area) -> u64 {
    width_of(area).saturating_mul(height_of(area))
}

/// 矩形の幅。
#[must_use]
pub fn width_of(area: Area) -> u64 {
    area.right.saturating_sub(area.left).max(0).unsigned_abs()
}

/// 矩形の高さ。
#[must_use]
pub fn height_of(area: Area) -> u64 {
    area.bottom.saturating_sub(area.top).max(0).unsigned_abs()
}

/// 一行が `0` 画素の面の、行と列の画素の番号。
#[derive(Clone, Copy, Debug)]
pub struct Grid(pub usize);

impl Grid {
    /// 行 `y` の列 `columns` の画素の番号の範囲。
    #[must_use]
    pub const fn cells(self, y: usize, columns: Range<usize>) -> Range<usize> {
        let start = y.saturating_mul(self.0);
        start.saturating_add(columns.start)..start.saturating_add(columns.end)
    }
}

/// 画素の生の値を覚える、256 の場所のうちの場所。
#[must_use]
pub fn slot_of(raw: u32) -> usize {
    let [a, b, c, d] = raw.to_le_bytes();
    usize::from(a ^ b ^ c ^ d)
}

/// `len` バイトの帯が、32 ビットの画素 `cells` 個でちょうど埋まるか (帯の全てのバイトを書くなら、前の内容は読まない)。
#[must_use]
pub fn fills_band(len: u32, cells: u64) -> bool {
    u64::from(len) == cells.saturating_mul(4)
}
