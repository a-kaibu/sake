//! DrawEdge が塗る矩形と色 (Windows 実機 guest/drawedge.golden・guest/drawsmall.golden)。色はシステムの色の番号。
//!
//! - 縁は外と内の二重で、色のある方だけを順に塗る。一重の中は右・下・左・上の順で、塗った辺の分だけすぐに矩形を縮める。幅や高さが負の
//!   矩形は、両端を入れ替えて塗る。
//! - BF_MIDDLE は二重の後に残った矩形を塗る。
//! - 内の形が両方立っている (12) か、外の形が両方立っている (3) 縁は、BF_FLAT と BF_MONO の他では失敗する。失敗しても、外の形が正しければ
//!   外の一重は塗る。中は塗らず、矩形も返さない。
//! - 縁の形があるのに辺も BF_MIDDLE も無ければ失敗する。

mod diagonal;
mod draw;
pub use self::diagonal::{LONGEST, diagonal};
pub(crate) use self::draw::{read_sides, write_sides};
pub use self::draw::{DrawEdge, Drawing, Fills, Rest};

#[cfg(test)]
mod tests;

/// BF_LEFT。
pub const LEFT: u32 = 0x0001;
/// BF_TOP。
pub const TOP: u32 = 0x0002;
/// BF_RIGHT。
pub const RIGHT: u32 = 0x0004;
/// BF_BOTTOM。
pub const BOTTOM: u32 = 0x0008;
/// BF_DIAGONAL。
pub const DIAGONAL: u32 = 0x0010;
/// BF_MIDDLE。
pub const MIDDLE: u32 = 0x0800;
/// BF_SOFT。
pub const SOFT: u32 = 0x1000;
/// BF_ADJUST。
pub const ADJUST: u32 = 0x2000;
/// BF_FLAT。
pub const FLAT: u32 = 0x4000;
/// BF_MONO。
pub const MONO: u32 = 0x8000;

/// 色の無い所の印。
const N: u8 = u8::MAX;
/// 縁の形 0 から 15 ごとの色の番号。
type Colors = [u8; 16];
/// 普通の縁の、内の左上・外の左上・内の右下・外の右下。
const PLAIN: [Colors; 4] = [
    [N, N, N, N, N, 20, 20, N, N, 21, 21, N, N, N, N, N],
    [N, 22, 16, N, 20, 22, 16, N, 21, 22, 16, N, N, 22, 16, N],
    [N, N, N, N, N, 16, 16, N, N, 22, 22, N, N, N, N, N],
    [N, 21, 20, N, 16, 21, 20, N, 22, 21, 20, N, N, 21, 20, N],
];
/// BF_SOFT の縁。右下は普通の縁と同じ。
const SOFTENED: [Colors; 4] = [
    [N, N, N, N, N, 22, 22, N, N, 16, 16, N, N, N, N, N],
    [N, 20, 21, N, 22, 20, 21, N, 16, 20, 21, N, N, 20, 21, N],
    PLAIN[2],
    PLAIN[3],
];
/// BF_FLAT の内と外。
const FLATTENED: [Colors; 2] = [
    [N, N, N, N, N, 15, 15, 15, N, 15, 15, 15, N, 15, 15, 15],
    [N, 16, 16, 16, 15, 16, 16, 16, 15, 16, 16, 16, 15, 16, 16, 16],
];
/// BF_MONO の内と外。
const SINGLE: [Colors; 2] = [
    [N, N, N, N, N, 5, 5, 5, N, 5, 5, 5, N, 5, 5, 5],
    [N, 6, 6, 6, 5, 6, 6, 6, 5, 6, 6, 6, 5, 6, 6, 6],
];

/// DrawEdge 一回がすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    /// 塗る矩形 (左・上・右・下。端は入れ替え済み) と色の番号。順に塗る。
    pub fills: Vec<([i32; 4], u8)>,
    /// BF_ADJUST で返す矩形。
    pub rect: [i32; 4],
    /// TRUE を返すか。
    pub done: bool,
}

/// 縁の形 `shape` の、外と内の一重ごとの (左上の色, 右下の色)。
fn layers(shape: u8, flags: u32) -> [Option<(u8, u8)>; 2] {
    let at = |colors: &Colors| colors.get(usize::from(shape)).copied().filter(|color| *color != N);
    let pair = |left: &Colors, right: &Colors| at(left).zip(at(right));
    if flags & MONO != 0 {
        let [inner, outer] = &SINGLE;
        [pair(outer, outer), pair(inner, inner)]
    } else if flags & FLAT != 0 {
        let [inner, outer] = &FLATTENED;
        [pair(outer, outer), pair(inner, inner)]
    } else {
        let [inner_left, outer_left, inner_right, outer_right] = if flags & SOFT != 0 { &SOFTENED } else { &PLAIN };
        [pair(outer_left, outer_right), pair(inner_left, inner_right)]
    }
}

/// 縁の形が正しいかと、描く形。
const fn shaped(shape: u8, flags: u32) -> (bool, u8) {
    let valid = flags & (FLAT | MONO) != 0 || (shape & 0b1100 != 0b1100 && shape & 0b11 != 0b11);
    // 外の形だけの番号には内の色が無く、両方立った 3 には色が無い。
    (valid, if valid { shape } else { shape & 0b11 })
}

/// `rect` (左・上・右・下) に、縁の形 `shape` と旗 `flags` で DrawEdge をする。
///
/// # 契約
/// - 前: `shape` は 16 より小さい
/// - 後: 上の決まりの塗りと矩形と答え @test(a_valid_edge_keeps_its_paint_inside_the_rect) @test(sake::guests drawedge::the_default_host_matches_windows) @test(sake::guests drawsmall::the_default_host_matches_windows)
#[must_use]
pub fn edge(rect: [i32; 4], shape: u8, flags: u32) -> Edge {
    let (valid, shown) = shaped(shape, flags);
    let mut fills = Vec::new();
    let [mut left, mut top, mut right, mut bottom] = rect;
    for (lit, shaded) in layers(shown, flags).into_iter().flatten() {
        let mut fill = |[l, t, r, b]: [i32; 4], color| fills.push(([l.min(r), t.min(b), l.max(r), t.max(b)], color));
        if flags & RIGHT != 0 {
            fill([right.saturating_sub(1), top, right, bottom], shaded);
            right = right.saturating_sub(1);
        }
        if flags & BOTTOM != 0 {
            fill([left, bottom.saturating_sub(1), right, bottom], shaded);
            bottom = bottom.saturating_sub(1);
        }
        if flags & LEFT != 0 {
            fill([left, top, left.saturating_add(1), bottom], lit);
            left = left.saturating_add(1);
        }
        if flags & TOP != 0 {
            fill([left, top, right, top.saturating_add(1)], lit);
            top = top.saturating_add(1);
        }
    }
    if valid && flags & MIDDLE != 0 {
        fills.push(([left.min(right), top.min(bottom), left.max(right), top.max(bottom)], if flags & MONO != 0 { 5 } else { 15 }));
    }
    let done = valid && (shape == 0 || flags & (LEFT | TOP | RIGHT | BOTTOM | MIDDLE) != 0);
    let rect = if valid { [left, top, right, bottom] } else { rect };
    Edge { fills, rect, done }
}
