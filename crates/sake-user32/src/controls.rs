//! comctl32 の帯が user32 に頼むもの: 画面の書体 (Segoe UI の 9 ポイント) とその文字の寸法、CREATESTRUCT の様式。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake_gdi32::Hgdi;

use crate::User;
use crate::needs;

/// 帯の書体の lfHeight。
const HEIGHT: i32 = -12;

/// 帯の書体を一つ作る。
///
/// # 契約
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 新しいフォントのハンドル @test(sake::guests toolbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — フォントを作る
pub fn create(ctx: &mut Ctx<'_, '_, User>) -> Result<Hgdi, End> {
    let code_page = ctx.core().code_page;
    ctx.under_mut().message_font(HEIGHT, code_page).ok_or(End::Limit(kome::Resource::Objects))
}

/// [`create`] した書体を消す。
///
/// # 契約
/// - 後: 書体は無い @test(sake::guests toolbar::the_default_host_matches_windows)
pub fn delete(ctx: &mut Ctx<'_, '_, User>, font: Hgdi) {
    needs::delete_font(ctx, font);
}

/// 書体 `font` で `bytes` を書くときの幅と高さ。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`、gdi32 の拒むものなら `End`
/// - 後: 幅と tmHeight。DC は残さない @test(sake::guests toolbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
pub fn size(ctx: &mut Ctx<'_, '_, User>, api: &'static str, font: Hgdi, bytes: &[u8]) -> Result<(i32, i32), End> {
    crate::msgbox::measured(ctx, font, |ctx, dc| needs::text_extent(ctx, api, dc.0, bytes))
}

/// 書体 `font` の tmHeight と tmInternalLeading。
///
/// # 契約
/// - 拒む: DC を作れなければ `Limit(Objects)`、[`sake_gdi32::text::leading::tall_and_leading`] の拒むものなら `End`
/// - 後: 寸法。DC は残さない @test(sake::guests statuspaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
pub fn tall_and_leading(ctx: &mut Ctx<'_, '_, User>, api: &'static str, font: Hgdi) -> Result<(i32, i32), End> {
    crate::msgbox::measured(ctx, font, |ctx, dc| sake_gdi32::text::leading::tall_and_leading(ctx.under(), api, dc.0))
}

/// CREATESTRUCT `structure` の様式 (32 ビット)。
///
/// # 契約
/// - 後: 様式。読めなければ access violation の答え @test(sake::guests toolbar::the_default_host_matches_windows) @test(sake::guests qlieconf6::the_default_host_matches_windows)
pub fn create_style(ctx: &mut Ctx<'_, '_, User>, structure: u32) -> Result<Result<u32, Reply>, End> {
    Ok(ctx.read_or_raise::<[u32; 12]>(Va::new(structure))?.map(|[_, _, _, _, _, _, _, _, style, _, _, _]| style))
}

/// msctls_statusbar32 のクラスのアトム (無ければ登録する)。
///
/// # 契約
/// - 拒む: [`crate::control::ensure_class`] の拒むもの
/// - 後: そのアトム @test(sake::guests statusbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で止まる
pub fn status_atom(ctx: &mut Ctx<'_, '_, User>) -> Result<u16, End> {
    crate::control::ensure_class(ctx, crate::control::SystemClass::StatusBar).map(|(atom, _)| atom)
}

/// ToolbarWindow32 のクラスのアトム (無ければ登録する)。
///
/// # 契約
/// - 拒む: [`crate::control::ensure_class`] の拒むもの
/// - 後: そのアトム @test(sake::guests toolbarex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で止まる
pub fn toolbar_atom(ctx: &mut Ctx<'_, '_, User>) -> Result<u16, End> {
    crate::control::ensure_class(ctx, crate::control::SystemClass::Toolbar).map(|(atom, _)| atom)
}

/// 子 `hwnd` の非クライアントのうち、ウィンドウの左上からの矩形 `fills` を塗る。
///
/// # 契約
/// - 拒む: 子でないか、見える兄弟と重なるウィンドウなら `End`
/// - 後: 塗られる @test(sake::guests toolbarshow::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 塗る途中の失敗
pub fn fill_outside(ctx: &mut Ctx<'_, '_, User>, hwnd: crate::Hwnd, fills: &[(sake_geom::Rect<i32>, sake_gdi32::surface::Rgb)]) -> Result<(), End> {
    crate::derived::fill_outside(ctx, hwnd, fills)
}

mod inner;
pub use inner::{Adoption, Inner, adopt, inner_combo, seat};

/// ウィンドウ `hwnd` の様式と拡張様式を `change` が答えるものにする。手続きには何も知らせない (comctl32 が作るウィンドウの
/// WM_NCCREATE の中で使う)。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `false`
/// - 後: 様式と拡張様式が `change` の答え @test(sake::guests tooltip::the_default_host_matches_windows)
#[must_use]
pub fn restyle(ctx: &mut Ctx<'_, '_, User>, hwnd: u32, change: impl FnOnce(u32, u32) -> (u32, u32)) -> bool {
    let Some(window) = ctx.dll_mut().windows.get_mut(sake::win::args::Hwnd(hwnd)) else {
        return false;
    };
    (window.style, window.ex_style) = change(window.style, window.ex_style);
    true
}
