//! 大きさを変えるつまみ (DFC_SCROLL の DFCS_SCROLLSIZEGRIP と DFCS_SCROLLSIZEGRIPLEFT。Windows 実機 guest/drawgrip.golden)。
//!
//! - 矩形の全体を COLOR_3DFACE で塗り、短い辺を一辺にした正方形を右下に置いて、右下の角 (左向きは左下の角) からの斜めの線を描く。
//! - 線の並びは一辺ごとに違う。一辺 1 と 2 は正方形の外にも描き、左向きの 4 以下は斜めの線にならない。

use super::{FACE, Frame, HILIGHT, SHADOW};

/// 一辺 3 から 17 の、角からの距離ごとの色。`w` は COLOR_3DHILIGHT、`s` は COLOR_3DSHADOW、`b` は面。
const LINES: [&[u8]; 15] = [
    b"ssw",
    b"sswb",
    b"ssswb",
    b"swswsw",
    b"swswswb",
    b"swswswbb",
    b"swswswbbb",
    b"bswbswbswb",
    b"bswbswbswbb",
    b"sswsswsswbbb",
    b"sswsswsswbbbb",
    b"bsswbsswbsswbb",
    b"bsswbsswbsswbbb",
    b"bsswbsswbsswbbbb",
    b"bsswbsswbsswbbbbb",
];

/// 正方形の左上からの位置と色。
type Dot = (i32, i32, u8);

/// 右向きの一辺 1 と 2 の画素。
const SMALL_RIGHT: &[Dot] = &[(0, 0, HILIGHT), (1, 0, SHADOW), (-1, 1, HILIGHT), (0, 1, SHADOW), (1, 1, SHADOW)];
/// 左向きの一辺 1 と 2 の画素。
const SMALL_LEFT: &[Dot] = &[(2, 0, HILIGHT), (2, 1, HILIGHT)];
/// 左向きの一辺 4 の画素。
const FOUR_LEFT: &[Dot] = &[(3, 2, SHADOW), (3, 3, SHADOW)];

/// 一辺 `side` の、面でない画素。測っていない一辺は `None`。
fn dots(left: bool, side: i32) -> Option<Vec<Dot>> {
    match (left, side) {
        (false, 1 | 2) => Some(SMALL_RIGHT.to_vec()),
        (true, 1 | 2) => Some(SMALL_LEFT.to_vec()),
        (true, 3) => Some(Vec::new()),
        (true, 4) => Some(FOUR_LEFT.to_vec()),
        _ => {
            let line = LINES.get(usize::try_from(side.checked_sub(3)?).ok()?)?;
            let last = side.saturating_sub(1);
            let mut dots = Vec::new();
            for down in 0..side {
                for across in 0..side {
                    let sideways = if left { across } else { last.saturating_sub(across) };
                    let from_corner = usize::try_from(sideways.saturating_add(last.saturating_sub(down))).ok()?;
                    match line.get(from_corner) {
                        Some(b'w') => dots.push((across, down, HILIGHT)),
                        Some(b's') => dots.push((across, down, SHADOW)),
                        Some(_) | None => {}
                    }
                }
            }
            Some(dots)
        }
    }
}

/// `rect` (左・上・右・下) に描くつまみ。短い辺が 測った 17 より長いか、短い辺が 2 以下で正方形でなければ `None`。
///
/// # 契約
/// - 後: 幅か高さが正でなければ何も塗らず偽。他は面を塗ってから斜めの線 @test(a_grip_paints_its_face_first) @test(sake::guests drawgrip::the_default_host_matches_windows)
#[must_use]
pub fn grip(left: bool, rect: [i32; 4]) -> Option<Frame> {
    let [from_x, from_y, to_x, to_y] = rect;
    let (width, height) = (to_x.saturating_sub(from_x), to_y.saturating_sub(from_y));
    let mut frame = Frame { fills: Vec::new(), checker: None, glyphs: Vec::new(), rect, done: width > 0 && height > 0, stamp: None };
    if !frame.done {
        return Some(frame);
    }
    let side = width.min(height);
    if side <= 2 && width != height {
        return None;
    }
    frame.fills.push((rect, FACE));
    let (x, y) = (to_x.saturating_sub(side), to_y.saturating_sub(side));
    for (across, down, color) in dots(left, side)? {
        let (at_x, at_y) = (x.saturating_add(across), y.saturating_add(down));
        frame.glyphs.push(([at_x, at_y, at_x.saturating_add(1), at_y.saturating_add(1)], color));
    }
    Some(frame)
}
