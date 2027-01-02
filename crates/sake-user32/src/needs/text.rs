//! フォントと文字を gdi32 に頼む所。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::Hgdi;
use sake_gdi32::colorref::ColorRef;
use crate::User;

/// 空でない字の並びを gdi32 で測った。その測り方が最後のエラーを 0 にするなら、0 にする。
///
/// # 契約
/// - 拒む: スレッドの状態が無ければ `End`
/// - 後: [`sake_gdi32::Gdi::measured`] が真なら最後のエラーが 0 @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
/// - 失敗: 変えうる ctx — 測ったと覚えた後で止まる
pub(crate) fn text_measured(ctx: &mut Ctx<'_, '_, User>) -> Result<(), End> {
    if ctx.under_mut().measured(false) {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(())
}

/// ダイアログのテンプレートの書体のフォントを gdi32 に作る ([`sake_gdi32::Gdi::dialog_font`])。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 新しいフォントのハンドル @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — gdi32 の状態を借りる途中で止まる (オブジェクトの表には足さない)
#[flux_rs::spec(fn(&mut Ctx<User>, i32, Option<u16>, &[u8]) -> Result<Hgdi, End>)]
pub(crate) fn dialog_font(ctx: &mut Ctx<'_, '_, User>, height: i32, weight: Option<u16>, face: &[u8]) -> Result<Hgdi, End> {
    let code_page = ctx.core().code_page;
    ctx.under_mut().dialog_font(height, weight, face, code_page).ok_or(End::Limit(kome::Resource::Objects))
}

/// フォント `font` のダイアログの基準の単位 ([`sake_gdi32::Gdi::base_units`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::Gdi::base_units`] の拒むもの
/// - 後: [`sake_gdi32::Gdi::base_units`] と同じ @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi) -> Result<(i32, i32), sake_gdi32::text::font::BaseUnitsError>)]
pub(crate) fn base_units(ctx: &mut Ctx<'_, '_, User>, font: Hgdi) -> Result<(i32, i32), sake_gdi32::text::font::BaseUnitsError> {
    ctx.under_mut().base_units(font)
}

/// フォント `font` を選んだ Edit の、文字の左の余白 ([`sake_gdi32::Gdi::edit_margin`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::Gdi::edit_margin`] の拒むもの
/// - 後: [`sake_gdi32::Gdi::edit_margin`] と同じ @test(sake::guests dxmenuja::the_default_host_matches_windows)
pub(crate) fn edit_margin(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Result<i32, sake_gdi32::text::font::BaseUnitsError> {
    ctx.under().edit_margin(font)
}

/// フォント `font` を選んだ、外の一行の Edit の左と右の余白 ([`sake_gdi32::Gdi::borderless_edit_margins`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::Gdi::borderless_edit_margins`] の拒むもの
/// - 後: [`sake_gdi32::Gdi::borderless_edit_margins`] と同じ @test(sake::guests editline::the_default_host_matches_windows)
pub(crate) fn borderless_edit_margins(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Result<(i32, i32), sake_gdi32::text::font::BaseUnitsError> {
    ctx.under().borderless_edit_margins(font)
}

/// フォント `font` (0 なら DC を作ったときのフォント) の LOGFONTA ([`sake_gdi32::Gdi::logfont_of`])。
///
/// # 契約
/// - 拒む: 生きたフォントでなければ `None`
/// - 後: [`sake_gdi32::Gdi::logfont_of`] と同じ @test(sake::guests sfxpress::the_default_host_matches_windows)
pub(crate) fn logfont(ctx: &Ctx<'_, '_, User>, font: Hgdi) -> Option<[u8; 60]> {
    ctx.under().logfont_of(font)
}

/// gdi32 のフォント `font` を消す (DeleteObject と同じく、消したフォントの印を残す)。
///
/// # 契約
/// - 後: 生きたフォントなら消した印にする。他は何もしない @test(sake::guests dialog::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi))]
pub(crate) fn delete_font(ctx: &mut Ctx<'_, '_, User>, font: Hgdi) {
    ctx.under_mut().keep_deleted(font);
}

/// DC `dc` の選んだフォントでの文字列 `bytes` の幅と、文字の高さ ([`sake_gdi32::text::extent::size`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::text::extent::size`] の拒むもの
/// - 後: 文字列の幅と tmHeight @test(sake::guests drawtext::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, &[u8]) -> Result<(i32, i32), End>)]
pub(crate) fn text_extent(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, bytes: &[u8]) -> Result<(i32, i32), End> {
    sake_gdi32::text::extent::size(ctx.under(), api, dc, bytes)
}

/// DC に選んだフォントの文字の列の高さと平均の幅 ([`sake_gdi32::text::extent::cell`])。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: tmHeight と tmAveCharWidth @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32) -> Result<(i32, i32), End>)]
pub(crate) fn text_cell(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32) -> Result<(i32, i32), End> {
    sake_gdi32::text::extent::cell(ctx.under(), api, dc)
}

/// DC に選んだフォントの文字 `unit` の幅 ([`sake_gdi32::text::extent::letter`])。
///
/// # 契約
/// - 拒む: gdi32 の拒むもの
/// - 後: 画素の数 @test(sake::guests japan::drawcalc::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &str, u32, u16) -> Result<i32, End>)]
pub(crate) fn text_letter(ctx: &Ctx<'_, '_, User>, api: &'static str, dc: u32, unit: u16) -> Result<i32, End> {
    sake_gdi32::text::extent::letter(ctx.under(), api, dc, ctx.core().code_page, unit)
}

/// 既定のフォントの文字の列の高さと、文字 `letters` ごとの幅 ([`sake_gdi32::text::extent::stock`])。
///
/// # 契約
/// - 拒む: コードページに無い文字と、制御文字は `None`
/// - 後: 高さと、文字と同じ数の幅 @test(sake::guests japan::wizedit::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, &[u16]) -> Option<(i32, Vec<i32>)>)]
pub(crate) fn stock_text(ctx: &Ctx<'_, '_, User>, letters: &[u16]) -> Option<(i32, Vec<i32>)> {
    sake_gdi32::text::extent::stock(ctx.core().code_page, letters)
}

/// `font` が、画素を測っていない DEFAULT_GUI_FONT か。
///
/// # 契約
/// - 後: GetStockObject(DEFAULT_GUI_FONT) のハンドルなら真 @test(sake::guests japan::rich20ja::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, u32) -> bool)]
pub(crate) fn is_gui_font(ctx: &Ctx<'_, '_, User>, font: u32) -> bool {
    /// DEFAULT_GUI_FONT。
    const INDEX: u32 = 17;
    ctx.under().stock(INDEX).is_some_and(|stock| stock.0 == font)
}

/// DC `dc` に WM_SETFONT のフォント `font` を選ぶ (0 は選ばない)。
///
/// # 契約
/// - 後: `font` が 0 でなければ DC のフォントが `font` @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, u32))]
pub(crate) fn select_font(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, font: u32) {
    ctx.under_mut().control_font(dc, font);
}

/// DC `dc` にフォント `font` を選び、前のフォントを返す ([`sake_gdi32::Gdi::lend_font`])。
///
/// # 契約
/// - 拒む: DC でなければ `None`
/// - 後: [`sake_gdi32::Gdi::lend_font`] と同じ @test(sake::guests tabpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, u32) -> Option<sake_gdi32::ChosenFont>)]
pub(crate) fn lend_font(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, font: u32) -> Option<sake_gdi32::ChosenFont> {
    ctx.under_mut().lend_font(dc, font)
}

/// [`lend_font`] の返したフォントを戻す。
///
/// # 契約
/// - 後: [`sake_gdi32::Gdi::restore_font`] と同じ @test(sake::guests tabpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, sake_gdi32::ChosenFont))]
pub(crate) fn restore_font(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, before: sake_gdi32::ChosenFont) {
    ctx.under_mut().restore_font(dc, before);
}

/// DC `dc` の文字の色と背景の色 (COLORREF)。
///
/// # 契約
/// - 拒む: DC でなければ `None`
/// - 後: 文字の色と背景の色 @test(sake::guests ctlpaint::the_default_host_matches_windows)
pub(crate) fn dc_colors(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<(ColorRef, ColorRef)> {
    ctx.under().control_colors(dc)
}

/// DC `dc` が文字の背景を塗らないようにする ([`sake_gdi32::Gdi::leave_background`])。
///
/// # 契約
/// - 後: DC があれば背景の塗り方が TRANSPARENT @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi))]
pub(crate) fn leave_background(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi) {
    ctx.under_mut().leave_background(dc);
}

/// 左上を基準に描く DC `dc` の、文字の色と、背景を塗るならその色。
///
/// # 契約
/// - 拒む: DC でないか、TA_* の印のある DC は `None`
/// - 後: 文字の色と背景の色 @test(sake::guests japan::drawpanel::the_japanese_host_matches_windows) @test(sake::guests japan::wizlist::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&Ctx<User>, Hgdi) -> Option<(sake_gdi32::surface::Rgb, Option<sake_gdi32::surface::Rgb>)>)]
pub(crate) fn text_colors(ctx: &Ctx<'_, '_, User>, dc: Hgdi) -> Option<(sake_gdi32::surface::Rgb, Option<sake_gdi32::surface::Rgb>)> {
    ctx.under().text_colors(dc)
}

/// DC `dc` の文字の色と背景の色を替える。DC でなければ何もしない。
///
/// # 契約
/// - 後: DC の文字の色が `text`、背景の色が `background` @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, Hgdi, sake_gdi32::surface::Rgb, sake_gdi32::surface::Rgb))]
pub(crate) fn set_dc_colors(ctx: &mut Ctx<'_, '_, User>, dc: Hgdi, text: sake_gdi32::surface::Rgb, background: sake_gdi32::surface::Rgb) {
    ctx.under_mut().set_control_colors(dc, ColorRef::of(text), ColorRef::of(background));
}

/// DC `dc` の選んだフォントでの、文字列の寸法 ([`sake_gdi32::look::text_size`])。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::text_size`] の拒むもの
/// - 後: その答え @test(sake::guests dxmenu::the_default_host_matches_windows)
pub(crate) fn text_size(ctx: &Ctx<'_, '_, User>, dc: Hgdi, text: &[u8]) -> Result<sake_gdi32::look::TextSize, End> {
    sake_gdi32::look::text_size(ctx.under(), dc.0, text)
}

/// WM_SETFONT で覚えたフォント `font` (0 は既定のフォント) の tmHeight。
///
/// # 契約
/// - 拒む: 寸法の決まらないフォントなら [`crate::dialog::font_case`] の `End`
/// - 後: 既定のフォントは [`sake_gdi32::text::default_height`]、他は [`base_units`] の高さ @test(sake::guests qlieconf::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<i32, End>)]
pub(crate) fn font_height(ctx: &mut Ctx<'_, '_, User>, api: &'static str, font: u32) -> Result<i32, End> {
    if font == 0 {
        return Ok(sake_gdi32::text::default_height(ctx.core().code_page));
    }
    let (_, height) = base_units(ctx, Hgdi(font)).map_err(|error| sake::win::api::unsupported(api, crate::dialog::font_case(error)))?;
    Ok(height)
}
