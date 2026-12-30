//! 描く呼び出し一つの、描き手の方法と引数。

use sake_num::{Absent, OrAbsent as _};

use super::ink::{Line, Paint, Stroke};
use super::{Drawing, Renderer, UPRIGHT, words};
use crate::ink::lifted;
use crate::measuring::Passed;
use crate::snap::Grid;

/// 描く呼び出し `paint` の、描き手の仮想関数の番号と、描き手の後の引数。画素に揃える値は `grid` に揃える。
pub(super) fn painted(paint: &Paint, grid: Option<Grid>, drawing: &Drawing) -> (u32, Vec<Passed>) {
    let [x, y] = paint.at;
    let level = |y: f32| grid.map(|grid| grid.snapped(y)).absent(Absent::Omitted, y);
    let ([given, newer], y, own) = match paint.stroke {
        Stroke::Glyphs(glyphs) => ([6, 10], level(y), vec![Passed::Value(drawing.measuring), Passed::Value(glyphs.run.based(drawing.shelf.get())), Passed::Value(glyphs.about.based(drawing.shelf.get()))]),
        Stroke::Under(Line { width, thickness, offset, turned }, height, locale) => {
            let offset = grid.map(|grid| grid.sunk(offset)).absent(Absent::Omitted, offset);
            let [width, thickness, offset, height] = [width, thickness, offset, height].map(f32::to_bits);
            ([7, 11], level(y), vec![Passed::Block(words(&[width, thickness, offset, height, u32::from(turned), 0, locale.based(drawing.shelf.get()), drawing.measuring]))])
        }
        Stroke::Inline(object, rise) => ([9, 13], lifted([x, level(y)], rise), vec![Passed::Value(object), Passed::Value(0), Passed::Value(0)]),
        Stroke::Measure(_) => ([9, 13], y, Vec::new()),
        Stroke::Strike(Line { width, thickness, offset, turned }) => {
            let [width, thickness, offset] = [width, thickness, offset].map(f32::to_bits);
            ([8, 12], y, vec![Passed::Block(words(&[width, thickness, offset, u32::from(turned), 0, 0, drawing.measuring]))])
        }
    };
    let mut args = vec![Passed::Value(drawing.context), Passed::Value(x.to_bits()), Passed::Value(y.to_bits())];
    let slot = match drawing.renderer {
        Renderer::Given(_) => given,
        Renderer::Newer(..) => {
            args.push(Passed::Value(UPRIGHT));
            newer
        }
    };
    args.extend(own);
    args.push(Passed::Value(paint.effect));
    (slot, args)
}
