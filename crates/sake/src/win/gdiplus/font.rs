//! GDI+ のフォント (GpFont) の関数。族と集まりの関数は [`collection`]。
//!
//! 測った出力は guest/gdipfont.golden。フォントは族を借りない: 族が無くなった後でフォントの寸法を使えば [`GdiplusCase::UnknownObject`] で止まる
//! (Windows は空けたメモリを読む)。

pub(super) mod add;
mod cells;
pub(super) mod collection;
pub(super) mod family;
mod logfont;
mod machine;
#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::font::cells::Cells;
use crate::win::gdiplus::font::collection::give_handle;
use crate::win::gdiplus::font::family::use_cells;
use crate::win::gdiplus::graphics::Graphics;
use crate::win::gdiplus::graphics::page::{DOTS, Unit};
use crate::win::gdiplus::objects;
use crate::win::real::Real;
use crate::win::gdiplus::status::Status;

/// フォントの関数。
pub static APIS: [Api; 13] = [
    api!(Gdiplus, "GdipCloneFont", clone_font),
    api!(Gdiplus, "GdipCreateFont", create_font),
    api!(Gdiplus, "GdipCreateFontFromLogfontA", create_font_from_logfont_a),
    api!(Gdiplus, "GdipCreateFontFromLogfontW", create_font_from_logfont_w),
    api!(Gdiplus, "GdipDeleteFont", delete_font),
    api!(Gdiplus, "GdipGetFamily", get_family),
    api!(Gdiplus, "GdipGetFontHeight", get_font_height),
    api!(Gdiplus, "GdipGetFontHeightGivenDPI", get_font_height_given_dpi),
    api!(Gdiplus, "GdipGetFontSize", get_font_size),
    api!(Gdiplus, "GdipGetFontStyle", get_font_style),
    api!(Gdiplus, "GdipGetFontUnit", get_font_unit),
    api!(Gdiplus, "GdipGetLogFontA", get_log_font_a),
    api!(Gdiplus, "GdipGetLogFontW", get_log_font_w),
];

/// 画面の点 (UnitDisplay)。フォントの大きさには使えない。
const DISPLAY: u32 = 1;
/// 単位の番号の最大 (UnitMillimeter)。
const LAST_UNIT: u32 = 6;

/// フォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) struct Font {
    /// 族のポインタ。
    family: u32,
    /// em の大きさ。0 以下の数はない (NaN はある)。
    size: Real,
    /// 書式。確かめないので、`FontStyle` に無いビットもある。
    style: u32,
    /// 大きさの単位 (`GpUnit`)。
    unit: u32,
}

impl Font {
    /// 族 `family` の、単位 `unit` で em の大きさが `size` のフォント。
    ///
    /// # 契約
    /// - 拒む: 大きさが 0 以下か、単位が 1 (UnitDisplay) か 6 より大きければ `None` @kani(gdiplus_font_sizes)
    /// - 後: 値をそのまま持つ @test(sake::guests gdipfont::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はゲストの値でどの値でも
    #[flux_rs::spec(fn(u32, Real, u32, u32) -> Option<Font>)]
    const fn of(family: u32, size: Real, style: u32, unit: u32) -> Option<Font> {
        if size.at_most(Real::ZERO) || unit == DISPLAY || unit > LAST_UNIT { None } else { Some(Font { family, size, style, unit }) }
    }

    /// 大きさの単位の、一インチの数。
    ///
    /// # 契約
    /// - 拒む: World と Pixel は `None`
    /// - 後: [`Unit::per_inch`] の数 @test(sake::guests gdipfont::the_default_host_matches_windows)
    fn per_inch(&self) -> Option<Real> {
        Unit::of(self.unit).and_then(Unit::per_inch)
    }
}

/// `out` へ書く関数の、フォント `handle` とその族の寸法。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`use_cells`] の拒むもの
/// - 後: フォントか `out` が NULL なら InvalidParameter @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, u32, Va) -> Result<Result<(Font, Cells), Status>, End>)]
fn cells_of(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va) -> Result<Result<(Font, Cells), Status>, End> {
    let font = match objects::held_for_output::<Font>(ctx, api, handle, out)? {
        Ok(font) => font,
        Err(status) => return Ok(Err(status)),
    };
    Ok(use_cells(ctx, api, font.family)?.map(|cells| (font, cells)))
}

