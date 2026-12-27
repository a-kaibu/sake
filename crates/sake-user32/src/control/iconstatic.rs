//! アイコンの Static (SS_ICON) の、資源のアイコンと絵。
//!
//! Windows 実機 (guest/staticicon.golden、資源は guest/staticicon.rc) で測った規則:
//! - テンプレートの文字の欄の番号か名前の RT_GROUP_ICON を、ダイアログのモジュールから引く。文字列の名前は
//!   ウィンドウの文字として残り、番号は文字を持たない。無いものと空の文字はアイコン 0 で、大きさはテンプレートのまま。
//! - 在れば、ウィンドウはアイコン (32x32) と縁の大きさになる。SS_CENTERIMAGE はテンプレートの大きさのまま中央に描く。
//! - 透明な画素は WM_CTLCOLORSTATIC のブラシのまま。
//! - STM_SETICON は前のアイコンを返して大きさを合わせ、STM_GETICON は今のアイコン。

use sake::end::End;
use sake::pe::Key;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Depth;
use sake_geom::{Point, Size};
use sake_kernel32::resname::{Hash, ascii_key};
use sake_user32_core::icon::{Faces, MEASURED_SIDE, dib_faces, icon_image, shaded, static_extent, static_origin};
use sake_user32_core::le::word;
use crate::syscolor::{Color, rgb};
use super::super::cursor::{Hcursor, IconSize};
use super::super::{Hwnd, Role, needs};
use super::look::{self, Look, Paints};
use super::paint::BLANK;
use super::{Control, Kind, SS_CENTERIMAGE, STM_GETICON};
use crate::User;
use crate::cases::User32Case;

/// 呼び出しの名前。
const API: &str = "ControlProc";
/// RT_ICON。
const RT_ICON: u16 = 3;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;
/// アイコンの DIB の biBitCount の位置。
const BIT_COUNT: usize = 14;

/// テンプレートの項目の文字の欄 (番号 `resource` か文字 `text`) のアイコンを、モジュール `module` から引く。
///
/// # 契約
/// - 拒む: ASCII でない名前、"#" に 16 ビットに収まる十進の数が続かない名前、ハンドルが尽きれば `End`
/// - 後: 在るアイコンの組は共有のハンドル、無い組と空の文字は 0 @test(sake::guests staticicon::the_default_host_matches_windows)
pub(crate) fn resolve(ctx: &mut Ctx<'_, '_, User>, module: u32, resource: Option<u16>, text: &[u16]) -> Result<u32, End> {
    let key = match resource {
        Some(id) => Key::Id(id),
        None if text.is_empty() => return Ok(0),
        None => {
            let bytes = text.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii)).collect::<Option<Vec<u8>>>().ok_or(unsupported(API, User32Case::ControlTextResourceId))?;
            ascii_key(API, &bytes, Hash::Number)?
        }
    };
    if let Some(handle) = ctx.dll().cursors.shared_icon(module, &key, IconSize::Default) {
        return Ok(handle.0);
    }
    if crate::rescursor::single(ctx.core(), API, module, RT_GROUP_ICON, &key)?.is_none() {
        return Ok(0);
    }
    let handle = ctx.dll_mut().cursors.insert_icon(module, key, IconSize::Default).ok_or(unsupported(API, User32Case::IconHandlesExhausted))?;
    Ok(handle.0)
}

/// 様式 `style`・縁の幅 `edge` の、アイコン `icon` のある Static を作る大きさ。
///
/// # 契約
/// - 後: アイコンが在り SS_CENTERIMAGE でなければ [`static_extent`]、他は `None` (テンプレートの大きさ) @test(sake::guests staticicon::the_default_host_matches_windows)
pub(crate) fn created_size(icon: u32, style: u32, edge: i32) -> Option<Size<i32>> {
    (icon != 0 && style & SS_CENTERIMAGE == 0).then(|| static_extent(edge))
}

/// 共有の資源のアイコン `icon` の面。
///
/// # 契約
/// - 拒む: 資源のアイコンでないハンドル、32x32 の像の無い組、読めない像、白黒・16 色・256 色でない DIB なら `End`
/// - 後: 色の一番多い 32x32 の像の面 @test(sake::guests staticicon::the_default_host_matches_windows)
fn faces(ctx: &mut Ctx<'_, '_, User>, icon: u32) -> Result<Faces, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredStaticImage);
    let (module, name) = ctx.dll().cursors.icon_group(Hcursor(icon)).ok_or_else(refuse)?;
    let group = bytes(ctx, module, RT_GROUP_ICON, &name)?.ok_or_else(refuse)?;
    let id = icon_image(&group).map_err(|_| refuse())?;
    let image = bytes(ctx, module, RT_ICON, &Key::Id(id))?.ok_or_else(refuse)?;
    let depth = (image.len() > BIT_COUNT + 1).then(|| word(&image, BIT_COUNT)).and_then(Depth::from_bits).ok_or_else(refuse)?;
    dib_faces(&image, depth).map_err(|_| refuse())
}

