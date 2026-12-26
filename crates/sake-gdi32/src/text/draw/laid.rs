//! 並べた文字列: 文字ごとのペンの位置と、文字の像から、描く画素の印と、不透明の背景の範囲を作る。
//!
//! Windows 実機 (guest/textoutw.golden・guest/textoutg.golden・guest/textpace.golden) で測った規則:
//!
//! - 進みの列 (dx) は文字の幅を取り替え、文字の間隔 (SetTextCharacterExtra) は列の進みにも足す。
//! - 組の列 (ETO_PDY) は横と上への進みで、不透明の背景は一番上の文字の行から一番下の文字の行までで、右へ 1 画素広い。

use super::super::cleartype::{self, Levels};
use super::super::font::Font;
use super::super::raster::{Cell, Raster, linked};
use super::super::strike::Dots;
use super::super::ttf::Ttf;
use super::super::sysface::FontFile;
use super::super::{system, truetype};
use super::Smoothing;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::Gdi32Case;
use crate::surface::Area;
use sake_ordered::{BTreeMap, BTreeSet};

/// 文字ごとのペンの進みの決め方 (dx の列)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pace {
    /// 文字の幅。
    Natural,
    /// 横の進みの列。
    Across(Vec<i32>),
    /// 横と上への進みの組の列 (ETO_PDY)。
    Pairs(Vec<[i32; 2]>),
}

/// 並べた文字のペンの位置。横は起点から右へ、縦は起点から下へ数える。
pub(super) struct Pens {
    /// 文字ごとのペンの位置。
    at: Vec<(i64, i64)>,
    /// 最後の文字の後のペンの位置。
    end: (i64, i64),
    /// 組の列か。
    pairs: bool,
}

/// 幅 `width` の文字を、文字の間隔 `extra` で描く時の進み。
///
/// # 契約
/// - 後: 和が正なら和、正でなければ (溢れても) 間隔を足さない幅 @kani(gdi_spaced_advance) @test(sake::guests textpace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 幅と間隔はどの値でも (足すだけ)
pub(in crate::text) const fn spaced(width: i64, extra: i64) -> i64 {
    match width.checked_add(extra) {
        Some(sum) if sum > 0 => sum,
        Some(_) | None => width,
    }
}

impl Pace {
    /// 幅 `widths` の文字を、文字の間隔 `extra` で並べたペンの位置。
    ///
    /// # 契約
    /// - 拒む: 列が文字の数より短いか、和が溢れれば `None`
    /// - 後: 列が無ければ [`spaced`] の進み、あれば列の進みに間隔を足した進みで動くペン @test(sake::guests textpace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
    fn pens(&self, widths: &[i64], extra: i64) -> Option<Pens> {
        let mut at = Vec::with_capacity(widths.len());
        let (mut x, mut y) = (0i64, 0i64);
        for (index, &width) in widths.iter().enumerate() {
            at.push((x, y));
            let (across, up) = match self {
                Pace::Natural => (spaced(width, extra), 0),
                Pace::Across(steps) => (i64::from(*steps.get(index)?).checked_add(extra)?, 0),
                Pace::Pairs(steps) => {
                    let &[across, up] = steps.get(index)?;
                    (i64::from(across).checked_add(extra)?, i64::from(up))
                }
            };
            x = x.checked_add(across)?;
            y = y.checked_sub(up)?;
        }
        Some(Pens { at, end: (x, y), pairs: matches!(self, Pace::Pairs(_)) })
    }
}

impl Pens {
    /// 高さ `height` の行の、文字の範囲の (左, 上, 右, 下)。
    ///
    /// # 契約
    /// - 後: 横は起点から終わりのペンまで (組の列なら右へ 1 画素広い)、縦は文字のペンの一番上から、一番下の行の終わりまで @test(sake::guests textpace::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 高さはどの値でも (足すだけ)
    fn span(&self, height: i64) -> Area {
        let top = self.at.iter().map(|(_, y)| *y).min().unwrap_or(0);
        let bottom = self.at.iter().map(|(_, y)| *y).max().unwrap_or(0);
        Area { left: 0, top, right: self.end.0.saturating_add(i64::from(self.pairs)), bottom: bottom.saturating_add(height) }
    }
}

/// 文字の画素の印。位置は起点 (左端・上端) から数える。
pub(super) enum Marks {
    /// 文字の色で書く画素。
    Solid(BTreeSet<(i64, i64)>),
    /// 三色の濃さで混ぜる画素。
    Blended(BTreeMap<(i64, i64), Levels>),
}

