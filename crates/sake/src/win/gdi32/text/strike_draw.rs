//! 埋め込みビットマップの字 ([`super::strike`]) を DC に描く: 機械のフォントの TextOutA と、user32 のコントロールの文字。
//!
//! Windows 実機 (guest/strikes.golden): 像の点を文字の色でそのまま置く (濃淡は付かない)。不透明 (OPAQUE) なら先に行の範囲を
//! 背景の色で塗る。

use super::font::Font;
use super::system::{self, Line, LineError, SystemFace};
use super::strike::StrikeError;
use super::{sysfont_of, system_error};
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::Gdi32Case;
use crate::win::ctx::Ctx;
use crate::win::gdi32::api::dc_ref_of;
use crate::win::gdi32::draw::{PATCOPY, Target, draw_target, fill, paint};
use crate::win::gdi32::surface::{Area, Rgb, to_raw};
use crate::win::gdi32::{Brush, Gdi, Hgdi, Life, Object};
use crate::win::kernel32::codepage::drawn_japanese;
use crate::win::{Reply, state};

/// SHIFTJIS_CHARSET。
const SHIFTJIS_CHARSET: u8 = 0x80;
/// OPAQUE。
const OPAQUE: u32 = 2;

/// 一行を並べられない理由を API の拒否にする。
///
/// # 契約
/// - 後: 寸法の理由は [`system_error`]、像の大きさが無いなら GlyphWithoutStrike、文字の像が無いなら MissingStrikeGlyph、読めないなら UnreadableStrike
/// - 変える: なし
/// - 失敗: 何も変えない
fn line_error(api: &'static str, error: LineError) -> End {
    match error {
        LineError::System(error) => system_error(api, error),
        LineError::Strike(StrikeError::NoStrike) => unsupported(api, Gdi32Case::GlyphWithoutStrike),
        LineError::Strike(StrikeError::NoGlyph) => unsupported(api, Gdi32Case::MissingStrikeGlyph),
        LineError::Strike(StrikeError::Unreadable) => unsupported(api, Gdi32Case::UnreadableStrike),
    }
}

/// DC `dc` に選んだフォントが、その大きさの埋め込みビットマップを持つ機械のフォントなら、その面と論理フォント。
///
/// # 契約
/// - 拒む: 機械のフォントでないか、大きさが決まらないか、その大きさの像が無ければ `None`
/// - 後: 面と論理フォント @test(sake::guests strikes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, u32) -> Option<(SystemFace, &Font)>)]
pub(super) fn strike_font(gdi: &Gdi, dc: u32) -> Option<(SystemFace, &Font)> {
    let (face, logical) = sysfont_of(gdi, dc)?;
    system::strike_line(&gdi.system, face, logical, &[]).ok()?;
    Some((face, logical))
}

/// 機械のフォントの埋め込みビットマップの TextOutA ([`strike_font`] が選んだ DC)。
///
/// # 契約
/// - 前: DC のフォントは [`strike_font`] の拒まないもの @caller
/// - 拒む: SHIFTJIS_CHARSET でないフォント、932 で読めない文字列、文字の間隔・揃えを変えた DC、拡大のある装置、面に無い文字、表せない色なら `End`
/// - 後: 不透明なら行の範囲を背景の色で塗り、932 の文字の像を文字の色で置いて TRUE。最後のエラーは変えない @test(sake::guests strikes::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i32, i32), (u32, u32)) -> Result<Reply, End>)]
pub(super) fn text_out(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, at: (i32, i32), (text, len): (u32, u32)) -> Result<Reply, End> {
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    let bytes = if len == 0 { Vec::new() } else { abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)? };
    let (face, logical) = strike_font(ctx.dll(), dc).ok_or(state("埋め込みビットマップのフォントが無い"))?;
    if logical.charset() != SHIFTJIS_CHARSET {
        return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
    }
    let units = units_of(api, logical, &bytes)?;
    let line = laid(ctx.dll(), api, face, logical, &units)?;
    let attributes = dc_ref_of(ctx.dll(), api, dc)?.attributes;
    if attributes.extra != 0 || attributes.align != 0 {
        return Err(unsupported(api, Gdi32Case::StrikeTextState));
    }
    let color = |value: u32, case: Gdi32Case| Rgb::from_colorref(value).ok_or(unsupported(api, case));
    let (ink, back) = (color(attributes.text, Gdi32Case::PaletteTextColor)?, color(attributes.background, Gdi32Case::PaletteBackgroundColor)?);
    put(ctx, api, dc, at, &line, ink, (attributes.mode == OPAQUE).then_some(back))?;
    Ok(Reply::Return(TRUE))
}

