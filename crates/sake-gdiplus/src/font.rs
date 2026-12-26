//! GDI+ のフォント (GpFont) の関数。族と集まりの関数は [`collection`]。
//!
//! 測った出力は guest/gdipfont.golden。フォントは族を借りない: 族が無くなった後でフォントの寸法を使えば [`GdiplusCase::UnknownObject`] で止まる
//! (Windows は空けたメモリを読む)。

pub(super) mod add;
pub(super) mod collection;
pub(super) mod family;
mod logfont;
mod machine;
#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{EnumNumber, Flags, GpFamily, GpFont, GpGraphics, Hdc};
use crate::cases::GdiplusCase;
use sake::win::ctx::Ctx;
use sake_gdi32::text::sysface::Face;
use crate::Gdiplus;
use sake_gdiplus_rules::font::cells::Cells;
use crate::font::collection::give_handle;
use crate::font::family::use_cells;
use crate::graphics::Graphics;
use sake_gdiplus_rules::page::{DOTS, Unit};
use crate::objects;
use sake_gdiplus_rules::decoration::{Mark, Metric, mark};
use sake_vector::real::Real;
use crate::status::{Answer, Status};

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
/// 太字の書式 (FontStyleBold)。
pub(crate) const BOLD: u32 = 1;
/// 斜体の書式 (FontStyleItalic)。
pub(crate) const ITALIC: u32 = 2;
/// 下線の書式 (FontStyleUnderline)。
pub(crate) const UNDERLINE: u32 = 4;
/// 打ち消し線の書式 (FontStyleStrikeout)。
pub(crate) const STRIKEOUT: u32 = 8;
/// fsSelection の ITALIC。
const ITALIC_FACE: u16 = 1;
/// fsSelection の BOLD。
const BOLD_FACE: u16 = 0x20;
/// 太らせる面の太さ (OS/2 の usWeightClass)。
const PLAIN_WEIGHTS: std::ops::RangeInclusive<u16> = 350..=500;

/// フォント。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Font {
    /// 族のポインタ。
    #[save(1)]
    family: u32,
    /// em の大きさ。0 以下の数はない (NaN はある)。
    #[save(2)]
    size: Real,
    /// 書式。確かめないので、`FontStyle` に無いビットもある。
    #[save(3)]
    style: u32,
    /// 大きさの単位 (`GpUnit`)。
    #[save(4)]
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

    /// 長さ 1 の画素の数が `dots` の描く先の、長さの単位での em の大きさ。
    ///
    /// # 契約
    /// - 後: World と Pixel の単位は描く先によらない @test(sake::guests gdipfont::the_default_host_matches_windows) @test(sake::guests gdipsize::the_default_host_matches_windows)
    pub(super) fn sized(&self, dots: Real) -> Real {
        self.per_inch().map(|per_inch| self.size * (DOTS / per_inch / dots)).absent(Absent::NotFound, self.size)
    }

    /// 族のポインタ。
    pub(super) const fn owner(&self) -> u32 {
        self.family
    }

    /// 面 `face` の字を、書式のために変えて描くか。
    ///
    /// # 契約
    /// - 後: 太らせるか、斜体でない面を傾けるなら真 @kani(gdiplus_font_decorations)
    pub(super) fn is_decorated(&self, face: &Face) -> bool {
        is_restyled(self.style, face.outline.selection, face.weight)
    }

    /// 面 `face` の字を、書式のために傾けて描くか。
    ///
    /// # 契約
    /// - 後: 書式が斜体で、面が斜体でなければ真 @kani(gdiplus_font_decorations)
    pub(super) const fn slants(&self, face: &Face) -> bool {
        is_slanted(self.style, face.outline.selection)
    }

    /// 面 `face` の字に引く下線と打ち消し線。
    ///
    /// # 契約
    /// - 後: 書式にある線だけ、post の下線と OS/2 の打ち消し線の寸法 @test(sake::guests gdipdeco::the_default_host_matches_windows)
    pub(super) fn marks(&self, face: &Face) -> [Option<Mark>; 2] {
        let ([above, thickness], [size, position]) = (face.outline.underline, face.outline.strikeout);
        [mark(self.style & UNDERLINE != 0, Metric { above, thickness }), mark(self.style & STRIKEOUT != 0, Metric { above: position, thickness: size })]
    }

    /// 面 `face` の字を太らせるか。
    ///
    /// # 契約
    /// - 後: 書式が太字で、面が普通の太さなら真。斜体の面は、書式も斜体のときだけ @kani(gdiplus_font_decorations) @test(sake::guests gdipmeas::the_default_host_matches_windows)
    pub(super) fn emboldens(&self, face: &Face) -> bool {
        is_emboldened(self.style, face.outline.selection, face.weight)
    }
}

/// 書式 `style` が、fsSelection が `selection` で太さが `weight` の面を太らせるか。
///
/// # 契約
/// - 後: 太字の書式で、面が普通の太さの太字でない面なら真。斜体の面は、書式も斜体のときだけ @kani(gdiplus_font_decorations)
///
/// 篩型で絞らない: 書式と面の旗はどの値でも
fn is_emboldened(style: u32, selection: u16, weight: u16) -> bool {
    let slanted = selection & ITALIC_FACE == 0 || style & ITALIC != 0;
    style & BOLD != 0 && selection & BOLD_FACE == 0 && slanted && PLAIN_WEIGHTS.contains(&weight)
}