/// モジュール `module` の資源の内容。
///
/// # 契約
/// - 拒む: [`crate::rescursor::table_bytes`] の拒むものなら `End`
/// - 後: 在れば内容、無ければ `None` @test(sake::guests staticicon::the_default_host_matches_windows)
fn bytes(ctx: &mut Ctx<'_, '_, User>, module: u32, kind: u16, name: &Key) -> Result<Option<Vec<u8>>, End> {
    let (_, core, env) = ctx.parts();
    Ok(crate::rescursor::table_bytes(core, env, API, module, kind, name)?.map(|(_, bytes)| bytes))
}

/// 背景をブラシ `brush` で塗り、アイコン `icon` を描いて画面へ見せる。
///
/// # 契約
/// - 拒む: [`faces`] の拒むもの、SS_CENTERIMAGE で 32x32 より小さいクライアント、[`needs::merge`] の拒む面なら `End`
/// - 後: 透明でない画素はアイコンの色、他はブラシの色 @test(sake::guests staticicon::the_default_host_matches_windows)
pub(super) fn paint(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: Hgdi, icon: u32) -> Result<(), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("アイコンの Static が無い"))?;
    let (width, height) = window.client().size();
    let centered = window.style & SS_CENTERIMAGE != 0;
    needs::draw_look(ctx, dc, &look::ops(Look::EditBack, Size { width, height }, &BLANK, Paints { brush, text: rgb(Color::WindowText) }))?;
    if icon != 0 {
        let faces = faces(ctx, icon)?;
        let origin = static_origin(Size { width, height }, centered).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?;
        needs::merge(ctx, API, dc, ((origin.x, origin.y), (MEASURED_SIDE, MEASURED_SIDE)), |(x, y), old| shaded(&faces, Point { x, y }, old))?;
    }
    super::super::needs::present(ctx, hwnd);
    Ok(())
}

/// STM_SETICON と STM_GETICON。16 ビットのプログラムのハンドルは番号で受けて番号で返す。
///
/// # 契約
/// - 拒む: 資源のアイコンでない値、SS_CENTERIMAGE か縁のある Static の STM_SETICON、32x32 より大きい見える Static の STM_SETICON なら `End`
/// - 後: STM_SETICON はアイコンを替えて大きさを 32x32 にし (見えるなら描き直し) 前のアイコン、STM_GETICON は今のアイコン。16 ビットのプログラムには番号 (実機未確認) @test(sake::guests staticicon::the_default_host_matches_windows)
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32) -> Result<Reply, End> {
    let Role::Control(Control { kind: Kind::IconStatic { icon: old }, .. }) = *ctx.dll().roles.of(hwnd) else {
        return Err(state("アイコンの Static でない"));
    };
    let answer = ctx.whole().0.narrowed_handle(old)?;
    if message == STM_GETICON {
        return Ok(Reply::Return(answer));
    }
    let wparam = ctx.view().widened_handle(wparam);
    let refuse = unsupported(API, User32Case::UnmeasuredStaticImage);
    let window = ctx.dll().window(hwnd.0).ok_or(state("アイコンの Static が無い"))?;
    if window.style & SS_CENTERIMAGE != 0 || window.window != window.client() || ctx.dll().cursors.icon_group(Hcursor(wparam)).is_none() {
        return Err(refuse);
    }
    let size = static_extent(0);
    let shown = ctx.dll().windows.shown(hwnd);
    let (width, height) = window.window.size();
    // 見えるまま縮むと、親の上に前の絵が残る。
    if shown && (i64::from(width) > i64::from(size.width) || i64::from(height) > i64::from(size.height)) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let rect = sake_user32_core::insets::placed(Point { x: window.window.left, y: window.window.top }, size);
    let (user, surfaces, _) = needs::surfaces(ctx);
    user.windows.place(surfaces, hwnd, rect, rect).ok_or(state("アイコンの Static が無い"))?;
    if let Some(Role::Control(Control { kind: Kind::IconStatic { icon }, .. })) = user.roles.of_mut(hwnd) {
        *icon = wparam;
    }
    if !shown {
        return Ok(Reply::Return(answer));
    }
    let steps = super::paint::color_steps(ctx.dll(), hwnd, false)?;
    let thread = ctx.at().thread;
    crate::seq::run(ctx, thread, steps, crate::seq::Done::Value(answer))
}
