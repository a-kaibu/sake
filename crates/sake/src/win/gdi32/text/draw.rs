//! GDI のテキスト描画: TextOutA と ExtTextOutA。選んだフォントがメモリのフォント
//! (AddFontMemResourceEx) のときの画素の規則は Windows 実機 (guest/gdidraw.golden) で測った:
//!
//! - 画素はグリフのアウトラインの走査変換 (textfont.rs)。文字の色で、クリップと面の範囲で切る。
//! - 揃え: TA_RIGHT なら x から幅を引き、TA_CENTER なら半分 (切り捨て) を引く。TA_BOTTOM なら
//!   y から高さを、TA_BASELINE なら上がりを引く。
//! - 不透明 (OPAQUE) なら文字の範囲 (x, y, 幅, 高さ) を先に背景の色で塗る。
//! - ExtTextOutA の ETO_OPAQUE は渡した矩形を背景で塗り (角はどちらの順でも)、ETO_CLIPPED は
//!   文字を矩形で切る。dx の列は文字ごとのペンの進みを取り替える。
//!
//! 機械のフォント (MS ゴシック) の TextOutA は ClearType で描く ([`super::cleartype`]、guest/textsys.golden): 画素の
//! 三色の濃さ (重なる文字は和) で文字の色と下の色を混ぜる。不透明の背景は、文字の範囲の左右を 1 画素ずつ広げた矩形と文字の像の列を
//! 合わせた幅で塗る。

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::draw::{Pixels, fill, paint, draw_target};
use crate::win::gdi32::entry::solid_raw;
use crate::win::gdi32::surface::{Area, Depth, Region, Rgb, from_raw, to_raw};
use super::cleartype::{self, Levels};
use super::font::Font;
use super::strike::Dots;
use super::ttf::Ttf;
use super::{memfont_extra, memfont_of, sysfont_of, system, system_codes, system_error, truetype};
use std::collections::{BTreeMap, BTreeSet};
use crate::win::gdi32::{Brush, Hgdi, SYSTEM_FONT};
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::{Reply, WinError};
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// GDI のテキスト描画の API。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "TextOutA", text_out_a),
    api!(Gdi32, "TextOutW", text_out_w),
    api!(Gdi32, "ExtTextOutA", ext_text_out_a),
];

/// 文字列のバイトを符号位置に (測ったのは ASCII)。
///
/// # 契約
/// - 拒む: ASCII (0x20 から 0x7E) でないバイトがあれば `None`
/// - 後: 符号位置の列
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<u32>>)]
fn cps_of(bytes: &[u8]) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    for &b in bytes {
        if !(0x20..=0x7E).contains(&b) {
            return None;
        }
        out.push(u32::from(b));
    }
    Some(out)
}

/// 文字ごとのペンの進み: dx の列があればその値、無ければ幅に文字の間隔を足したもの。
///
/// # 契約
/// - 前: `cps` は符号位置の列
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字ごとの進みの列
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&Ttf, &Font, &[u32], i64, Option<&[i32]>) -> Option<Vec<i64>>)]
fn advances(font: &Ttf, logical: &Font, cps: &[u32], extra: i64, dx: Option<&[i32]>) -> Option<Vec<i64>> {
    let mut out = Vec::new();
    for (at, &c) in cps.iter().enumerate() {
        if let Some(dx) = dx {
            out.push(i64::from(dx.get(at).copied().unwrap_or(0)));
        } else {
            let w = truetype::width(font, logical, c)?;
            out.push(memfont_extra(w, extra));
        }
    }
    Some(out)
}

/// 揃えを適用した描画の起点: (左上天揃えの x, y)。
///
/// # 契約
/// - 後: 右揃えは幅、中央は幅の半分、下は高さ、基線は上がりだけ戻った起点 @kani(gdi_text_aligned)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, i64, i64, i64, i64, i64) -> (i64, i64))]
const fn aligned(align: u32, x: i64, y: i64, width: i64, height: i64, ascent: i64) -> (i64, i64) {
    // TA_LEFT 0・TA_RIGHT 2・TA_CENTER 6、TA_TOP 0・TA_BOTTOM 8・TA_BASELINE 24。
    let x = match align & 6 {
        2 => x.wrapping_sub(width),
        6 => x.wrapping_sub(width.wrapping_div(2)),
        _ => x,
    };
    let y = match align & 0x18 {
        0x08 => y.wrapping_sub(height),
        0x18 => y.wrapping_sub(ascent),
        _ => y,
    };
    (x, y)
}

