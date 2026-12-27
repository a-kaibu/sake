//! 字をテクスチャのどこに置くか。
//!
//! 一辺が tmHeight 以上の 2 の冪の升目を Z の字の順に使い、黒い箱の周りに 1 画素の縁を付ける (guest/d3dxglyph.golden)。

/// GetGlyphOutline の寸法。
#[derive(Clone, Copy, Debug)]
pub struct Outline {
    /// 黒い箱の幅。
    pub width: u16,
    /// 黒い箱の高さ。
    pub height: u16,
    /// 原点から黒い箱の左端まで。
    pub left: i16,
    /// ベースラインから黒い箱の上端まで。
    pub top: i16,
}

/// フォントの行の寸法。
#[derive(Clone, Copy, Debug)]
pub struct Line {
    /// tmHeight。
    pub height: u16,
    /// tmAscent。
    pub ascent: u16,
}

/// 置いた一字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// テクスチャの上の箱の左上。
    pub at: [i32; 2],
    /// 箱の大きさ。
    pub size: [i32; 2],
    /// ペンの位置と行の上端から箱の左上まで (GetGlyphData の pCellInc)。
    pub cell: [i32; 2],
}

/// 升目の一辺。
#[must_use]
pub fn side(line: Line) -> u32 {
    u32::from(line.height).next_power_of_two()
}

/// Z の字の順の `index` 番目の升目の列と行。
#[must_use]
pub fn slot(index: u32) -> [u32; 2] {
    let mut at = [0; 2];
    for bit in 0..16 {
        for (axis, value) in (0..).zip(at.iter_mut()) {
            let from = bit * 2 + axis;
            *value |= ((index >> from) & 1) << bit;
        }
    }
    at
}

/// `index` 番目に置く字。黒い箱の原点より左は切り、縁は升目の中に収める。
#[must_use]
pub fn placed(outline: Outline, line: Line, index: u32) -> Placed {
    let side = side(line).cast_signed();
    let origin = i32::from(outline.left);
    let left = origin.max(0);
    let width = i32::from(outline.width).saturating_add(origin.min(0)).max(0);
    let above = i32::from(line.ascent).saturating_sub(i32::from(outline.top));
    let top = above.saturating_sub(1).max(0);
    let bottom = above.saturating_add(i32::from(outline.height)).saturating_add(1).min(side);
    let cell = [left.saturating_sub(1), top];
    let shift = [side.saturating_sub(left.saturating_add(width)) >> 1, side.saturating_sub(i32::from(line.height)) >> 1];
    let [column, row] = slot(index).map(|at| at.cast_signed().saturating_mul(side));
    let at = [column.saturating_add(shift[0]).saturating_add(cell[0]), row.saturating_add(shift[1]).saturating_add(cell[1])];
    Placed { at, size: [width.saturating_add(2), bottom.saturating_sub(top)], cell }
}