/// `GdipCloneFont(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::held_for_output`] と [`objects::give_object`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は写しのポインタを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn clone_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneFont";
    match objects::held_for_output::<Font>(ctx, API, font, out)? {
        Ok(font) => objects::give_object(ctx, API, font, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipCreateFont(族, 大きさ, 書式, 単位, 出力先)`。
///
/// # 契約
/// - 拒む: [`use_cells`] と [`objects::give_object`] の拒むもの
/// - 後: 起きていなければ GdiplusNotInitialized、族か出力先が NULL か、[`Font::of`] が拒めば InvalidParameter で出力先に触れない。他は族を借りないフォントのポインタを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, u32, u32, Va)) -> Result<Reply, End>)]
fn create_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, size, style, unit, out): (u32, Real, u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFont";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    let Some(font) = Font::of(family, size, style, unit) else { return Ok(Status::InvalidParameter.reply()) };
    match use_cells(ctx, API, family)? {
        Ok(_) => objects::give_object(ctx, API, font, out),
        Err(status) => Ok(status.reply()),
    }
}

/// `GdipCreateFontFromLogfontA(DC, LOGFONTA, 出力先)`。
///
/// # 契約
/// - 拒む: [`logfont::create`] の拒むもの
/// - 後: LOGFONTA についての [`logfont::create`] の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`logfont::create`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, Va)) -> Result<Reply, End>)]
fn create_font_from_logfont_a(ctx: &mut Ctx<'_, '_, Gdiplus>, (dc, log, out): (u32, Va, Va)) -> Result<Reply, End> {
    logfont::create(ctx, "GdipCreateFontFromLogfontA", (dc, log, out), logfont::Letters::Narrow)
}

/// `GdipCreateFontFromLogfontW(DC, LOGFONTW, 出力先)`。
///
/// # 契約
/// - 拒む: [`logfont::create`] の拒むもの
/// - 後: LOGFONTW についての [`logfont::create`] の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`logfont::create`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va, Va)) -> Result<Reply, End>)]
fn create_font_from_logfont_w(ctx: &mut Ctx<'_, '_, Gdiplus>, (dc, log, out): (u32, Va, Va)) -> Result<Reply, End> {
    logfont::create(ctx, "GdipCreateFontFromLogfontW", (dc, log, out), logfont::Letters::Wide)
}

/// `GdipDeleteFont(フォント)`。
///
/// # 契約
/// - 拒む: [`objects::discard_object`] の拒むもの
/// - 後: フォントが NULL なら InvalidParameter、他は消して Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32,)) -> Result<Reply, End>)]
fn delete_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (font,): (u32,)) -> Result<Reply, End> {
    objects::discard_object::<Font>(ctx, "GdipDeleteFont", font)
}

/// `GdipGetFamily(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は族のポインタ (借りは増えない)を書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_family(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (u32, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFamily", font, out, |font: &Font| Ok(font.family))
}

/// `GdipGetFontHeight(フォント, 描く先, 出力先)`。
///
/// # 契約
/// - 拒む: [`cells_of`] と [`objects::held_object`] の拒むもの、World と Pixel の他の単位で描く先が NULL なら `NullGraphics` の `End` (Windows は落ちる)
/// - 後: フォントか出力先が NULL なら InvalidParameter。他は、描く先の長さの単位での行の高さを書いて Ok。World と Pixel の単位は描く先によらない @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_font_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (u32, u32, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetFontHeight";
    let (font, cells) = match cells_of(ctx, API, font, out)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let size = match font.per_inch() {
        None => font.size,
        Some(per_inch) => {
            let Ok(graphics) = objects::held_object::<Graphics>(ctx, API, graphics)? else { return Err(unsupported(API, GdiplusCase::NullGraphics)) };
            font.size * (DOTS / per_inch / graphics.page.dots())
        }
    };
    give_handle(ctx, cells.height(size).bits(), out)
}

/// `GdipGetFontHeightGivenDPI(フォント, 一インチの画素の数, 出力先)`。
///
/// # 契約
/// - 拒む: [`cells_of`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter。他は画素の行の高さを書いて Ok。World と Pixel の単位は一インチの画素の数によらない @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Real, Va)) -> Result<Reply, End>)]
fn get_font_height_given_dpi(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, dpi, out): (u32, Real, Va)) -> Result<Reply, End> {
    let (font, cells) = match cells_of(ctx, "GdipGetFontHeightGivenDPI", font, out)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let size = font.per_inch().map_or(font.size, |per_inch| font.size * dpi / per_inch);
    give_handle(ctx, cells.height(size).bits(), out)
}

/// `GdipGetFontSize(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は大きさを書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_font_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (u32, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontSize", font, out, |font: &Font| Ok(font.size.bits()))
}

/// `GdipGetFontStyle(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は書式を書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_font_style(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (u32, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontStyle", font, out, |font: &Font| Ok(font.style))
}

/// `GdipGetFontUnit(フォント, 出力先)`。
///
/// # 契約
/// - 拒む: [`objects::tell`] の拒むもの
/// - 後: フォントか出力先が NULL なら InvalidParameter、他は単位を書いて Ok @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, Va)) -> Result<Reply, End>)]
fn get_font_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (u32, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontUnit", font, out, |font: &Font| Ok(font.unit))
}

/// `GdipGetLogFontA(フォント, 描く先, LOGFONTA の出力先)`。
///
/// # 契約
/// - 拒む: [`logfont::tell_logfont`] の拒むもの
/// - 後: LOGFONTA についての [`logfont::tell_logfont`] の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_log_font_a(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (u32, u32, Va)) -> Result<Reply, End> {
    logfont::tell_logfont(ctx, "GdipGetLogFontA", (font, graphics, out), logfont::write_narrow)
}

/// `GdipGetLogFontW(フォント, 描く先, LOGFONTW の出力先)`。
///
/// # 契約
/// - 拒む: [`logfont::tell_logfont`] の拒むもの
/// - 後: LOGFONTW についての [`logfont::tell_logfont`] の答え @test(sake::guests gdipfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (u32, u32, Va)) -> Result<Reply, End>)]
fn get_log_font_w(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (u32, u32, Va)) -> Result<Reply, End> {
    logfont::tell_logfont(ctx, "GdipGetLogFontW", (font, graphics, out), logfont::write_wide)
}