/// 文字の画素の決め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Smoothing {
    /// フォントの品質の通り。
    Font,
    /// 品質によらず、白黒の画素 (使えないコントロールの文字は、白黒の面に描いてから色を付けて写される)。
    Never,
}

/// テキスト描画の選択肢 (ExtTextOutA の拡張分)。
struct Opts {
    /// TextOutA か (選択肢が無い)。
    plain: bool,
    /// 背景で塗る矩形 (ETO_OPAQUE)。
    opaque: Option<Area>,
    /// 文字を切る矩形 (ETO_CLIPPED)。
    clip: Option<Area>,
    /// 文字ごとのペンの進み (dx の列)。
    dx: Option<Vec<i32>>,
    /// 文字の画素の決め方。
    smoothing: Smoothing,
}

/// 文字の画素の印。位置は起点 (左端・上端) から数える。
enum Marks {
    /// 文字の色で書く画素。
    Solid(BTreeSet<(i64, i64)>),
    /// 三色の濃さで混ぜる画素 (重なる文字は色ごとの濃さの和)。
    Blended(BTreeMap<(i64, i64), Levels>),
}

/// 描く文字列。
enum Text {
    /// A の関数のバイト。
    Ansi(Vec<u8>),
    /// W の関数の UTF-16 の単位。
    Wide(Vec<u16>),
}

/// 並べた文字列。
struct Laid {
    /// 文字の進みの和。
    width: i64,
    /// 行の高さ。
    height: i64,
    /// 行の上の高さ。
    ascent: i64,
    /// 不透明の背景の左端と右端 (起点から)。
    back: (i64, i64),
    /// 文字の画素。
    marks: Marks,
}

/// メモリのフォントの文字列を並べる。
///
/// # 契約
/// - 前: `cps` は符号位置の列。`opts` の `dx` は文字の数の列か `None`
/// - 拒む: 大きさの決まらないフォント、和の溢れ、走査変換できないグリフなら `End`
/// - 後: 文字ごとの進みで並べたグリフの画素 (行の範囲の外は除く) と、文字の範囲の背景。ClearType の品質で [`Smoothing::Font`] なら [`blended_line`] の並び @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&str, &Ttf, &Font, &[u32], i64, &Opts) -> Result<Laid, End>)]
fn memory_line(api: &'static str, ttf: &Ttf, logical: &Font, cps: &[u32], extra: i64, opts: &Opts) -> Result<Laid, End> {
    let unsized_font = || unsupported(api, Gdi32Case::FontSizeUndetermined);
    let adv = advances(ttf, logical, cps, extra, opts.dx.as_deref()).ok_or_else(unsized_font)?;
    let width = adv.iter().try_fold(0i64, |a, &b| a.checked_add(b)).ok_or(unsupported(api, Gdi32Case::TooWide))?;
    let m = truetype::metrics(ttf, logical).ok_or_else(unsized_font)?;
    let height = m.first().copied().unwrap_or(0);
    let ascent = m.get(1).copied().unwrap_or(0);
    if opts.smoothing == Smoothing::Font && system::CLEARTYPE_QUALITIES.contains(&logical.quality()) {
        let z = truetype::sized(ttf, logical).ok_or_else(unsized_font)?;
        let mut glyphs = Vec::with_capacity(cps.len());
        for (&c, step) in cps.iter().zip(adv) {
            glyphs.push((step, truetype::glyph_image(ttf, &z, c).ok_or(unsupported(api, Gdi32Case::GlyphNotScanConvertible))?));
        }
        return blended_line(&glyphs, ascent, height).ok_or(unsupported(api, Gdi32Case::TooWide));
    }
    let mut set = BTreeSet::new();
    if !cps.is_empty() {
        let z = truetype::sized(ttf, logical).ok_or_else(unsized_font)?;
        let (lo, hi) = truetype::clip_rows(&z);
        let mut pen = 0i64;
        for (&c, step) in cps.iter().zip(adv) {
            let px = truetype::glyph_pixels(ttf, logical, &z, c).ok_or(unsupported(api, Gdi32Case::GlyphNotScanConvertible))?;
            for (i, j) in px {
                if (lo..hi).contains(&j) {
                    set.insert((pen.wrapping_add(i), ascent.wrapping_sub(j).wrapping_sub(1)));
                }
            }
            pen = pen.wrapping_add(step);
        }
    }
    Ok(Laid { width, height, ascent, back: (0, width), marks: Marks::Solid(set) })
}

