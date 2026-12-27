//! 並べた字を、ID3DXSprite::Draw の引数にする。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::layout::{CENTER, Frame, Laid, Letter, NOCLIP, RIGHT};
use crate::font::atlas::Loaded;

/// Draw の一回分。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Quad {
    /// テクスチャ。
    pub texture: u32,
    /// テクスチャの中の左、上、右、下。
    pub source: [i32; 4],
    /// 中心の横と縦の、2 倍の値。
    pub center: [i32; 2],
    /// 位置の横と縦の、2 倍の値。
    pub position: [i32; 2],
}

/// 切り取った後の一軸: テクスチャの範囲、中心と位置の 2 倍の値。
struct Axis {
    source: [i32; 2],
    center: i32,
    position: i32,
}

/// 画面の `at` に置く長さ `source` の一軸を、`clip` の範囲に切る。中心は切る前の半分で、左を切ればその分だけ小さくする。
/// 位置は切っても動かない。
const fn axis(at: i32, [low, high]: [i32; 2], clip: Option<[i32; 2]>) -> Axis {
    let length = high.saturating_sub(low);
    let mut source = [low, high];
    let mut center = length;
    let position = at.saturating_mul(2).saturating_add(length);
    if let Some([start, end]) = clip {
        if at < start {
            let cut = start.saturating_sub(at);
            source[0] = low.saturating_add(cut);
            center = center.saturating_sub(cut.saturating_mul(2));
        }
        if at.saturating_add(length) > end {
            source[1] = high.saturating_add(end.saturating_sub(length).saturating_sub(at));
        }
    }
    Axis { source, center, position }
}

/// 読み込んだ字 `loaded` を、ペンの位置 `pen` に置く。箱の無い字と、切り取って残らない字は `None`。
fn quad(loaded: &Loaded, pen: [i32; 2], clip: Option<[i32; 4]>) -> Option<Quad> {
    if loaded.texture == 0 {
        return None;
    }
    let [left, top, right, bottom] = loaded.area;
    let [cell_x, cell_y] = loaded.cell;
    let across = axis(pen[0].saturating_add(cell_x), [left, right], clip.map(|[start, _, end, _]| [start, end]));
    let down = axis(pen[1].saturating_add(cell_y), [top, bottom], clip.map(|[_, start, _, end]| [start, end]));
    let source = [across.source[0], down.source[0], across.source[1], down.source[1]];
    (source[0] < source[2] && source[1] < source[3]).then_some(Quad { texture: loaded.texture, source, center: [across.center, down.center], position: [across.position, down.position] })
}

/// 並べた字の Draw の列。`loaded` は字の番号の読み込んだ字。
///
/// # 契約
/// - 後: 切り取りがあれば、どの字も矩形の中だけを描く @test(clipped_quads_stay_inside_the_rectangle)
#[must_use]
pub fn quads(letters: &[Letter], laid: &Laid, frame: &Frame, loaded: impl Fn(u16) -> Option<Loaded>) -> Vec<Quad> {
    let clip = frame.rect.filter(|_| frame.flags & NOCLIP == 0);
    let [x, mut y, width, _] = laid.block;
    let mut lines = laid.lines.as_slice();
    if let Some([_, top, _, _]) = clip.filter(|[_, top, _, _]| *top > y)
        && let Some(above) = top.saturating_sub(y).checked_div(frame.height)
    {
        y = y.saturating_add(above.saturating_mul(frame.height));
        lines = usize::try_from(above).ok().and_then(|above| lines.get(above..)).absent_default(Absent::PastEnd);
    }
    let mut out = Vec::new();
    for line in lines {
        if clip.is_some_and(|[_, _, _, bottom]| y >= bottom) {
            break;
        }
        let left = if frame.flags & CENTER != 0 {
            x.saturating_add(width.saturating_sub(line.width) / 2)
        } else if frame.flags & RIGHT != 0 {
            x.saturating_sub(line.width).saturating_add(width)
        } else {
            x
        };
        for (letter, pen) in letters.iter().zip(&laid.pens).take(line.end).skip(line.first) {
            out.extend(loaded(letter.glyph).and_then(|loaded| quad(&loaded, [left.saturating_add(*pen), y], clip)));
        }
        y = y.saturating_add(frame.height);
    }
    out
}
