//! 並べた文字列の計算: 文字ごとのペンの位置と、文字の像の点や濃さから、描く画素の印と、不透明の背景の範囲を作る。
//!
//! Windows 実機 (guest/textoutw.golden・guest/textoutg.golden・guest/textpace.golden) で測った規則:
//!
//! - 進みの列 (dx) は文字の幅を取り替え、文字の間隔 (SetTextCharacterExtra) は列の進みにも足す。
//! - 組の列 (ETO_PDY) は横と上への進みで、不透明の背景は一番上の文字の行から一番下の文字の行までで、右へ 1 画素広い。
//!
//! 字の像を読むのは `sake-gdi32` の `text`。

use core::ops::Range;

use sake_font::cleartype::{self, Levels};
use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::{BTreeMap, BTreeSet};
use sake_raster::gdi::region::Area;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 文字の幅と、文字の間隔。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spacing {
    /// 文字の幅。
    pub width: i64,
    /// 文字の間隔 (SetTextCharacterExtra)。
    pub extra: i64,
}

/// 文字の間隔を足した進み。
///
/// # 契約
/// - 後: 和が正なら和、正でなければ (溢れても) 間隔を足さない幅 @kani(gdi_spaced_advance) @test(the_pens_advance_by_each_width) @test(sake::guests textpace::the_default_host_matches_windows)
#[must_use]
pub const fn spaced(Spacing { width, extra }: Spacing) -> i64 {
    match width.checked_add(extra) {
        Some(sum) if sum > 0 => sum,
        Some(_) | None => width,
    }
}

/// 文字ごとのペンの進みの決め方 (dx の列)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pace {
    /// 文字の幅。
    Natural,
    /// 横の進みの列。
    Across(Vec<i32>),
    /// 横と上への進みの組の列 (ETO_PDY)。
    Pairs(Vec<[i32; 2]>),
}

/// 並べた文字のペンの位置。横は起点から右へ、縦は起点から下へ数える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pens {
    /// 文字ごとのペンの位置。
    at: Vec<Point<i64>>,
    /// 最後の文字の後のペンの位置。
    end: Point<i64>,
    /// 組の列か。
    pairs: bool,
}

impl Pace {
    /// 幅 `widths` の文字を、文字の間隔 `extra` で並べたペンの位置。
    ///
    /// # 契約
    /// - 拒む: 列が文字の数より短いか、和が溢れれば `None`
    /// - 後: 列が無ければ [`spaced`] の進み、あれば列の進みに間隔を足した進みで動くペン @test(the_pens_advance_by_each_width) @test(sake::guests textpace::the_default_host_matches_windows)
    #[must_use]
    pub fn pens(&self, widths: &[i64], extra: i64) -> Option<Pens> {
        let mut at = Vec::with_capacity(widths.len());
        let (mut x, mut y) = (0i64, 0i64);
        for (index, &width) in widths.iter().enumerate() {
            at.push(Point { x, y });
            let (across, up) = match self {
                Pace::Natural => (spaced(Spacing { width, extra }), 0),
                Pace::Across(steps) => (i64::from(*steps.get(index)?).checked_add(extra)?, 0),
                Pace::Pairs(steps) => {
                    let &[across, up] = steps.get(index)?;
                    (i64::from(across).checked_add(extra)?, i64::from(up))
                }
            };
            x = x.checked_add(across)?;
            y = y.checked_sub(up)?;
        }
        Some(Pens { at, end: Point { x, y }, pairs: matches!(self, Pace::Pairs(_)) })
    }
}

impl Pens {
    /// 文字ごとのペンの位置。
    #[must_use]
    pub fn at(&self) -> &[Point<i64>] {
        &self.at
    }

    /// 高さ `height` の行の、文字の範囲。
    ///
    /// # 契約
    /// - 後: 横は起点から終わりのペンまで (組の列なら右へ 1 画素広い)、縦は文字のペンの一番上から、一番下の行の終わりまで @test(the_span_covers_every_pen) @test(sake::guests textpace::the_default_host_matches_windows)
    #[must_use]
    pub fn span(&self, height: i64) -> Area {
        let top = self.at.iter().map(|pen| pen.y).min().absent(Absent::Empty, 0);
        let bottom = self.at.iter().map(|pen| pen.y).max().absent(Absent::Empty, 0);
        Area { left: 0, top, right: self.end.x.saturating_add(i64::from(self.pairs)), bottom: bottom.saturating_add(height) }
    }
}