/// 機械のフォントの文字列を並べる。
///
/// # 契約
/// - 拒む: 文字の間隔が 0 でないか、[`system::line`] の拒むもの、和の溢れなら `End`
/// - 後: 送り幅で並べた [`dotted_line`] か [`blended_line`] の並び @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Gdi, &str, system::SystemFace, &Font, &[u32], i32) -> Result<Laid, End>)]
fn system_text(gdi: &Gdi, api: &'static str, face: system::SystemFace, logical: &Font, cps: &[u32], extra: i32) -> Result<Laid, End> {
    if extra != 0 {
        return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
    }
    let line = system::line(&gdi.system, face, logical, cps).map_err(|error| system_error(api, error))?;
    arranged(line).ok_or(unsupported(api, Gdi32Case::TooWide))
}

/// 機械のフォントの文字の並び `line` を、画素の決め方ごとに並べる。
///
/// # 契約
/// - 拒む: 進みの和が溢れれば `None`
/// - 後: [`dotted_line`]・[`blended_line`]・[`lit_line`] の並び @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows) @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(system::Line) -> Option<Laid>)]
fn arranged(line: system::Line) -> Option<Laid> {
    let (ascent, height) = (i64::from(line.ascent), i64::from(line.height));
    match line.letters {
        system::Letters::Dots(glyphs) => dotted_line(&glyphs, ascent, height),
        system::Letters::Images(glyphs) => {
            let glyphs: Vec<(i64, cleartype::Image)> = glyphs.into_iter().map(|(step, image)| (i64::from(step), image)).collect();
            blended_line(&glyphs, ascent, height)
        }
        system::Letters::Lit(glyphs) => lit_line(&glyphs, ascent, height),
    }
}

/// 文字ごとの (進み, 埋め込みのビットマップ) を並べる。
///
/// # 契約
/// - 拒む: 進みの和が溢れれば `None`
/// - 後: 進みで並べたビットマップの点 (行の高さの外は除く) と、文字の範囲とビットマップの列を合わせた背景 @test(sake::guests textstrike::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[(i32, Dots)], i64, i64) -> Option<Laid>)]
fn dotted_line(glyphs: &[(i32, Dots)], ascent: i64, height: i64) -> Option<Laid> {
    let mut set = BTreeSet::new();
    let (mut pen, mut left, mut right) = (0i64, 0i64, 0i64);
    for (step, bitmap) in glyphs {
        let from = pen.saturating_add(i64::from(bitmap.left));
        let top = ascent.saturating_sub(i64::from(bitmap.top));
        for (y, row) in (top..).zip(0..bitmap.height) {
            if (0..height).contains(&y) {
                for (x, column) in (from..).zip(0..bitmap.width) {
                    if bitmap.lit(column, row) {
                        set.insert((x, y));
                    }
                }
            }
        }
        left = left.min(from);
        right = right.max(from.saturating_add(i64::from(bitmap.width)));
        pen = pen.checked_add(i64::from(*step))?;
    }
    Some(Laid { width: pen, height, ascent, back: (0, pen), marks: Marks::Solid(set) })
}

/// 文字ごとの (進み, 濃さの像) を並べる。
///
/// # 契約
/// - 拒む: 進みの和が溢れれば `None`
/// - 後: 進みで並べたグリフの濃さ (行の高さの外は除く、重なる画素は色ごとの濃さの和で、最大を超えない) と、文字の範囲の左右 1 画素とグリフの像の列を合わせた背景 (空の文字列は背景も無い) @test(sake::guests textsys::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[(i64, cleartype::Image)], i64, i64) -> Option<Laid>)]
fn blended_line(glyphs: &[(i64, cleartype::Image)], ascent: i64, height: i64) -> Option<Laid> {
    let mut blended: BTreeMap<(i64, i64), Levels> = BTreeMap::new();
    let (mut pen, mut left, mut right) = (0i64, -1i64, 0i64);
    for (step, image) in glyphs {
        for ((column, row), levels) in image.lit() {
            let y = row.saturating_add(ascent);
            if (0..height).contains(&y) {
                let laid = blended.entry((pen.saturating_add(column), y)).or_default();
                for (laid, level) in laid.iter_mut().zip(levels) {
                    *laid = laid.saturating_add(level).min(cleartype::FULL);
                }
            }
        }
        let (from, to) = image.columns();
        left = left.min(pen.saturating_add(from));
        right = right.max(pen.saturating_add(to));
        pen = pen.checked_add(*step)?;
    }
    let back = if glyphs.is_empty() { (0, 0) } else { (left, right.max(pen.saturating_add(1))) };
    Some(Laid { width: pen, height, ascent, back, marks: Marks::Blended(blended) })
}