impl Marks {
    /// 進みの和が `width` の一行の、字の絵を見ない後ろの矩形。
    ///
    /// # 契約
    /// - 後: ClearType の字なら左右に 1 画素ずつ広げ、他の字なら進みの和のまま。縦は `height` @test(sake::guests uspdraw::the_default_host_matches_windows) @test(sake::guests uspdrawp::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 幅と高さはどの値でも (足すだけで、溢れれば端の値)
    #[flux_rs::spec(fn(&Self, i64, i64) -> Area)]
    pub(super) const fn row(&self, width: i64, height: i64) -> Area {
        let beside = match self {
            Marks::Solid(_) => 0i64,
            Marks::Blended(_) => 1,
        };
        Area { left: 0i64.saturating_sub(beside), top: 0, right: width.saturating_add(beside), bottom: height }
    }
}

/// 並べた文字列。
pub(super) struct Laid {
    /// 最後の文字の後のペンの位置 (起点から右へ、下へ)。
    pub(super) end: (i64, i64),
    /// 行の高さ。
    pub(super) height: i64,
    /// 行の上の高さ。
    pub(super) ascent: i64,
    /// 不透明の背景の範囲 (起点から)。
    pub(super) back: Area,
    /// 文字の画素。
    pub(super) marks: Marks,
}

/// メモリのフォントのグリフの列 `glyphs` を並べる。
///
/// # 契約
/// - 拒む: 大きさの決まらないフォント、進みの列が短いか和の溢れ、走査変換できないグリフなら `End`
/// - 後: 文字ごとの進みで並べたグリフの画素 (行の範囲の外は除く) と、文字の範囲の背景。ClearType の品質で [`Smoothing::Font`] なら [`blended_line`] の並び @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests textoutw::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
pub(super) fn memory_line(api: &'static str, ttf: &Ttf, logical: &Font, glyphs: &[u16], extra: i64, pace: &Pace, smoothing: Smoothing) -> Result<Laid, End> {
    let unsized_font = || unsupported(api, Gdi32Case::FontSizeUndetermined);
    let widths = glyphs.iter().map(|&glyph| truetype::glyph_width(ttf, logical, glyph)).collect::<Option<Vec<i64>>>().ok_or_else(unsized_font)?;
    let pens = pace.pens(&widths, extra).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let [height, ascent, ..] = truetype::metrics(ttf, logical).ok_or_else(unsized_font)?;
    let size = truetype::sized(ttf, logical).ok_or_else(unsized_font)?;
    let undrawn = || unsupported(api, Gdi32Case::GlyphNotScanConvertible);
    if smoothing == Smoothing::Font && system::CLEARTYPE_QUALITIES.contains(&logical.quality()) {
        let images = glyphs.iter().map(|&glyph| truetype::glyph_image(ttf, &size, glyph)).collect::<Option<Vec<cleartype::Image>>>().ok_or_else(undrawn)?;
        return Ok(blended_line(&images, &pens, ascent, height));
    }
    let (low, high) = truetype::clip_rows(&size);
    let mut set = BTreeSet::new();
    for (&glyph, &(x, y)) in glyphs.iter().zip(&pens.at) {
        for (column, row) in truetype::glyph_pixels(ttf, &size, glyph).ok_or_else(undrawn)? {
            if (low..high).contains(&row) {
                set.insert((x.saturating_add(column), y.saturating_add(ascent).saturating_sub(row).saturating_sub(1)));
            }
        }
    }
    Ok(Laid { end: pens.end, height, ascent, back: pens.span(height), marks: Marks::Solid(set) })
}

/// 点の文字のフォントの文字列 `text` を並べる。
///
/// # 契約
/// - 拒む: [`Raster::cells`] の拒む字、[`linked`] の読めない字は `LinkedFontGlyph`、進みの列が短いか和の溢れなら `TooWide`
/// - 後: 文字ごとの進みで並べた字の点と、文字の範囲の背景 @test(sake::guests stockfont::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
pub(super) fn raster_line(api: &'static str, files: &[FontFile], font: &Raster, text: &[u8], extra: i64, pace: &Pace) -> Result<Laid, End> {
    let (mut widths, mut glyphs) = (Vec::new(), Vec::new());
    let [height, ascent, ..] = font.longs;
    for (cell, _) in font.cells(text).map_err(|case| unsupported(api, case))? {
        widths.push(cell.step());
        glyphs.push(match cell {
            Cell::Own(letter) => letter.lit.clone(),
            Cell::Linked(code) => linked(files, code, ascent).ok_or(unsupported(api, Gdi32Case::LinkedFontGlyph))?,
            Cell::Elsewhere => return Err(unsupported(api, Gdi32Case::LinkedFontGlyph)),
            Cell::Nothing => Vec::new(),
        });
    }
    let pens = pace.pens(&widths, extra).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    Ok(Laid { ascent, ..lit_line(&glyphs, &pens, 0, height) })
}

