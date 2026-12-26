//! コントロールの種類ごとのメッセージ (進み具合の棒、像の Static)。

use sake::end::End;
use sake::guest::Va;
use sake::text::Wide;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::User;
use sake_user32_core::progress::Limits;
use super::super::Encoding;
use sake::win::{Reply, state};
use super::super::{Hwnd, Role};
use super::{Control, IMAGE_BITMAP, Kind, PBM_SETPOS, SS_CENTERIMAGE, STM_GETIMAGE, TEXT_LIMIT};

/// コントロールの文字 (WM_SETTEXT の lParam、作るときの題名) をゲストの `addr` から読む。NULL は空の文字。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(crate) fn control_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    if addr == 0 {
        return Ok(Ok(Vec::new()));
    }
    let at = ctx.at();
    abi::read_name(ctx.core().process, ctx.env(), Va::new(addr), TEXT_LIMIT, unsupported(api, User32Case::ControlTextTooLong)).or_raise(at)
}

/// 文字種 `encoding` の WM_SETTEXT の lParam の文字を、題名の形 (UTF-16) で読む。NULL は空の文字。
///
/// # 契約
/// - 拒む: A 版は [`control_text`]、W 版は [`super::super::wintext::read_title`] の拒むもの
/// - 後: UTF-16 の題名。読めなければ access violation の答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests dlgtextw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, u32) -> Result<Result<Wide, Reply>, End>)]
pub(super) fn message_text(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, addr: u32) -> Result<Result<Wide, Reply>, End> {
    match encoding {
        Encoding::Ansi => Ok(match control_text(ctx, api, addr)? {
            Ok(text) => Ok(super::super::wintext::title(ctx, &text)?),
            Err(reply) => Err(reply),
        }),
        Encoding::Wide => super::super::wintext::read_title(ctx, encoding, addr),
    }
}

/// 進み具合の棒のメッセージ (PBM_SETPOS・PBM_GETPOS)。
///
/// # 契約
/// - 拒む: 進み具合の棒でなければ内部の不変条件の違反、見える棒を描けなければ `End`
/// - 後: PBM_SETPOS は範囲に収めた位置に替え、見えればすぐに描き直して前の位置、PBM_GETPOS は今の位置 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を替えた後の描き直しの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn progress_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32) -> Result<Reply, End> {
    let Some(Role::Control(Control { kind: Kind::Progress { low, high, pos: old }, .. })) = ctx.dll().window(hwnd.0).map(|window| &window.role) else {
        return Err(state("進み具合の棒が無い"));
    };
    let (old, new) = (*old, Limits { low: *low, high: *high }.clamp(wparam.cast_signed()));
    // 見える棒は、位置を替えるとすぐに描き直す (Windows 実機 guest/dlgstart.golden)。
    let steps = if message == PBM_SETPOS { super::paint::repaint_steps(ctx.dll(), hwnd)? } else { Vec::new() };
    if message == PBM_SETPOS && let Some(Role::Control(Control { kind: Kind::Progress { pos, .. }, .. })) = ctx.dll_mut().windows.get_mut(hwnd).map(|window| &mut window.role) {
        *pos = new;
    }
    let thread = ctx.at().thread;
    super::super::seq::run(ctx, thread, steps, super::super::seq::Done::Value(old.cast_unsigned()))
}

/// 像の Static のメッセージ (STM_SETIMAGE・STM_GETIMAGE の IMAGE_BITMAP)。
///
/// Windows 実機 (guest/dialog.golden の image): STM_SETIMAGE は前の像 (初めは 0) を返して最後のエラーを変えず、
/// 左上を動かさずにウィンドウをビットマップの大きさにする (SS_REALSIZEIMAGE でも同じ)。様式は変えない。
///
/// # 契約
/// - 拒む: 像の Static でなければ内部の不変条件の違反。IMAGE_BITMAP の他の種類、NULL・ビットマップでないハンドル、
///   SS_CENTERIMAGE、ウィンドウとクライアントの長方形の違う (枠のある) Static は測っていないので `End`。見える Static の像を替えるなら `End`
/// - 後: STM_SETIMAGE は像を替えて大きさをビットマップの幅と高さにし前の像、STM_GETIMAGE は今の像 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn static_image(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    const API: &str = "ControlProc";
    let Some(window) = ctx.dll().window(hwnd.0) else {
        return Err(state("像の Static が無い"));
    };
    let Role::Control(Control { kind: Kind::ImageStatic { image: old }, .. }) = window.role else {
        return Err(state("像の Static でない"));
    };
    if wparam != IMAGE_BITMAP {
        return Err(unsupported(API, User32Case::UnmeasuredStaticImage));
    }
    if message == STM_GETIMAGE {
        return Ok(Reply::Return(old));
    }
    if lparam == 0 || window.style & SS_CENTERIMAGE != 0 || window.window != window.client() {
        return Err(unsupported(API, User32Case::UnmeasuredStaticImage));
    }
    if super::super::family::shown(ctx.dll(), hwnd) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let Some((cx, cy)) = super::super::needs::bitmap_size(ctx, sake_gdi32::Hgdi(lparam)) else {
        return Err(unsupported(API, User32Case::UnmeasuredStaticImage));
    };
    let left = window.window.left;
    let top = window.window.top;
    let right = i32::try_from(cx).ok().and_then(|cx| left.checked_add(cx)).ok_or(state("像の Static の右端が 32 ビットを超えた"))?;
    let bottom = i32::try_from(cy).ok().and_then(|cy| top.checked_add(cy)).ok_or(state("像の Static の下端が 32 ビットを超えた"))?;
    let rect = super::super::Rect { left, top, right, bottom };
    let (user, surfaces, _) = super::super::needs::surfaces(ctx);
    user.place(surfaces, hwnd, rect, rect).ok_or(state("像の Static が無い"))?;
    let window = user.windows.get_mut(hwnd).ok_or(state("像の Static が無い"))?;
    if let Role::Control(Control { kind: Kind::ImageStatic { image }, .. }) = &mut window.role {
        *image = lparam;
    }
    Ok(Reply::Return(old))
}
