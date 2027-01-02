//! DrawFrameControl のラジオボタン (DFC_BUTTON の DFCS_BUTTONRADIO) が塗るもの (Windows 実機 guest/drawradio.golden)。
//! 短い辺を一辺にした正方形を矩形の中ほどに置き、一辺ごとの絵 ([`RADIOS`]) と印 ([`DOTS`]) を塗る。

use super::radios::{DOTS, RADIOS};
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

/// 絵の一文字の色の番号。塗らない画素は `None`。
const fn color(letter: u8, face: u8, flat: bool) -> Option<u8> {
    let edge = match letter {
        b's' => SHADOW,
        b'l' => DARK,
        b'k' => LIGHT,
        b'd' => HILIGHT,
        b'w' => return Some(face),
        _ => return None,
    };
    Some(if flat { FRAME } else { edge })
}

/// 正方形の左上から `x`・`y` の、幅 `width` の一行の矩形。
const fn run(origin: [i32; 2], x: i32, y: i32, width: i32) -> [i32; 4] {
    let (left, top) = (origin[0].saturating_add(x), origin[1].saturating_add(y));
    [left, top, left.saturating_add(width), top.saturating_add(1)]
}

/// 絵の行を同じ色の横の列にまとめて `fills` に足す。
fn row(fills: &mut Vec<([i32; 4], u8)>, origin: [i32; 2], y: i32, letters: &str, face: u8, flat: bool) {
    let mut x = 0i32;
    let mut held: Option<(u8, i32)> = None;
    // 末尾の塗らない一文字で、最後の列も出す。
    for letter in letters.bytes().chain(core::iter::once(b'.')) {
        let next = color(letter, face, flat);
        if let Some((colored, from)) = held
            && next != Some(colored)
        {
            fills.push((run(origin, from, y, x.saturating_sub(from)), colored));
            held = None;
        }
        if held.is_none() {
            held = next.map(|colored| (colored, x));
        }
        x = x.saturating_add(1);
    }
}

/// `rect` に描くラジオボタン。矩形が空なら何も塗らず FALSE。一辺が測った 19 より長ければ `None`。
pub(super) fn frame(flags: u32, rect: [i32; 4]) -> Option<Frame> {
    let [left, top, right, bottom] = rect;
    let (width, height) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let side = width.min(height);
    if side <= 0 {
        return Some(Frame { fills: Vec::new(), checker: None, glyphs: Vec::new(), rect, done: false });
    }
    let at = usize::try_from(side.saturating_sub(1)).ok()?;
    let (picture, dots) = (RADIOS.get(at)?, DOTS.get(at)?);
    // 絵と印は正方形の左上の一画素左上から (小さい一辺では正方形の外にも塗る)。
    let origin = [left.saturating_add(width.saturating_sub(side) / 2).saturating_sub(1), top.saturating_add(height.saturating_sub(side) / 2).saturating_sub(1)];
    let inactive = flags & INACTIVE != 0;
    let flat = flags & (FLAT_STATE | MONO_STATE) != 0;
    let face = if flags & (PUSHED | INACTIVE) != 0 { FACE } else { WINDOW };
    let mut fills = Vec::new();
    for (y, letters) in (0i32..).zip(picture.iter()) {
        row(&mut fills, origin, y, letters, face, flat);
    }
    let mark = if inactive { SHADOW } else { MARK };
    let mut glyphs = Vec::new();
    if flags & CHECKED != 0 {
        for &[y, x, wide] in *dots {
            glyphs.push((run(origin, x, y, wide), mark));
        }
    }
    Some(Frame { fills, checker: None, glyphs, rect, done: true })
}