/// 機械のフォントの文字列を、平滑化しない 8 ビットの DIB へ並べる。
///
/// # 契約
/// - 拒む: 文字の間隔が 0 でなければ `UnmeasuredWideFont`、[`system::bilevel::line`] の拒むもの、和の溢れなら `End`
/// - 後: 送り幅で並べたグリフの画素 (行の高さの外は除く) と、文字の範囲の背景 @test(sake::guests widefont_matches_japanese_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Gdi, &str, system::SystemFace, &Font, &[u32], i32) -> Result<Laid, End>)]
fn bilevel_text(gdi: &Gdi, api: &'static str, face: system::SystemFace, logical: &Font, cps: &[u32], extra: i32) -> Result<Laid, End> {
    if extra != 0 {
        return Err(unsupported(api, Gdi32Case::UnmeasuredWideFont));
    }
    let line = system::bilevel::line(&gdi.system, face, logical, cps).map_err(|error| system_error(api, error))?;
    arranged(line).ok_or(unsupported(api, Gdi32Case::TooWide))
}

/// 文字ごとの (進み, 灯す画素) を並べる。
///
/// # 契約
/// - 拒む: 進みの和が溢れれば `None`
/// - 後: 進みで並べた画素 (行の高さの外は除く) と、文字の範囲の背景 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&[(i32, Vec<(i64, i64)>)], i64, i64) -> Option<Laid>)]
fn lit_line(glyphs: &[(i32, Vec<(i64, i64)>)], ascent: i64, height: i64) -> Option<Laid> {
    let mut set = BTreeSet::new();
    let mut pen = 0i64;
    for (step, lit) in glyphs {
        for &(column, row) in lit {
            let y = row.saturating_add(ascent);
            if (0..height).contains(&y) {
                set.insert((pen.saturating_add(column), y));
            }
        }
        pen = pen.checked_add(i64::from(*step))?;
    }
    Some(Laid { width: pen, height, ascent, back: (0, pen), marks: Marks::Solid(set) })
}

/// W の関数の文字列の単位 `units` を、`depth` の画素の面へ、選んだフォントで並べる。
///
/// # 契約
/// - 拒む: 機械のフォントでないか、8 ビットの画素でないなら `UnmeasuredWideFont`、[`bilevel_text`] の拒むものなら `End`
/// - 後: 単位ごとの文字の並び @test(sake::guests widefont_matches_japanese_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32, &[u16], i32, Depth) -> Result<Laid, End>)]
fn laid_wide(gdi: &Gdi, api: &'static str, dc: u32, units: &[u16], extra: i32, depth: Depth) -> Result<Laid, End> {
    match (sysfont_of(gdi, dc), depth) {
        (Some((face, logical)), Depth::Indexed8) => {
            let cps: Vec<u32> = units.iter().copied().map(u32::from).collect();
            bilevel_text(gdi, api, face, logical, &cps, extra)
        }
        (None, _) | (Some(_), Depth::Indexed1 | Depth::Indexed4 | Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32) => Err(unsupported(api, Gdi32Case::UnmeasuredWideFont)),
    }
}

/// 文字列のバイト `text` を、選んだフォントで並べる。
///
/// # 契約
/// - 拒む: メモリのフォントでも機械のフォントでもないフォント、機械のフォントの ExtTextOutA (`dx` か矩形の選択肢の組は測っていない) は `DrawNonMemoryFont`、
///   メモリのフォントの ASCII でない文字、機械のフォントの [`super::system_codes`] の拒む文字、[`memory_line`] と [`system_text`] の拒むものなら `End`
/// - 後: 選んだフォントの並び。機械のフォントは SHIFTJIS_CHARSET なら 932 のバイト、他は ASCII @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32, &[u8], i32, &Opts) -> Result<Laid, End>)]
fn laid(gdi: &Gdi, api: &'static str, dc: u32, text: &[u8], extra: i32, opts: &Opts) -> Result<Laid, End> {
    if let Some((ttf, logical)) = memfont_of(gdi, dc) {
        return memory_line(api, ttf, logical, &cps_of(text).ok_or(unsupported(api, Gdi32Case::NonAsciiChar))?, i64::from(extra), opts);
    }
    let Some((face, logical)) = sysfont_of(gdi, dc).filter(|_| opts.plain) else { return Err(unsupported(api, Gdi32Case::DrawNonMemoryFont)) };
    system_text(gdi, api, face, logical, &system_codes(api, face, logical, text)?, extra)
}