/// 書式 `style` が、fsSelection が `selection` の面の字を傾けるか。
///
/// # 契約
/// - 後: 斜体の書式で、面が斜体でなければ真 @kani(gdiplus_font_decorations)
///
/// 篩型で絞らない: 書式と面の旗はどの値でも
const fn is_slanted(style: u32, selection: u16) -> bool {
    style & ITALIC != 0 && selection & ITALIC_FACE == 0
}

/// 書式 `style` が、fsSelection が `selection` で太さが `weight` の面の字を変えるか。
///
/// # 契約
/// - 後: 太らせるか、斜体でない面を傾けるなら真 @kani(gdiplus_font_decorations)
///
/// 篩型で絞らない: 書式と面の旗はどの値でも
fn is_restyled(style: u32, selection: u16, weight: u16) -> bool {
    is_slanted(style, selection) || is_emboldened(style, selection, weight)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
fn clone_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCloneFont";
    match objects::held_for_output::<Font>(ctx, API, font.0, out)? {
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFamily, Real, Flags, EnumNumber, Va)) -> Result<Reply, End>)]
fn create_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (family, size, style, unit, out): (GpFamily, Real, Flags, EnumNumber, Va)) -> Result<Reply, End> {
    const API: &str = "GdipCreateFont";
    if let Some(status) = objects::refused_output(ctx, out) {
        return Ok(status.reply());
    }
    let Some(font) = Font::of(family.0, size, style.0, unit.0) else { return Ok(Status::InvalidParameter.reply()) };
    match use_cells(ctx, API, family.0)? {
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Hdc, Va, Va)) -> Result<Reply, End>)]
fn create_font_from_logfont_a(ctx: &mut Ctx<'_, '_, Gdiplus>, (dc, log, out): (Hdc, Va, Va)) -> Result<Reply, End> {
    logfont::create(ctx, "GdipCreateFontFromLogfontA", (dc.0, log, out), logfont::Letters::Narrow)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (Hdc, Va, Va)) -> Result<Reply, End>)]
fn create_font_from_logfont_w(ctx: &mut Ctx<'_, '_, Gdiplus>, (dc, log, out): (Hdc, Va, Va)) -> Result<Reply, End> {
    logfont::create(ctx, "GdipCreateFontFromLogfontW", (dc.0, log, out), logfont::Letters::Wide)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont,)) -> Result<Reply, End>)]
fn delete_font(ctx: &mut Ctx<'_, '_, Gdiplus>, (font,): (GpFont,)) -> Result<Reply, End> {
    objects::discard_object::<Font>(ctx, "GdipDeleteFont", font.0)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
fn get_family(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFamily", font.0, out, |font: &Font| Ok(font.family))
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, GpGraphics, Va)) -> Result<Reply, End>)]
fn get_font_height(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Reply, End> {
    const API: &str = "GdipGetFontHeight";
    let (font, cells) = match cells_of(ctx, API, font.0, out)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let dots = if font.per_inch().is_none() {
        Real::ONE
    } else {
        let Ok(graphics) = objects::held_object::<Graphics>(ctx, API, graphics.0)? else { return Err(unsupported(API, GdiplusCase::NullGraphics)) };
        graphics.page.dots()
    };
    give_handle(ctx, cells.height(font.sized(dots)).bits(), out)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Real, Va)) -> Result<Reply, End>)]
fn get_font_height_given_dpi(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, dpi, out): (GpFont, Real, Va)) -> Result<Reply, End> {
    let (font, cells) = match cells_of(ctx, "GdipGetFontHeightGivenDPI", font.0, out)? {
        Ok(found) => found,
        Err(status) => return Ok(status.reply()),
    };
    let size = font.per_inch().map(|per_inch| font.size * dpi / per_inch).absent(Absent::NotFound, font.size);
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
fn get_font_size(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontSize", font.0, out, |font: &Font| Ok(font.size.bits()))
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
fn get_font_style(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontStyle", font.0, out, |font: &Font| Ok(font.style))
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, Va)) -> Result<Reply, End>)]
fn get_font_unit(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, out): (GpFont, Va)) -> Result<Reply, End> {
    objects::tell(ctx, "GdipGetFontUnit", font.0, out, |font: &Font| Ok(font.unit))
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, GpGraphics, Va)) -> Result<Reply, End>)]
fn get_log_font_a(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Reply, End> {
    logfont::tell_logfont(ctx, "GdipGetLogFontA", (font.0, graphics.0, out), logfont::write_narrow)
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
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, (GpFont, GpGraphics, Va)) -> Result<Reply, End>)]
fn get_log_font_w(ctx: &mut Ctx<'_, '_, Gdiplus>, (font, graphics, out): (GpFont, GpGraphics, Va)) -> Result<Reply, End> {
    logfont::tell_logfont(ctx, "GdipGetLogFontW", (font.0, graphics.0, out), logfont::write_wide)
}
