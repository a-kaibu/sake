//! ウィンドウの値と追加のバイトを読み書きする関数: GetWindowLongA・GetWindowLongW・SetWindowLongA・SetWindowLongW と、x64 の DLL だけの
//! GetWindowLongPtrA・GetWindowLongPtrW・SetWindowLongPtrA・SetWindowLongPtrW。

use sake::guest::Ptr;
use sake::win::args::{Index, WindowWord};
use sake::win::portable::LongPtr;
use sake_user32_core::longs::{Halves, Reach, extra_exchanged};
use super::api::window_or_fail;
use super::{Encoding, Hwnd, User, desktop};
use sake::end::End;
use sake_save::Save;
use sake::win::api::{Api, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake_num::{Absent, OrAbsent as _};

/// GWL_* の番号。
const GWL_WNDPROC: u32 = (-4i32).cast_unsigned();
const GWL_HINSTANCE: u32 = (-6i32).cast_unsigned();
const GWL_HWNDPARENT: u32 = (-8i32).cast_unsigned();
const GWL_ID: u32 = (-12i32).cast_unsigned();
pub(super) const GWL_STYLE: u32 = (-16i32).cast_unsigned();
const GWL_EXSTYLE: u32 = (-20i32).cast_unsigned();
pub(super) const GWL_USERDATA: u32 = (-21i32).cast_unsigned();

/// 一つのウィンドウの、ポインタの幅の値の上の語 (下の語はウィンドウの欄)。LONG を書くと 0 に戻る。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(crate) struct LongHighs {
    /// GWLP_ID の上の語。
    #[save(1)]
    pub id: u32,
    /// GWLP_USERDATA の上の語。
    #[save(2)]
    pub user_data: u32,
}

/// 実装している関数。
pub static APIS: [Api; 8] = [
    row!(User32, "GetWindowLongA", portable get_window_long_a),
    row!(User32, "GetWindowLongW", portable get_window_long_w),
    row!(User32, "SetWindowLongA", portable set_window_long_a),
    row!(User32, "SetWindowLongW", portable set_window_long_w),
    row!(User32, "GetWindowLongPtrA", wide get_window_long_ptr_a),
    row!(User32, "GetWindowLongPtrW", wide get_window_long_ptr_w),
    row!(User32, "SetWindowLongPtrA", wide set_window_long_ptr_a),
    row!(User32, "SetWindowLongPtrW", wide set_window_long_ptr_w),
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
fn require_same_proc(ctx: &Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, hwnd: Hwnd, index: u32) -> Result<(), End> {
    match ctx.dll().encoding(hwnd) {
        Some(own) if own != encoding && index == GWL_WNDPROC => Err(unsupported(api, User32Case::OtherEncodingProc)),
        Some(_) | None => Ok(()),
    }
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の GetWindowLongA @test(sake::guests desktopwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index)) -> Result<Reply, End>)]
fn get_window_long_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Index)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongA", (Encoding::Ansi, Reach::Long), args)
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の GetWindowLongW @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index)) -> Result<Reply, End>)]
fn get_window_long_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Index)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongW", (Encoding::Wide, Reach::Long), args)
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の GetWindowLongPtrA @test(sake::guests x64longs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index)) -> Result<Reply, End>)]
fn get_window_long_ptr_a(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Index)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongPtrA", (Encoding::Ansi, Reach::LongPtr), args)
}

/// # 契約
/// - 拒む: [`get_window_long`] の拒むもの
/// - 後: [`get_window_long`] の GetWindowLongPtrW @test(sake::guests x64longs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`get_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index)) -> Result<Reply, End>)]
fn get_window_long_ptr_w(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, Index)) -> Result<Reply, End> {
    get_window_long(ctx, "GetWindowLongPtrW", (Encoding::Wide, Reach::LongPtr), args)
}

/// 幅 `reach` の関数の答え。
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
const fn answer(reach: Reach, value: u64) -> Reply {
    match reach {
        Reach::Long => Reply::Return(Halves::of(value).low),
        Reach::LongPtr => Reply::Return64(value),
    }
}