/// 三色の濃さで混ぜた画素の値。
///
/// # 契約
/// - 拒む: 24 ビットと 32 ビットの他の画素は測っていないので `SystemTextDepth`
/// - 後: [`cleartype::mix`] で混ぜた色の生の画素 (32 ビットの上の 8 ビットは 0) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 画素の値はどの値でも (色にして混ぜるだけ)
#[flux_rs::spec(fn(&str, &Pixels, Rgb, u32, [u8; 3]) -> Result<u32, End>)]
fn blended(api: &'static str, pixels: &Pixels, ink: Rgb, old: u32, levels: Levels) -> Result<u32, End> {
    let refuse = || unsupported(api, Gdi32Case::SystemTextDepth);
    let depth = pixels.layout().depth();
    match depth {
        Depth::Rgb24 | Depth::Rgb32 => {}
        Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb555 | Depth::Rgb565 => return Err(refuse()),
    }
    let under = from_raw(old, depth, pixels.palette()).ok_or_else(refuse)?;
    to_raw(cleartype::mix(ink, under, levels), depth, pixels.palette()).ok_or_else(refuse)
}

/// 文字の画素の印 `marks` を、起点 `(ox, oy)` (装置の座標) に色 `color` で、`clip` の中だけに書く。
///
/// # 契約
/// - 拒む: 色が表せない、画素を読み書きできない、[`blended`] の拒むものなら `End`
/// - 後: 印の画素を色で書くか混ぜる。他の画素は変えない @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の矩形を書いた後で止まる
///
/// 篩型で絞らない: 座標はどの値でも (clip で切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Pixels, &Region, &Marks, (i64, i64), Rgb) -> Result<(), End>)]
fn ink(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, pixels: &Pixels, clip: &Region, marks: &Marks, (ox, oy): (i64, i64), color: Rgb) -> Result<(), End> {
    let raw = solid_raw(color, pixels.layout().depth(), pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    // クリップの矩形ごとに、灯す画素だけ書く。
    let on = |bounds: &Area, (px, py): (i64, i64)| {
        let (px, py) = (px.wrapping_add(ox), py.wrapping_add(oy));
        px >= bounds.left && px < bounds.right && py >= bounds.top && py < bounds.bottom
    };
    for bounds in clip.areas() {
        let reached = match marks {
            Marks::Solid(set) => set.iter().any(|at| on(bounds, *at)),
            Marks::Blended(map) => map.keys().any(|at| on(bounds, *at)),
        };
        if !reached {
            continue;
        }
        paint(ctx, pixels, *bounds, |px, py, old| {
            let at = (i64::from(px).wrapping_sub(ox), i64::from(py).wrapping_sub(oy));
            match marks {
                Marks::Solid(set) => Ok(if set.contains(&at) { raw } else { old }),
                Marks::Blended(map) => map.get(&at).map_or(Ok(old), |levels| blended(api, pixels, color, old, *levels)),
            }
        })?;
    }
    Ok(())
}

/// テキスト描画の本体: TextOutA と ExtTextOutA の共通。
///
/// # 契約
/// - 前: `opts.dx` は文字の数の列か `None`
/// - 拒む: 画素を読み書きできない、色が表せない、[`laid`]・[`laid_wide`]・[`blended`] の拒むものなら `End`
/// - 後: 不透明なら矩形 (ExtTextOutA なら渡した矩形、TextOutA なら文字の範囲) を背景で塗り、文字の画素を文字の色で書くか混ぜる。TA_UPDATECP なら左揃えは右端・右揃えは左端へペンの位置を移す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った後で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), &Text, &Opts) -> Result<(), End>)]
fn draw_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc_handle: u32, at: (i64, i64), text: &Text, opts: &Opts) -> Result<(), End> {
    let (attributes, dx0, dy0, dx1, dy1) = {
        let state = dc_ref_of(ctx.dll(), api, dc_handle)?;
        let (dx0, dy0) = state.device(0, 0);
        let (dx1, dy1) = state.device(1, 1);
        (state.attributes, dx0, dy0, dx1, dy1)
    };
    let target = draw_target(ctx, api, dc_handle)?;
    let Laid { width, height, ascent, back, marks } = match text {
        Text::Ansi(bytes) => laid(ctx.dll(), api, dc_handle, bytes, attributes.extra, opts)?,
        Text::Wide(units) => laid_wide(ctx.dll(), api, dc_handle, units, attributes.extra, target.pixels.layout().depth())?,
    };
    let align = attributes.align;

    // TA_UPDATECP: 現在の位置から描いて進める (guest/textsys.golden)。
    let (x, y) = if align & 1 != 0 {
        (i64::from(attributes.position[0]), i64::from(attributes.position[1]))
    } else {
        at
    };
    let line = y;
    let (x, y) = aligned(align, x, y, width, height, ascent);
    // 装置の座標に (原点のずれだけ。拡大は測っていない)。
    if dx1.wrapping_sub(dx0) != 1 || dy1.wrapping_sub(dy0) != 1 {
        return Err(unsupported(api, Gdi32Case::TextToScaledDevice));
    }
    let moved = |area: Area| Area { left: area.left.wrapping_add(dx0), top: area.top.wrapping_add(dy0), right: area.right.wrapping_add(dx0), bottom: area.bottom.wrapping_add(dy0) };
    let (ox, oy) = (x.wrapping_add(dx0), y.wrapping_add(dy0));

    let clip = match opts.clip {
        Some(area) => target.clip.intersect_region(&Region::rect(moved(area))),
        None => target.clip.clone(),
    };
    let color = Rgb::from_colorref(attributes.text).ok_or(unsupported(api, Gdi32Case::PaletteTextColor))?;

    // 不透明: 背景の色で塗る。ExtTextOutA なら渡した矩形、TextOutA なら文字の範囲。
    let fill_area = match opts.opaque {
        Some(area) => Some(area),
        None if attributes.mode == 2 => Some(Area { left: x.wrapping_add(back.0), top: y, right: x.wrapping_add(back.1), bottom: y.wrapping_add(height) }),
        None => None,
    };
    if let Some(area) = fill_area {
        let back = Rgb::from_colorref(attributes.background).ok_or(unsupported(api, Gdi32Case::PaletteBackgroundColor))?;
        fill(ctx, api, &target, moved(area), Brush::Solid(back), crate::win::gdi32::draw::PATCOPY)?;
    }

    ink(ctx, api, &target.pixels, &clip, &marks, (ox, oy), color)?;

    // TA_UPDATECP なら位置を進める (論理の座標)。
    if align & 1 != 0 {
        // 左揃えは右端へ、右揃えは左端へ、中央は動かない。縦は揃えに依らず動かない。
        let nx = match align & 6 {
            0 => x.wrapping_add(width),
            2 => x,
            _ => i64::from(attributes.position[0]),
        };
        if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc_handle)) {
            state.attributes.position = [i32::try_from(nx).unwrap_or(0), i32::try_from(line).unwrap_or(0)];
        }
    }
    Ok(())
}

