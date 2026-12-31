//! ウィンドウの値と追加のバイトを読み書きする関数: GetWindowLongA・GetWindowLongW・SetWindowLongA・SetWindowLongW と、x64 の DLL だけの
//! GetWindowLongPtrA・GetWindowLongPtrW・SetWindowLongPtrA・SetWindowLongPtrW。

use sake::guest::Ptr;
use sake::win::args::{Index, WindowWord};
use sake::win::portable::LongPtr;
use sake_user32_core::longs::get::{self, EditProcedure, GWL_EXSTYLE, GWL_HINSTANCE, GWL_HWNDPARENT, GWL_ID, GWL_WNDPROC, control_extra_bytes};
use sake_user32_core::longs::{Halves, Reach, extra_exchanged};
use sake_user32_core::stray::Strays;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::api::Dll;
use sake_save::Save;
use core::fmt::Debug;
use super::api::window_or_fail;
use super::{Encoding, Hwnd, User, desktop};
use sake::end::End;
use sake::win::api::{Api, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};

pub(super) use sake_user32_core::windowwords::calls::{GWL_STYLE, GWL_USERDATA};

/// 実装している関数。
pub static APIS: [Api; 8] = [
    row!(User32, "GetWindowLongA", step(reading) get::GetLong<false, false>),
    row!(User32, "GetWindowLongW", step(reading) get::GetLong<true, false>, crate::frame::FirstUse::SIZED),
    row!(User32, "SetWindowLongA", portable set_window_long_a),
    row!(User32, "SetWindowLongW", portable set_window_long_w, crate::frame::FirstUse::SIZED),
    row!(User32, "GetWindowLongPtrA", wide step(reading) get::GetLong<false, true>),
    row!(User32, "GetWindowLongPtrW", wide step(reading) get::GetLong<true, true>, crate::frame::FirstUse::SIZED),
    row!(User32, "SetWindowLongPtrA", wide set_window_long_ptr_a),
    row!(User32, "SetWindowLongPtrW", wide set_window_long_ptr_w, crate::frame::FirstUse::SIZED),
];

/// GetWindowLong・SetWindowLong の番号 `index` を、文字種 `encoding` の関数がそのまま扱えるか確かめる。
///
/// # 契約
/// - 拒む: GWL_WNDPROC で、ウィンドウの文字種が `encoding` と違えば `Unsupported`
/// - 後: 他の番号か、無いウィンドウか、文字種の同じウィンドウなら `Ok(())` @test(sake::guests widewin::the_default_host_matches_windows)
fn require_same_proc(ctx: &Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, hwnd: Hwnd, index: u32) -> Result<(), End> {
    match ctx.dll().encoding(hwnd) {
        Some(own) if own != encoding && index == GWL_WNDPROC => Err(unsupported(api, User32Case::OtherEncodingProc)),
        Some(_) | None => Ok(()),
    }
}

/// 幅 `reach` の関数の答え。
const fn answer(reach: Reach, value: u64) -> Reply {
    match reach {
        Reach::Long => Reply::Return(Halves::of(value).low),
        Reach::LongPtr => Reply::Return64(value),
    }
}

/// 読む関数の借りる状態。
fn reading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> get::View<'a> {
    let thread = ctx.thread();
    let user: &User = ctx.dll();
    get::View {
        windows: &user.windows,
        words: &user.words,
        menus: &user.bars,
        facts: user,
        strays: Strays { combo: &user.inherited, ime: &user.ime_windows },
        ime: &user.ime_windows,
        thread,
        desktop: Hwnd(desktop::DESKTOP),
    }
}

impl get::Facts for User {
    fn encoding(&self, hwnd: Hwnd) -> Option<Encoding> {
        User::encoding(self, hwnd)
    }

    fn control(&self, hwnd: Hwnd) -> bool {
        matches!(self.roles.of(hwnd), super::Role::Control(_))
    }

    fn own_edit(&self, hwnd: Hwnd) -> bool {
        super::control::edit::own_edit(self, hwnd)
    }
}

impl Carry<User> for EditProcedure {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(crate::needs::api_gate(ctx, Dll::Sakeuser32, "EditProcA")?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("その場で済む入口の番地の頼みに、済んだ知らせが届いた"))
    }
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongA @test(sake::guests ovlstatic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_window_long_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongA", (Encoding::Ansi, Reach::Long), (hwnd, index, u64::from(value.0)))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongW @test(sake::guests widewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, WindowWord)) -> Result<Reply, End>)]
fn set_window_long_w(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, WindowWord)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongW", (Encoding::Wide, Reach::Long), (hwnd, index, u64::from(value.0)))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongPtrA @test(sake::guests x64longs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, Index, LongPtr)) -> Result<Reply, End>)]
fn set_window_long_ptr_a(ctx: &mut Ctx<'_, '_, User>, (hwnd, index, value): (Hwnd, Index, LongPtr)) -> Result<Reply, End> {
    set_window_long(ctx, "SetWindowLongPtrA", (Encoding::Ansi, Reach::LongPtr), (hwnd, index, value.0))
}

/// # 契約
/// - 拒む: [`set_window_long`] の拒むもの
/// - 後: [`set_window_long`] の SetWindowLongPtrW @test(sake::guests x64longs::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`set_window_long`] の失敗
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
    let role = ctx.dll().roles.of(hwnd);
    let (guest, control) = (role.guest_class(), matches!(role, super::Role::Control(_)));
    let user = ctx.dll_mut();
    let window = user.windows.get_mut(hwnd).ok_or(state("ウィンドウが無い"))?;
    let old = match index.0 {
        GWL_WNDPROC => {
            // ゲストの番地は 4 GiB より下なので、収まらない値は手続きにならない。
            let proc_addr = Ptr::new(value).near().ok_or(unsupported(api, User32Case::FarWindowProc))?;
            u64::from(core::mem::replace(&mut window.proc_addr, proc_addr.get()))
        }
        GWL_USERDATA => {
            user.words.set_user_data(hwnd, value)
        }
        GWL_STYLE => return super::place::style::set_style(ctx, api, hwnd, (Halves::of(value).low, reach)),
        GWL_EXSTYLE => return super::place::style::set_ex_style(ctx, api, hwnd, Halves::of(value).low),
        GWL_ID if guest && let super::Family::Child { id, .. } = &mut window.family => {
            let old = Halves { low: *id, high: user.words.id_high(hwnd) }.whole();
            let new = Halves::of(value);
            *id = new.low;
            user.words.set_id_high(hwnd, new.high);
            old
        }
        GWL_HINSTANCE | GWL_HWNDPARENT | GWL_ID => {
            return Err(unsupported(api, User32Case::RewriteModuleParentId));
        }
        _ if control_extra_bytes(index.0, control) => return Err(unsupported(api, User32Case::ControlExtraBytes)),
        offset => {
            let Some(old) = extra_exchanged(user.words.extra_mut(hwnd), offset, reach, Some(value)) else {
                return ctx.fail(WinError::INVALID_INDEX, 0);
            };
            old
        }
    };
    Ok(answer(reach, old))
}