/// 機械のフォント `logical` で描くか測るバイト列の UTF-16 の文字。
///
/// # 契約
/// - 拒む: 制御文字は ControlCharacter、SHIFTJIS_CHARSET でないフォントの 0x80 以上のバイトは NonAsciiCharacter
/// - 後: ASCII はそのままの文字、SHIFTJIS_CHARSET は 932 の文字 (文字の無い組は U+30FB) @test(sake::guests strikes::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&str, &Font, &[u8]) -> Result<Vec<u16>, End>)]
pub(super) fn units_of(api: &'static str, logical: &Font, bytes: &[u8]) -> Result<Vec<u16>, End> {
    if bytes.iter().any(|byte| byte.is_ascii_control()) {
        return Err(unsupported(api, Gdi32Case::ControlCharacter));
    }
    if logical.charset() != SHIFTJIS_CHARSET && !bytes.is_ascii() {
        return Err(unsupported(api, Gdi32Case::NonAsciiCharacter));
    }
    drawn_japanese(bytes).ok_or(state("置き換える 932 の変換が失敗した"))
}

/// UTF-16 の文字の並びを面の埋め込みビットマップで一行に並べる。
///
/// # 契約
/// - 拒む: [`line_error`] の理由
/// - 後: 並べた行
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&Gdi, &str, SystemFace, &Font, &[u16]) -> Result<Line, End>)]
fn laid(gdi: &Gdi, api: &'static str, face: SystemFace, logical: &Font, units: &[u16]) -> Result<Line, End> {
    let mut codes = Vec::with_capacity(units.len());
    for &unit in units {
        codes.push(u32::from(unit));
    }
    system::strike_line(&gdi.system, face, logical, &codes).map_err(|error| line_error(api, error))
}

/// フォント `font` で UTF-16 の文字の並び `units` を並べた行 (コントロールの文字の置き場所を決めるため)。
///
/// # 契約
/// - 拒む: 機械のフォントの面に結ばないフォントは DrawNonMemoryFont、他は [`line_error`] の理由
/// - 後: 並べた行 @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&Gdi, &str, Hgdi, &[u16]) -> Result<Line, End>)]
pub(crate) fn font_line(gdi: &Gdi, api: &'static str, font: Hgdi, units: &[u16]) -> Result<Line, End> {
    match gdi.get(font) {
        Some(Object::Font(logical, Life::Live)) => match logical.bound {
            super::font::Bound::System(face) => laid(gdi, api, face, logical, units),
            super::font::Bound::Nothing | super::font::Bound::Memory(_) => Err(unsupported(api, Gdi32Case::DrawNonMemoryFont)),
        },
        _ => Err(unsupported(api, Gdi32Case::DrawNonMemoryFont)),
    }
}

/// 行 `line` を DC の論理の点 `at` (行の左上) に色 `ink` で置く。`back` があれば先に行の範囲をその色で塗る。
///
/// # 契約
/// - 拒む: 拡大のある装置、描けない面、表せない色なら `End`
/// - 後: 面と clip の中の行の範囲を塗り、灯った点を文字の色にした @test(sake::guests strikes::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 塗った後で止まる
///
/// 篩型で絞らない: 位置はどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, (i32, i32), &Line, Rgb, Option<Rgb>) -> Result<(), End>)]
pub(crate) fn put(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, (x, y): (i32, i32), line: &Line, ink: Rgb, back: Option<Rgb>) -> Result<(), End> {
    let target = draw_target(ctx, api, dc)?;
    let (left, top) = target.dc.device(x, y);
    if target.dc.device(x.wrapping_add(1), y.wrapping_add(1)) != (left.wrapping_add(1), top.wrapping_add(1)) {
        return Err(unsupported(api, Gdi32Case::TextToScaledDevice));
    }
    if let Some(back) = back {
        fill(ctx, api, &target, Area::at(left, top, i64::from(line.width), i64::from(line.height)), Brush::Solid(back), PATCOPY)?;
    }
    let raw = to_raw(ink, target.pixels.layout().depth(), target.pixels.palette()).ok_or(unsupported(api, Gdi32Case::DibEmptyColorTable))?;
    draw_dots(ctx, &target, (left, top), line, raw)
}

/// 行 `line` の灯った点を、装置の点 `origin` (行の左上) から、画素の値 `raw` にする。
///
/// # 契約
/// - 拒む: 面を読み書きできなければ `End`
/// - 後: 面と clip の中の灯った点が `raw`、他は変わらない @test(sake::guests strikes::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (面の外は切る)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, (i64, i64), &Line, u32) -> Result<(), End>)]
fn draw_dots(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, origin: (i64, i64), line: &Line, raw: u32) -> Result<(), End> {
    let Some(mask) = Mask::of(line) else { return Ok(()) };
    let area = Area::at(origin.0.wrapping_add(mask.left), origin.1.wrapping_add(mask.top), mask.width, mask.height);
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |px, py, old| {
            Ok(if mask.lit(i64::from(px).wrapping_sub(area.left), i64::from(py).wrapping_sub(area.top)) { raw } else { old })
        })?;
    }
    Ok(())
}