/// 選んだフォントで並べた文字列の、幅・行の高さ・行の上の高さ (user32 のコントロールの文字の置き方)。
///
/// # 契約
/// - 拒む: [`laid`] の拒むものなら `End`
/// - 後: 文字の進みの和と、行の高さと上の高さ @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (並べるだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32, &[u8]) -> Result<(i64, i64, i64), End>)]
pub(in crate::win::gdi32) fn label_size(gdi: &Gdi, api: &'static str, dc: u32, text: &[u8]) -> Result<(i64, i64, i64), End> {
    let line = laid(gdi, api, dc, text, 0, &Opts { plain: true, opaque: None, clip: None, dx: None, smoothing: Smoothing::Font })?;
    Ok((line.width, line.height, line.ascent))
}

/// 文字列を、左上 `(x, y)` に、背景を塗らずに色 `color` で描く (user32 のコントロールの文字)。
///
/// # 契約
/// - 拒む: [`laid`]・[`draw_target`]・[`ink`] の拒むものなら `End`
/// - 後: 文字の画素だけを書く @test(sake::guests dxmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 座標はどの値でも (clip で切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i64, i64), &[u8], Rgb, Smoothing) -> Result<(), End>)]
pub(in crate::win::gdi32) fn label(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, at: (i64, i64), text: &[u8], color: Rgb, smoothing: Smoothing) -> Result<(), End> {
    let line = laid(ctx.dll(), api, dc, text, 0, &Opts { plain: true, opaque: None, clip: None, dx: None, smoothing })?;
    let target = draw_target(ctx, api, dc)?;
    ink(ctx, api, &target.pixels, &target.clip, &line.marks, at, color)
}