/// # 契約
/// - 拒む: ウィンドウと文字種の違う関数の GWL_WNDPROC (手続きの変換を測っていない)、最後のエラーを書けないか、コントロールの追加のバイトなら `End`。デスクトップの GWL_STYLE・GWL_EXSTYLE の他の番号 (Windows で測っていない) は `Unsupported`
/// - 後: 手続き・モジュール・様式・拡張の様式・利用者の値、子の親、子の番号か付けたメニュー (無ければ 0、guest/formmenu.golden)、0 以上の位置は追加のバイトの値 (LONG か LONG_PTR)。デスクトップは [`desktop::desktop_long`]、既定の IME のウィンドウは [`super::imewnd::long`] @test(sake::guests immwnd::the_default_host_matches_windows) @test(sake::guests desktopwin::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests x64longs::the_default_host_matches_windows)。無いウィンドウか範囲の外なら最後のエラーを付けて 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Encoding, Reach), (Hwnd, Index)) -> Result<Reply, End>)]
fn get_window_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (encoding, reach): (Encoding, Reach), (hwnd, index): (Hwnd, Index)) -> Result<Reply, End> {
    if hwnd.0 == desktop::DESKTOP {
        return desktop::desktop_long(index.0).map(|value| answer(reach, u64::from(value))).ok_or(unsupported(api, User32Case::UnmeasuredDesktopLong));
    }
    if encoding == Encoding::Wide && super::imewnd::is_own(ctx, hwnd.0)? {
        return super::imewnd::long(index.0);
    }
    require_same_proc(ctx, api, encoding, hwnd, index.0)?;
    let highs = ctx.dll().long_highs.get(&hwnd).copied().absent(Absent::Unset, LongHighs::default());
    let window = match window_or_fail(ctx, hwnd.0, 0)? {
        Ok(window) => window,
        Err(reply) => return Ok(reply),
    };
    let value = match index.0 {
        GWL_WNDPROC => u64::from(super::control::edit::shown_proc(ctx, hwnd)?),
        GWL_HINSTANCE => u64::from(window.instance),
        GWL_HWNDPARENT => u64::from(super::family::parent_word(window.family)),
        GWL_ID => Halves { low: super::family::menu_field(window.family, window.menu.as_ref().map(|menu| menu.handle)), high: highs.id }.whole(),
        GWL_STYLE => u64::from(window.style),
        GWL_EXSTYLE => u64::from(window.ex_style),
        GWL_USERDATA => Halves { low: window.user_data, high: highs.user_data }.whole(),
        _ if control_extra_bytes(index.0, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
        offset => {
            let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(state("ウィンドウが無い"))?;
            match extra_exchanged(&mut window.extra, offset, reach, None) {
                Some(value) => value,
                None => return ctx.fail(WinError::INVALID_INDEX, 0),
            }
        }
    };
    Ok(answer(reach, value))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongA @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_window_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongA", (Encoding::Ansi, Reach::Long), (hwnd, index, u64::from(value.0)))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongW @test(sake::guests widewin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_window_long_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongW", (Encoding::Wide, Reach::Long), (hwnd, index, u64::from(value.0)))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongPtrA @test(sake::guests x64longs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, LongPtr)) -> Result<Reply, End>)]
fn set_window_long_ptr_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, LongPtr)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongPtrA", (Encoding::Ansi, Reach::LongPtr), (hwnd, index, value.0))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongPtrW @test(sake::guests x64longs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, LongPtr)) -> Result<Reply, End>)]
fn set_window_long_ptr_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, LongPtr)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongPtrW", (Encoding::Wide, Reach::LongPtr), (hwnd, index, value.0))
}

/// 手続き・利用者の値・ゲストのクラスの子の番号 (guest/ownedtool.golden の id)・追加のバイトの値を `value` に替え、前の値を返す。様式と拡張の様式は WM_STYLECHANGING と WM_STYLECHANGED を送って前の値を返す。無いウィンドウか範囲の外なら最後のエラーを付けて 0。
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Encoding, Reach), (Hwnd, Index, u64)) -> Result<Reply, End>)]
fn set_window_long(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (encoding, reach): (Encoding, Reach), (hwnd, index, value): (Hwnd, Index, u64)) -> Result<Reply, End> {
    if let Err(reply) = window_or_fail(ctx, hwnd.0, 0)? {
        return Ok(reply);
    }
    require_same_proc(ctx, api, encoding, hwnd, index.0)?;
    let user = ctx.dll_mut();
    let highs = user.long_highs.entry(hwnd).or_default();
    let window = user.windows.get_mut(hwnd).ok_or(state("ウィンドウが無い"))?;
    let old = match index.0 {
        GWL_WNDPROC => {
            // ゲストの番地は 4 GiB より下なので、収まらない値は手続きにならない。
            let proc_addr = Ptr::new(value).near().ok_or(unsupported(api, User32Case::FarWindowProc))?;
            u64::from(core::mem::replace(&mut window.proc_addr, proc_addr.get()))
        }
        GWL_USERDATA => {
            let old = Halves { low: window.user_data, high: highs.user_data }.whole();
            let new = Halves::of(value);
            (window.user_data, highs.user_data) = (new.low, new.high);
            old
        }
        GWL_STYLE => return super::place::style::set_style(ctx, api, hwnd, (Halves::of(value).low, reach)),
        GWL_EXSTYLE => return super::place::style::set_ex_style(ctx, api, hwnd, Halves::of(value).low),
        GWL_ID if window.role.guest_class() && let super::Family::Child { id, .. } = &mut window.family => {
            let old = Halves { low: *id, high: highs.id }.whole();
            let new = Halves::of(value);
            (*id, highs.id) = (new.low, new.high);
            old
        }
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID => {
            return Err(unsupported(api, User32Case::RewriteModuleParentId));
        }
        _ if control_extra_bytes(index.0, matches!(window.role, super::Role::Control(_))) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
        offset => {
            let Some(old) = extra_exchanged(&mut window.extra, offset, reach, Some(value)) else {
                return ctx.fail(WinError::INVALID_INDEX, 0);
            };
            old
        }
    };
    Ok(answer(reach, old))
}