/// 文字の画素の印。位置は起点 (左端・上端) から数える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marks {
    /// 文字の色で書く画素。
    Solid(BTreeSet<(i64, i64)>),
    /// 三色の濃さで混ぜる画素。
    Blended(BTreeMap<(i64, i64), Levels>),
}

impl Marks {
    /// 進みの和と行の高さが `line` の一行の、字の絵を見ない後ろの矩形。
    ///
    /// # 契約
    /// - 後: ClearType の字なら左右に 1 画素ずつ広げ、他の字なら進みの和のまま。縦は行の高さ @test(a_cleartype_row_is_a_pixel_wider) @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
    #[must_use]
    pub const fn row(&self, line: Size<i64>) -> Area {
        let beside = match self {
            Marks::Solid(_) => 0i64,
            Marks::Blended(_) => 1,
        };
        Area { left: 0i64.saturating_sub(beside), top: 0, right: line.width.saturating_add(beside), bottom: line.height }
    }
}

/// 並べた文字列。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// 最後の文字の後のペンの位置 (起点から右へ、下へ)。
    pub end: (i64, i64),
    /// 行の高さ。
    pub height: i64,
    /// 行の上の高さ。
    pub ascent: i64,
    /// 不透明の背景の範囲 (起点から)。
    pub back: Area,
    /// 文字の画素。
    pub marks: Marks,
}

/// 行の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    /// 行の上の高さ。
    pub ascent: i64,
    /// 行の高さ。
    pub height: i64,
}

/// 埋め込みのビットマップの像の寸法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bitmap {
    /// ペンの位置から像の左端まで。
    pub left: i64,
    /// 基準の線から像の上端まで (上が正)。
    pub top: i64,
    /// ペンの位置から灯りのある初めの列まで。
    pub inked_from: i64,
    /// 灯りのある列の数。
    pub inked_width: i64,
}

/// 文字の色で書く画素を集めるもの。
#[derive(Debug)]
pub struct Solid {
    set: BTreeSet<(i64, i64)>,
    setting: Setting,
    left: i64,
    right: i64,
}

impl Solid {
    /// 寸法 `setting` の行の、ペンの並び `pens` の、まだ何も灯らない画素。
    #[must_use]
    pub const fn new(pens: &Pens, setting: Setting) -> Solid {
        Solid { set: BTreeSet::new(), setting, left: 0, right: pens.end.x }
    }

    /// 基準の線からの行が下向きの点 `dot` を、ペン `pen` で灯す。
    ///
    /// # 契約
    /// - 後: 行の高さの中の点だけを灯す @test(dots_outside_the_line_are_not_drawn) @test(sake::guests widefont_matches_japanese_windows)
    pub fn lit(&mut self, pen: Point<i64>, dot: Point<i64>) {
        let down = dot.y.saturating_add(self.setting.ascent);
        if (0..self.setting.height).contains(&down) {
            self.set.insert((pen.x.saturating_add(dot.x), pen.y.saturating_add(down)));
        }
    }

    /// 基準の線からの行が上向きの点 `dot` を、ペン `pen` で灯す。上向きの行が `rows` の外なら灯さない。
    ///
    /// # 契約
    /// - 後: `rows` の中の行だけを、基準の線の上の行は行の上の高さの 1 画素上から数えて灯す @test(raised_dots_count_up_from_the_baseline) @test(sake::guests textoutw::the_default_host_matches_windows) @test(sake::guests gdidraw::the_default_host_matches_windows)
    pub fn raised(&mut self, pen: Point<i64>, dot: Point<i64>, rows: &Range<i64>) {
        if rows.contains(&dot.y) {
            self.set.insert((pen.x.saturating_add(dot.x), pen.y.saturating_add(self.setting.ascent).saturating_sub(dot.y).saturating_sub(1)));
        }
    }