/// 描く文字列のバイト。
///
/// # 契約
/// - 拒む: 描けるフォント (メモリのフォントか機械のフォント) でないか、読めない文字列なら End
/// - 後: 長さの分のバイト (長さ 0 は読まない)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<Vec<u8>, End>)]
fn drawn_bytes(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, text: u32, len: u32) -> Result<Vec<u8>, End> {
    if memfont_of(ctx.dll(), dc).is_none() && sysfont_of(ctx.dll(), dc).is_none() {
        return Err(unsupported(api, Gdi32Case::DrawNonMemoryFont));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)
}

/// TextOutA が長さで決める道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextLength {
    /// 上位のビットが立った長さ (負の長さ)。
    Negative,
    /// 長さ 0 で、ビットマップを選んだメモリ DC が SYSTEM_FONT か DEFAULT_GUI_FONT を選んでいる: 何も読まず TRUE。
    Skip,
    /// 文字列を読んで描く (長さ 0 でも、他のフォントはメモリのフォントかを確かめる)。
    Draw,
}

/// TextOutA の長さの道を決める。`stock_memory_dc` はビットマップを選んだメモリ DC が SYSTEM_FONT か
/// DEFAULT_GUI_FONT を選んでいるか。
///
/// 篩型で絞らない: 長さはゲストが渡す 32 ビットの全ての値をとる
///
/// # 契約
/// - 後: 上位のビットが立てば Negative、長さ 0 で `stock_memory_dc` なら Skip、他は Draw @test(sake::guests gditextzero::the_default_host_matches_windows)
#[flux_rs::sig(fn(u32, bool) -> TextLength)]
pub(crate) const fn text_length(len: u32, stock_memory_dc: bool) -> TextLength {
    if len & 0x8000_0000 != 0 {
        TextLength::Negative
    } else if len == 0 && stock_memory_dc {
        TextLength::Skip
    } else {
        TextLength::Draw
    }
}

/// GDI の TextOutA: 文字列を描く。
///
/// 実機で測った規則 (guest/gdidraw.golden): NULL の DC は ERROR_INVALID_HANDLE で FALSE。
/// メモリ DC の SYSTEM_FONT と DEFAULT_GUI_FONT は長さ 0 なら、描かず、位置・フォント・最後のエラーを変えずに TRUE
/// (guest/gditextzero.golden)。文字列が NULL でもよい。既存のメモリフォントでの描画とは分ける。
///
/// # 契約
/// - 前: 長さが正なら `text` に長さの分だけゲストのメモリがある
/// - 拒む: 埋め込みビットマップの大きさの機械のフォントは [`super::strike_draw::text_out`] の拒むもの。他は上記の長さ 0 のほかは、メモリのフォントでも機械のフォントでもないフォント、[`laid`] の拒む文字と形、負の長さ、読めない文字列、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。上記の長さ 0 は何も変えず TRUE。それ以外の対応範囲は文字列を描いて TRUE (埋め込みビットマップの大きさの機械のフォントは像の点を置く)。成功で最後のエラーは、機械のフォントの空でない文字列なら 0、他は変えない @test(sake::guests gdidraw::the_default_host_matches_windows) @test(sake::guests gditextzero::the_default_host_matches_windows) @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests textsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, text, len): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "TextOutA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    const DEFAULT_GUI_FONT: u32 = 17;
    let gdi = ctx.dll();
    let stock_memory_dc = gdi.dc_ref(Hgdi(dc)).is_some_and(|state| {
        state.bitmap().is_some() && (gdi.stock(SYSTEM_FONT) == Some(state.font) || gdi.stock(DEFAULT_GUI_FONT) == Some(state.font))
    });
    match text_length(len, stock_memory_dc) {
        TextLength::Negative => return Err(unsupported(API, Gdi32Case::NegativeLength)),
        // 文字列も画素も読まず、最後のエラーや DC の状態に触れない。
        TextLength::Skip => return Ok(Reply::Return(1)),
        TextLength::Draw => {}
    }
    let bytes = drawn_bytes(ctx, API, dc, text, len)?;
    let system = sysfont_of(ctx.dll(), dc).is_some();
    let empty = bytes.is_empty();
    draw_text(ctx, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &Text::Ansi(bytes), &Opts { plain: true, opaque: None, clip: None, dx: None, smoothing: Smoothing::Font })?;
    // 機械のフォントで文字を描くと最後のエラーが 0 になる (guest/textsys.golden。空の文字列では変わらない)。
    if system && !empty {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(1))
}

