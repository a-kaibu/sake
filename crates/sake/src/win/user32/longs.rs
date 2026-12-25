//! ウィンドウの値と追加のバイトを読み書きする関数: GetWindowLongA・GetWindowLongW・SetWindowLongA・SetWindowLongW。

use super::api::window_or_fail;
use super::{Encoding, Hwnd, User, desktop};
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::{Reply, state};

/// GWL_* の番号。
const GWL_WNDPROC: u32 = (-4i32).cast_unsigned();
const GWL_HINSTANCE: u32 = (-6i32).cast_unsigned();
const GWL_HWNDPARENT: u32 = (-8i32).cast_unsigned();
const GWL_ID: u32 = (-12i32).cast_unsigned();
pub(super) const GWL_STYLE: u32 = (-16i32).cast_unsigned();
const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();
pub(super) const GWL_USERDATA: u32 = (-21i32).cast_unsigned();

/// 実装している関数。
pub static APIS: [Api; 4] = [
    api!(User32, "GetWindowLongA", get_window_long_a),
    api!(User32, "GetWindowLongW", get_window_long_w),
    api!(User32, "SetWindowLongA", set_window_long_a),
    api!(User32, "SetWindowLongW", set_window_long_w),
];

/// GetWindowLongA・SetWindowLongA の番号 `index` が、システムのコントロール (`control`) の追加のバイト (測っていない
/// Windows の内部の欄) を指すか。
///
/// # 契約
/// - 後: コントロールで、GWL_WNDPROC・GWL_HINSTANCE・GWL_HWNDPARENT・GWL_ID・GWL_STYLE・GWL_EXSTYLE・GWL_USERDATA の
///   どれでもない番号なら真 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_extra_bytes)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, bool) -> bool)]
pub(super) const fn control_extra_bytes(index: u32, control: bool) -> bool {
    control && !matches!(index, GWL_WNDPROC | GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID | GWL_STYLE | GWL_EXSTYLE | GWL_USERDATA)
}

/// GetWindowLong・SetWindowLong の番号 `index` を、文字種 `encoding` の関数がそのまま扱えるか確かめる。
///
/// # 契約
/// - 拒む: GWL_WNDPROC で、ウィンドウの文字種が `encoding` と違えば `Unsupported`
/// - 後: 他の番号か、無いウィンドウか、文字種の同じウィンドウなら `Ok(())` @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, Encoding, Hwnd, u32) -> Result<(), End>)]
fn require_same_proc(ctx: &Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, hwnd: Hwnd, index: u32) -> Result<(), End> {
    match ctx.dll().encoding(hwnd) {
        Some(own) if own != encoding && index == GWL_WNDPROC => Err(unsupported(api, User32Case::OtherEncodingProc)),
        Some(_) | None => Ok(()),
    }
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の A 版 @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC (手続きの変換を測っていない)、最後のエラーを書けないか、コントロールの追加のバイトなら `End`。デスクトップの GWL_STYLE・GWL_EXSTYLE の他の番号 (Windows で測っていない) は `Unsupported`
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、子の親、子の番号か付けたメニュー (無ければ 0、guest/formmenu.golden)、0 以上の位置は追加のバイトの語。デスクトップは [`desktop::desktop_long`]、既定の IME のウィンドウは [`super::imewnd::long`] @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (u32, u32)) -> Result<Reply, End>)]
fn get_window_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index): (u32, u32)) -> Result<Reply, End> {
    if hwnd == desktop::DESKTOP {
        return desktop::desktop_long(index).map(Reply::Return).ok_or(unsupported(api, User32Case::UnmeasuredDesktopLong));
    }
    if encoding == Encoding::Wide && super::imewnd::is_own(ctx, hwnd)? {
        return super::imewnd::long(index);
    }
    require_same_proc(ctx, api, encoding, Hwnd(hwnd), index)?;
    let window = match window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let value = match index {
        GWL_WNDPROC => return Ok(Reply::Return(super::control::edit::shown_proc(ctx, Hwnd(hwnd))?)),
        GWL_HINSTANCE => window.instance,
        GWL_HWNDPARENT => super::family::parent_word(window.family),
        GWL_ID => super::family::menu_field(window.family, window.menu.as_ref().map(|menu| menu.handle)),
        GWL_STYLE => window.style,
        GWL_EXSTYLE => window.ex_style,
        GWL_USERDATA => window.user_data,
        _ if control_extra_bytes(index, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
        offset => match extra_word(&window.extra, offset) {
            Some(value) => value,
            None => return ctx.fail(WinError::INVALID_INDEX, 0),
        },
    };
    Ok(Reply::Return(value))
}

/// # 契約
/// - 拒む: `offset` から 4 バイトが追加のバイトの外なら `None`
/// - 後: その位置の小さい端の語
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], u32) -> Option<u32>)]
fn extra_word(extra: &[u8], offset: u32) -> Option<u32> {
    let start = usize::try_from(offset).ok()?;
    let bytes: [u8; 4] = extra.get(start..start.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の A 版 @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long_a(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongA", Encoding::Ansi, args)
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の W 版 @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long_w(ctx: &mut Ctx<'_, '_, User>, args: (u32, u32, u32)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongW", Encoding::Wide, args)
}

/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC (手続きの変換を測っていない)、測っていない様式 ([`super::place::style::style_rewrite_case`]) と拡張の様式 ([`super::place::style::ex_style_rewrite`]) の変化、モジュール・親・ゲストのクラスの子でないウィンドウの番号・コントロールの追加のバイトの書き換えなら `End`
/// - 後: 手続き・利用者の値・ゲストのクラスの子の番号 (guest/ownedtool.golden の id)・追加のバイトの語を `value` に替え、前の値を返す。様式と拡張の様式は WM_STYLECHANGING と WM_STYLECHANGED を送って前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書くか様式の列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (u32, u32, u32)) -> Result<Reply, End>)]
fn set_window_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, (hwnd, index, value): (u32, u32, u32)) -> Result<Reply, End> {
    if let Err(reply) = window_or_fail(ctx, hwnd, 0)? {
        return Ok(reply);
    }
    require_same_proc(ctx, api, encoding, Hwnd(hwnd), index)?;
    let window = ctx.dll_mut().windows.get_mut(&Hwnd(hwnd)).ok_or(state("ウィンドウが無い"))?;
    let old = match index {
        GWL_WNDPROC => core::mem::replace(&mut window.proc_addr, value),
        GWL_USERDATA => core::mem::replace(&mut window.user_data, value),
        GWL_STYLE => return super::place::style::set_style(ctx, api, Hwnd(hwnd), value),
        GWL_EXSTYLE => return super::place::style::set_ex_style(ctx, api, Hwnd(hwnd), value),
        GWL_ID if window.role == super::Role::Guest && let super::Family::Child { id, .. } = &mut window.family => core::mem::replace(id, value),
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID => {
            return Err(unsupported(api, User32Case::RewriteModuleParentId));
        }
        _ if control_extra_bytes(index, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
        offset => {
            let Some(old) = extra_word(&window.extra, offset) else {
                return ctx.fail(WinError::INVALID_INDEX, 0);
            };
            let start = usize::try_from(offset).map_err(|_| state("追加のバイトの位置"))?;
            if let Some(slot) = window.extra.get_mut(start..start.saturating_add(4)) {
                slot.copy_from_slice(&value.to_le_bytes());
            }
            old
        }
    };
    Ok(Reply::Return(old))
}