/// 機械のフォントの文字の並び `line` を、画素の決め方ごとに並べる。
///
/// # 契約
/// - 拒む: 進みの列が短いか、和が溢れれば `None`
/// - 後: [`dotted_line`]・[`blended_line`]・[`lit_line`] の並び @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::guests widefont_matches_japanese_windows) @test(sake::guests textoutg::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
pub(super) fn arranged(line: &system::Line, extra: i64, pace: &Pace) -> Option<Laid> {
    let (ascent, height) = (i64::from(line.ascent), i64::from(line.height));
    let widths: Vec<i64> = line.steps.iter().copied().map(i64::from).collect();
    let pens = pace.pens(&widths, extra)?;
    Some(match &line.letters {
        system::Letters::Dots(glyphs) => dotted_line(glyphs, &pens, ascent, height),
        system::Letters::Images(glyphs) => blended_line(glyphs, &pens, ascent, height),
        system::Letters::Lit(glyphs) => lit_line(glyphs, &pens, ascent, height),
    })
}

/// 埋め込みのビットマップを並べる。
///
/// # 契約
/// - 後: ペンの位置に並べたビットマップの点 (行の高さの外は除く) と、文字の範囲の背景 @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
fn dotted_line(glyphs: &[Dots], pens: &Pens, ascent: i64, height: i64) -> Laid {
    let mut set = BTreeSet::new();
    let (mut left, mut right) = (0i64, pens.end.0);
    for (bitmap, &(x, y)) in glyphs.iter().zip(&pens.at) {
        let from = x.saturating_add(i64::from(bitmap.left));
        let top = ascent.saturating_sub(i64::from(bitmap.top));
        let (before, width) = bitmap.inked();
        left = left.min(x.saturating_add(i64::from(before)));
        right = right.max(x.saturating_add(i64::from(before)).saturating_add(i64::from(width)));
        for (down, row) in (top..).zip(0..bitmap.height) {
            if (0..height).contains(&down) {
                for (across, column) in (from..).zip(0..bitmap.width) {
                    if bitmap.lit(sake_font::strike::Dot { x: column, y: row }) {
                        set.insert((across, y.saturating_add(down)));
                    }
                }
            }
        }
    }
    let span = pens.span(height);
    let back = Area { left, right: right.saturating_add(i64::from(pens.pairs)), ..span };
    Laid { end: pens.end, height, ascent, back, marks: Marks::Solid(set) }
}

/// 濃さの像を並べる。
///
/// # 契約
/// - 後: ペンの位置に並べたグリフの濃さ (行の高さの外は除く、重なる画素は文字の順に、色ごとの濃さの最大までの和を [`cleartype::folded`] にしたもの) と、文字の範囲の左右 1 画素とグリフの像の列を合わせた背景 (空の文字列は背景も無い) @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textpace::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
fn blended_line(glyphs: &[cleartype::Image], pens: &Pens, ascent: i64, height: i64) -> Laid {
    let mut blended: BTreeMap<(i64, i64), Levels> = BTreeMap::new();
    let span = pens.span(height);
    let (mut left, mut right) = (-1i64, pens.end.0.saturating_add(1));
    for (image, &(x, y)) in glyphs.iter().zip(&pens.at) {
        for ((column, row), levels) in image.lit() {
            let down = row.saturating_add(ascent);
            if (0..height).contains(&down) {
                let laid = blended.entry((x.saturating_add(column), y.saturating_add(down))).or_default();
                for (laid, level) in laid.iter_mut().zip(levels) {
                    *laid = laid.saturating_add(level).min(cleartype::FULL);
                }
                *laid = cleartype::folded(*laid);
            }
        }
        let (from, to) = image.columns();
        left = left.min(x.saturating_add(from));
        right = right.max(x.saturating_add(to));
    }
    let back = if glyphs.is_empty() { Area { left: 0, top: 0, right: 0, bottom: 0 } } else { Area { left, top: span.top, right: right.saturating_add(i64::from(pens.pairs)), bottom: span.bottom } };
    Laid { end: pens.end, height, ascent, back, marks: Marks::Blended(blended) }
}

/// 灯す画素の (列, 行) の列を並べる。
///
/// # 契約
/// - 後: ペンの位置に並べた画素 (行の高さの外は除く) と、文字の範囲の背景 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
fn lit_line(glyphs: &[Vec<(i64, i64)>], pens: &Pens, ascent: i64, height: i64) -> Laid {
    let mut set = BTreeSet::new();
    for (lit, &(x, y)) in glyphs.iter().zip(&pens.at) {
        for &(column, row) in lit {
            let down = row.saturating_add(ascent);
            if (0..height).contains(&down) {
                set.insert((x.saturating_add(column), y.saturating_add(down)));
            }
        }
    }
    Laid { end: pens.end, height, ascent, back: pens.span(height), marks: Marks::Solid(set) }
}