/// GDI の TextOutW: UTF-16 の文字列を描く (体験版 47d8 は 1 文字ずつ、64 画素の「ＭＳ ゴシック」を 8 ビットの DIB に描いて字の形を取る)。
///
/// # 契約
/// - 拒む: DC でないハンドル、負の長さ、空の文字列 (`UnmeasuredWideFont`)、読めない文字列、[`draw_text`] の拒むものなら `End`
/// - 後: 文字を平滑化せずに描いて TRUE。不透明なら文字の範囲を先に背景の色で塗る。最後のエラーは 0 @test(sake::guests widefont_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn text_out_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, text, len): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "TextOutW";
    dc_ref_of(ctx.dll(), API, dc)?;
    let units = super::outline::wide_text(ctx, API, text, len)?;
    draw_text(ctx, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &Text::Wide(units), &Opts { plain: true, opaque: None, clip: None, dx: None, smoothing: Smoothing::Font })?;
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(1))
}

/// GDI の ExtTextOutA: 選択肢つきで文字列を描く。
///
/// 実機で測った規則 (guest/gdidraw.golden): ETO_OPAQUE (2) は渡した矩形を背景の色で塗り
/// (角はどちらの順でも入れ替えて塗る)、ETO_CLIPPED (4) は文字を矩形で切る。
/// dx の列は文字ごとのペンの進み。
///
/// # 契約
/// - 前: `text` に長さの分だけゲストのメモリがある。`dx` が NULL でなければ文字の数の INT がある
/// - 拒む: メモリのフォントでないフォント、ASCII でない文字、読めない文字列か矩形か dx、測っていない選択肢、拡大のある装置、走査変換できないグリフなら `End`
/// - 後: 選択肢に従って文字列を描いて TRUE。最後のエラーは変えない @test(sake::guests gdidraw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。描きかけで止まることがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn ext_text_out_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, options, rect, text, len, dx): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ExtTextOutA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if options & !6 != 0 {
        return Err(unsupported(API, Gdi32Case::OtherTextOutOptions));
    }
    let bytes = drawn_bytes(ctx, API, dc, text, len)?;
    // 矩形: 角はどちらの順でも入れ替える (実機で測った)。
    let area = if rect == 0 {
        None
    } else {
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(rect), 16).or_unsupported(API, Gdi32Case::UnreadableRectangle)?;
        let v: Vec<i64> = bytes.as_chunks::<4>().0.iter().map(|w| i64::from(i32::from_le_bytes(*w))).collect();
        let (l, r) = (v.first().copied().unwrap_or(0).min(v.get(2).copied().unwrap_or(0)), v.first().copied().unwrap_or(0).max(v.get(2).copied().unwrap_or(0)));
        let (t, b) = (v.get(1).copied().unwrap_or(0).min(v.get(3).copied().unwrap_or(0)), v.get(1).copied().unwrap_or(0).max(v.get(3).copied().unwrap_or(0)));
        Some(Area { left: l, top: t, right: r, bottom: b })
    };
    let opaque = if options & 2 != 0 { area } else { None };
    let clipped = if options & 4 != 0 { area } else { None };
    // dx の列。
    let dxs = if dx == 0 {
        None
    } else {
        let bytes = abi::read_vec(ctx.core().process, ctx.env(), Va::new(dx), usize::try_from(len).unwrap_or_default().saturating_mul(4)).or_unsupported(API, Gdi32Case::UnreadableDx)?;
        Some(bytes.as_chunks::<4>().0.iter().map(|w| i32::from_le_bytes(*w)).collect::<Vec<i32>>())
    };
    draw_text(ctx, API, dc, (i64::from(x.cast_signed()), i64::from(y.cast_signed())), &Text::Ansi(bytes), &Opts { plain: false, opaque, clip: clipped, dx: dxs, smoothing: Smoothing::Font })?;
    Ok(Reply::Return(1))
}

#[cfg(kani)]
mod proofs;
