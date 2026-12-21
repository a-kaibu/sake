//! コントロールの種類ごとのメッセージ (ComboBox の一覧、進み具合の棒、像の Static)。

use crate::end::End;
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::{Reply, state};
use super::super::{Hwnd, Role};
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use super::{CB_ADDSTRING, Control, IMAGE_BITMAP, Kind, PBM_SETPOS, SS_CENTERIMAGE, STM_GETIMAGE, TEXT_LIMIT, clamp};

/// コンボボックスの一覧のメッセージ (CB_ADDSTRING・CB_GETCOUNT)。
///
/// # 契約
/// - 拒む: コンボボックスでなければ内部の不変条件の違反、長すぎる文字なら `End`
/// - 後: CB_ADDSTRING は文字を一覧の終わりに足してその位置、CB_GETCOUNT は項目の数 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn combo_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, lparam: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let text = if message == CB_ADDSTRING {
        match abi::read_name(ctx.core().process, ctx.env(), Va::new(lparam), TEXT_LIMIT, unsupported("ControlProc", User32Case::ControlTextTooLong)).or_raise(at)? {
            Ok(text) => Some(text),
            Err(reply) => return Ok(reply),
        }
    } else {
        None
    };
    let Some(Role::Control(Control { kind: Kind::ComboBox { items, .. }, .. })) = ctx.dll_mut().windows.get_mut(&hwnd).map(|window| &mut window.role) else {
        return Err(state("一覧を持つコンボボックスが無い"));
    };
    let count = u32::try_from(items.len()).map_err(|_| state("コンボボックスの項目の数が 32 ビットを超えた"))?;
    let Some(text) = text else { return Ok(Reply::Return(count)) };
    // 足した項目の位置は今の数。次の CB_GETCOUNT の数 (今の数 + 1) も 32 ビットに収まることを先に確かめる。
    count.checked_add(1).ok_or(state("コンボボックスの項目の数が 32 ビットを超えた"))?;
    items.push(text);
    Ok(Reply::Return(count))
}

/// 進み具合の棒のメッセージ (PBM_SETPOS・PBM_GETPOS)。
///
/// # 契約
/// - 拒む: 進み具合の棒でなければ内部の不変条件の違反、見える棒の位置を変えるなら `End`
/// - 後: PBM_SETPOS は範囲に収めた位置に替えて前の位置、PBM_GETPOS は今の位置 @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32) -> Result<Reply, End>)]
pub(super) fn progress_message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, message: u32, wparam: u32) -> Result<Reply, End> {
    if message == PBM_SETPOS && super::super::family::shown(ctx.dll(), hwnd) {
        return Err(unsupported("ControlProc", User32Case::VisibleControlRepaint));
    }
    let Some(Role::Control(Control { kind: Kind::Progress { low, high, pos: old }, .. })) = ctx.dll().window(hwnd.0).map(|window| &window.role) else {
        return Err(state("進み具合の棒が無い"));
    };
    let (old, new) = (*old, clamp(wparam.cast_signed(), *low, *high));
    if message == PBM_SETPOS && let Some(Role::Control(Control { kind: Kind::Progress { pos, .. }, .. })) = ctx.dll_mut().windows.get_mut(&hwnd).map(|window| &mut window.role) {
        *pos = new;
    }
    Ok(Reply::Return(old.cast_unsigned()))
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
    if lparam == 0 || window.style & SS_CENTERIMAGE != 0 || window.window != window.client {
        return Err(unsupported(API, User32Case::UnmeasuredStaticImage));
    }
    if super::super::family::shown(ctx.dll(), hwnd) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    let Some((cx, cy)) = super::super::needs::bitmap_size(ctx, crate::win::gdi32::Hgdi(lparam)) else {
        return Err(unsupported(API, User32Case::UnmeasuredStaticImage));
    };
    let left = window.window.left;
    let top = window.window.top;
    let right = i32::try_from(cx).ok().and_then(|cx| left.checked_add(cx)).ok_or(state("像の Static の右端が 32 ビットを超えた"))?;
    let bottom = i32::try_from(cy).ok().and_then(|cy| top.checked_add(cy)).ok_or(state("像の Static の下端が 32 ビットを超えた"))?;
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(state("像の Static が無い"))?;
    window.window = super::super::Rect { left, top, right, bottom };
    window.client = window.window;
    if let Role::Control(Control { kind: Kind::ImageStatic { image }, .. }) = &mut window.role {
        *image = lparam;
    }
    Ok(Reply::Return(old))
}
