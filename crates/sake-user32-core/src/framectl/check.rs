//! DrawFrameControl のチェックボックス (DFC_BUTTON の DFCS_BUTTONCHECK と DFCS_BUTTON3STATE) が塗るもの (Windows 実機
//! guest/drawcheck.golden)。短い辺を一辺にした正方形を矩形の中ほどに置く。

use super::{CHECKED, FACE, FLAT_STATE, Frame, HILIGHT, INACTIVE, MONO_STATE, PUSHED};

/// COLOR_WINDOW。
const WINDOW: u8 = 5;
/// COLOR_WINDOWFRAME。
const FRAME: u8 = 6;
/// COLOR_WINDOWTEXT。
const MARK: u8 = 8;
/// COLOR_3DSHADOW。
const SHADOW: u8 = 16;
/// COLOR_3DDKSHADOW。
const DARK: u8 = 21;
/// COLOR_3DLIGHT。
const LIGHT: u8 = 22;

/// 測った一辺の一番大きいもの。
const MOST_SIDE: i32 = 19;

/// 一辺ごとの印: 左端の列、そこの一番上の行、一列の高さ、下がる列の数、上がる列の数 (正方形の左上から。一辺 1 から 19)。
const MARKS: [[i32; 5]; 19] = [
    [0, 1, 1, 0, 0],
    [0, 1, 1, 0, 0],
    [0, 1, 1, 0, 1],
    [0, 2, 1, 0, 1],
    [0, 2, 1, 0, 2],
    [0, 3, 1, 0, 2],
    [0, 3, 1, 1, 2],
    [4, 3, 2, 1, 1],
    [4, 3, 2, 1, 1],
    [4, 4, 2, 1, 2],
    [4, 4, 2, 1, 2],
    [4, 5, 2, 1, 3],
    [3, 5, 3, 2, 4],
    [4, 5, 3, 2, 4],
    [4, 5, 3, 2, 4],
    [4, 6, 3, 2, 4],
    [4, 7, 3, 2, 5],
    [4, 7, 3, 2, 5],
    [4, 7, 4, 2, 5],
];

/// 一画素から一辺の画素の矩形。
const fn cell(left: i32, top: i32, x: i32, y: i32, width: i32, height: i32) -> [i32; 4] {
    let (x, y) = (left.saturating_add(x), top.saturating_add(y));
    [x, y, x.saturating_add(width), y.saturating_add(height)]
}

/// 一辺 `side` の印の画素の列。
fn mark(left: i32, top: i32, side: usize) -> Option<Vec<[i32; 4]>> {
    let [column, row, height, down, up] = *MARKS.get(side.checked_sub(1)?)?;
    let mut columns = Vec::new();
    for at in 0..=down.saturating_add(up) {
        // 下がる列の後は上がる。
        let from = if at <= down { row.saturating_add(at) } else { row.saturating_add(down).saturating_sub(at.saturating_sub(down)) };
        columns.push(cell(left, top, column.saturating_add(at), from, 1, height));
    }
    Some(columns)
}

/// `rect` に描くチェックボックス。`third` は DFCS_BUTTON3STATE。矩形が空なら何も塗らず FALSE。一辺が測った 19 より長ければ
/// `None`。
pub(super) fn frame(flags: u32, third: bool, rect: [i32; 4]) -> Option<Frame> {
    let [left, top, right, bottom] = rect;
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let side = width.min(height);
    if side <= 0 {
        return Some(Frame { fills: Vec::new(), checker: None, glyphs: Vec::new(), rect, done: false });
    }
    if side > MOST_SIDE {
        return None;
    }
    let at = usize::try_from(side).ok()?;
    let checked = flags & CHECKED != 0;
    let inactive = flags & INACTIVE != 0;
    let flat = flags & (FLAT_STATE | MONO_STATE) != 0;
    let x = left.saturating_add(width.saturating_sub(side) / 2);
    let y = top.saturating_add(height.saturating_sub(side) / 2);
    // 一辺 1 の箱は一辺 2 の箱と同じ。
    let n = side.max(2);
    let dithered = third && checked && !inactive;
    // 市松は 3DFACE の上に 3DHILIGHT の画素を置く。
    let face = if dithered || flags & (PUSHED | INACTIVE) != 0 { FACE } else { WINDOW };
    let (above, below) = if flat { (FRAME, FRAME) } else { (SHADOW, HILIGHT) };
    let mut fills = vec![(cell(x, y, 0, 0, n, n), below), (cell(x, y, 0, 0, n.saturating_sub(1), n.saturating_sub(1)), above)];
    let far = n.saturating_sub(2);
    let middle = cell(x, y, 1, 1, far, far);
    fills.push((middle, face));
    let (inner, under) = if flat { (FRAME, FRAME) } else { (DARK, LIGHT) };
    if n >= 3 {
        fills.push((cell(x, y, 1, 1, 1, far), inner));
        fills.push((cell(x, y, 1, far, far, 1), under));
    }
    // 上の内の線は一辺 9 から、右の内の線は一辺 8 から。
    if side >= 9 {
        fills.push((cell(x, y, 1, 1, far, 1), inner));
    }
    if side >= 8 {
        fills.push((cell(x, y, far, 1, 1, far), under));
    }
    // 市松は内の線の内側。
    let first = if side >= 9 { 2 } else { 1 };
    let last = if side >= 8 { far } else { n.saturating_sub(1) };
    let checker = (dithered && last > 2 && far > first).then(|| cell(x, y, 2, first, last.saturating_sub(2), far.saturating_sub(first)));
    let color = if inactive || third { SHADOW } else { MARK };
    let mut glyphs = Vec::new();
    if checked {
        for column in mark(x, y, at)? {
            glyphs.push((column, color));
        }
    }
    Some(Frame { fills, checker, glyphs, rect, done: true })
}