/// 行の全ての文字の点を重ねた一枚の像 (位置は行の左上から)。
struct Mask {
    left: i64,
    top: i64,
    width: i64,
    height: i64,
    dots: Vec<bool>,
}

impl Mask {
    /// 行 `line` の文字の像を重ねる。
    ///
    /// # 契約
    /// - 拒む: 点を持つ文字が無ければ `None`
    /// - 後: 全ての像を囲む長方形と、その中の灯った点 (重なりはどちらかが灯れば灯る、行の上端と下端の外の点は灯らない。Windows 実機の 10 画素の g と |) @test(the_mask_joins_the_glyph_boxes)
    #[flux_rs::spec(fn(&Line) -> Option<Mask>)]
    fn of(line: &Line) -> Option<Mask> {
        let mut bounds: Option<(i64, i64, i64, i64)> = None;
        for (pen, dots) in &line.glyphs {
            if dots.width == 0 || dots.height == 0 {
                continue;
            }
            let (left, top) = glyph_corner(line, *pen, dots);
            let (right, bottom) = (left.wrapping_add(i64::from(dots.width)), top.wrapping_add(i64::from(dots.height)));
            bounds = Some(match bounds {
                Some((l, t, r, b)) => (l.min(left), t.min(top), r.max(right), b.max(bottom)),
                None => (left, top, right, bottom),
            });
        }
        let (left, top, right, bottom) = bounds?;
        let (width, height) = (right.wrapping_sub(left), bottom.wrapping_sub(top));
        let mut mask = Mask { left, top, width, height, dots: vec![false; usize::try_from(width.checked_mul(height)?).ok()?] };
        for (pen, dots) in &line.glyphs {
            let (x0, y0) = glyph_corner(line, *pen, dots);
            for y in 0..dots.height {
                for x in 0..dots.width {
                    let row = y0.wrapping_add(i64::from(y));
                    if dots.lit(x, y) && row >= 0 && row < i64::from(line.height) {
                        mask.light(x0.wrapping_sub(left).wrapping_add(i64::from(x)), row.wrapping_sub(top));
                    }
                }
            }
        }
        Some(mask)
    }

    /// 長方形の中の点の番号。
    ///
    /// # 契約
    /// - 拒む: 長方形の外なら `None`
    /// - 後: y × 幅 + x @test(the_mask_joins_the_glyph_boxes)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は `None`)
    #[flux_rs::spec(fn(&Self, i64, i64) -> Option<usize>)]
    fn index(&self, x: i64, y: i64) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        usize::try_from(y.checked_mul(self.width)?.checked_add(x)?).ok()
    }

    /// 点を灯す (長方形の外なら何もしない)。
    ///
    /// # 契約
    /// - 後: 長方形の中ならその点が灯る @test(the_mask_joins_the_glyph_boxes)
    /// - 変える: self.dots
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は何もしない)
    #[flux_rs::spec(fn(&mut Self, i64, i64))]
    fn light(&mut self, x: i64, y: i64) {
        if let Some(index) = self.index(x, y)
            && let Some(dot) = self.dots.get_mut(index)
        {
            *dot = true;
        }
    }

    /// 点が灯っているか。
    ///
    /// # 契約
    /// - 後: 長方形の中の灯った点なら真 @test(the_mask_joins_the_glyph_boxes)
    ///
    /// 篩型で絞らない: 位置はどの値でも (外は偽)
    #[flux_rs::spec(fn(&Self, i64, i64) -> bool)]
    fn lit(&self, x: i64, y: i64) -> bool {
        self.index(x, y).and_then(|index| self.dots.get(index)).copied().unwrap_or(false)
    }
}

/// ペンの位置 `pen` の文字の像 `dots` の左上 (行の左上から)。
///
/// # 契約
/// - 後: (ペン + horiBearingX, tmAscent - horiBearingY) @test(the_mask_joins_the_glyph_boxes)
///
/// 篩型で絞らない: 位置はどの値でも (足し引きするだけ)
#[flux_rs::spec(fn(&Line, i32, &super::strike::Dots) -> (i64, i64))]
fn glyph_corner(line: &Line, pen: i32, dots: &super::strike::Dots) -> (i64, i64) {
    (i64::from(pen).wrapping_add(i64::from(dots.left)), i64::from(line.ascent).wrapping_sub(i64::from(dots.top)))
}

#[cfg(test)]
mod tests;