    /// ペン `pen` の埋め込みのビットマップ `bitmap` の、像の左上から数えた灯る点 `dots` を灯す。
    ///
    /// # 契約
    /// - 後: 行の高さの中の点を灯し、背景は灯りのある列まで広げる @test(a_bitmap_widens_the_back_to_its_ink) @test(sake::guests textstrike::the_default_host_matches_windows)
    pub fn bitmap(&mut self, pen: Point<i64>, bitmap: Bitmap, dots: impl Iterator<Item = Point<i64>>) {
        let from = pen.x.saturating_add(bitmap.left);
        let top = self.setting.ascent.saturating_sub(bitmap.top);
        let inked = pen.x.saturating_add(bitmap.inked_from);
        self.left = self.left.min(inked);
        self.right = self.right.max(inked.saturating_add(bitmap.inked_width));
        for dot in dots {
            let down = top.saturating_add(dot.y);
            if (0..self.setting.height).contains(&down) {
                self.set.insert((from.saturating_add(dot.x), pen.y.saturating_add(down)));
            }
        }
    }

    /// 灯した画素と背景。
    ///
    /// # 契約
    /// - 後: 背景は文字の範囲 ([`Pens::span`]) の左右を、ビットマップの灯りのある列まで広げたもの (組の列なら右へ 1 画素広い) @test(a_bitmap_widens_the_back_to_its_ink)
    #[must_use]
    pub fn finish(self, pens: &Pens) -> Laid {
        let span = pens.span(self.setting.height);
        let back = Area { left: self.left, right: self.right.saturating_add(i64::from(pens.pairs)), ..span };
        Laid { end: (pens.end.x, pens.end.y), height: self.setting.height, ascent: self.setting.ascent, back, marks: Marks::Solid(self.set) }
    }
}

/// 濃さで混ぜる画素を集めるもの。
#[derive(Debug)]
pub struct Blend {
    blended: BTreeMap<(i64, i64), Levels>,
    setting: Setting,
    left: i64,
    right: i64,
    any: bool,
}

impl Blend {
    /// 寸法 `setting` の行の、ペンの並び `pens` の、まだ何も塗らない画素。
    #[must_use]
    pub const fn new(pens: &Pens, setting: Setting) -> Blend {
        Blend { blended: BTreeMap::new(), setting, left: -1, right: pens.end.x.saturating_add(1), any: false }
    }

    /// ペン `pen` の字の濃さ `lit` (像の位置はペンと基線から) を重ね、背景に像の列 `columns` を入れる。
    ///
    /// # 契約
    /// - 後: 行の高さの中の画素を、色ごとの濃さの最大までの和を [`cleartype::folded`] にした濃さにする @test(overlapping_images_fold_their_levels) @test(sake::guests textsys::the_default_host_matches_windows)
    pub fn image(&mut self, pen: Point<i64>, columns: Range<i64>, lit: impl Iterator<Item = (Point<i64>, Levels)>) {
        for (dot, levels) in lit {
            let down = dot.y.saturating_add(self.setting.ascent);
            if (0..self.setting.height).contains(&down) {
                let laid = self.blended.entry((pen.x.saturating_add(dot.x), pen.y.saturating_add(down))).or_default();
                for (laid, level) in laid.iter_mut().zip(levels) {
                    *laid = laid.saturating_add(level).min(cleartype::FULL);
                }
                *laid = cleartype::folded(*laid);
            }
        }
        self.left = self.left.min(pen.x.saturating_add(columns.start));
        self.right = self.right.max(pen.x.saturating_add(columns.end));
        self.any = true;
    }

    /// 塗った画素と背景。
    ///
    /// # 契約
    /// - 後: 背景は文字の範囲の左右 1 画素とグリフの像の列を合わせたもの (字の無い文字列は背景も無い) @test(overlapping_images_fold_their_levels) @test(sake::guests textpace::the_default_host_matches_windows)
    #[must_use]
    pub fn finish(self, pens: &Pens) -> Laid {
        let span = pens.span(self.setting.height);
        let back = if self.any {
            Area { left: self.left, top: span.top, right: self.right.saturating_add(i64::from(pens.pairs)), bottom: span.bottom }
        } else {
            Area { left: 0, top: 0, right: 0, bottom: 0 }
        };
        Laid { end: (pens.end.x, pens.end.y), height: self.setting.height, ascent: self.setting.ascent, back, marks: Marks::Blended(self.blended) }
    }
}
