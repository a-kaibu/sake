//! 字の番号の字: GetGlyphOutline の形式の番号の分け方と、灰色の滑らかさの字を描く濃さ。
//!
//! Windows (guest/glyphindex.golden) で測った。

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent as _};

#[cfg(test)]
mod tests;

/// GGO_GLYPH_INDEX: 文字の代わりにグリフの番号を渡す。
const GLYPH_INDEX: u32 = 0x80;

/// 16 の標本のうち塗る数ごとの、白で黒に描いた字の画素の濃さ (ExtTextOutW の ANTIALIASED_QUALITY)。
const GRAYS: [u8; 17] = [0, 0, 104, 124, 140, 154, 167, 178, 189, 199, 208, 217, 225, 233, 240, 248, 255];

/// GetGlyphOutline の形式の番号の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// GGO_GLYPH_INDEX を除いた番号。
    pub form: u32,
    /// 文字の引数がグリフの番号か。
    pub indexed: bool,
}

impl Format {
    /// 渡された形式の番号を分ける。
    ///
    /// # 契約
    /// - 後: GGO_GLYPH_INDEX のビットと残り @test(the_glyph_index_bit_is_split_off)
    #[must_use]
    pub const fn of(asked: u32) -> Format {
        Format { form: asked & !GLYPH_INDEX, indexed: asked & GLYPH_INDEX != 0 }
    }
}

/// 16 の標本のうち `covered` を塗る画素の、白で黒に描いた濃さ。
///
/// # 契約
/// - 後: 標本の数が増えれば濃さは減らず、0 と 1 は 0、16 以上は 255 @test(the_gray_grows_with_the_coverage)
#[must_use]
pub fn gray(covered: u8) -> u8 {
    GRAYS.get(usize::from(covered)).copied().absent(Absent::PastEnd, u8::MAX)
}

/// 一字の黒い箱と原点と、箱の行ごとの濃さ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inked {
    /// gmBlackBoxX と gmBlackBoxY。
    pub size: Size<i32>,
    /// gmptGlyphOrigin: 基線のペンの位置から箱の左上まで (縦は上が正)。
    pub origin: Point<i32>,
    /// 箱の行ごとの、白を黒に描いた濃さ。点の無い字は空。
    pub levels: Vec<u8>,
}

impl Inked {
    /// 点の無い字: 原点の 1 × 1 の箱。
    ///
    /// # 契約
    /// - 後: 濃さは無い @test(the_area_is_the_box_below_the_pen)
    #[must_use]
    pub const fn blank() -> Inked {
        Inked { size: Size { width: 1, height: 1 }, origin: Point { x: 0, y: 0 }, levels: Vec::new() }
    }

    /// 基線のペンの位置を原点にした、濃さの並ぶ画素の範囲 (縦は下が正)。
    ///
    /// # 契約
    /// - 拒む: 座標が 32 ビットを超えれば `None`
    /// - 後: 濃さが無ければ空、他は原点から箱の大きさの範囲 @test(the_area_is_the_box_below_the_pen)
    #[must_use]
    pub fn area(&self) -> Option<Rect<i32>> {
        if self.levels.is_empty() {
            return Some(Rect { left: 0, top: 0, right: 0, bottom: 0 });
        }
        let top = 0i32.checked_sub(self.origin.y)?;
        Some(Rect { left: self.origin.x, top, right: self.origin.x.checked_add(self.size.width)?, bottom: top.checked_add(self.size.height)? })
    }

    /// 大きさ `cell` の升の点の像 (左上がペンから `bearing`、縦は上が正) の、灯る点の範囲。像は字の升の全体を持つので、黒い箱は灯る点だけになる。
    ///
    /// # 契約
    /// - 拒む: 座標が 32 ビットを超えれば `None`
    /// - 後: 灯る点が無ければ [`Inked::blank`]、他は灯る点を囲む箱と、点が 255 の濃さ @test(the_struck_box_holds_exactly_the_lit_dots)
    #[must_use]
    pub fn struck(cell: Size<u8>, bearing: Point<i8>, lit: impl Fn(Point<u8>) -> bool) -> Option<Inked> {
        let dots: Vec<Point<u8>> = (0..cell.height).flat_map(|y| (0..cell.width).map(move |x| Point { x, y })).filter(|dot| lit(*dot)).collect();
        let columns = dots.iter().map(|dot| dot.x).min().zip(dots.iter().map(|dot| dot.x).max());
        let Some(((left, right), (first, last))) = columns.zip(dots.first().zip(dots.last())) else {
            return Some(Inked::blank());
        };
        let (top, bottom) = (first.y, last.y);
        let size = Size { width: i32::from(right.checked_sub(left)?).checked_add(1)?, height: i32::from(bottom.checked_sub(top)?).checked_add(1)? };
        let origin = Point { x: i32::from(bearing.x).checked_add(left.into())?, y: i32::from(bearing.y).checked_sub(top.into())? };
        let levels = (top..=bottom).flat_map(|y| (left..=right).map(move |x| Point { x, y })).map(|dot| if lit(dot) { u8::MAX } else { 0 }).collect();
        Some(Inked { size, origin, levels })
    }
}
