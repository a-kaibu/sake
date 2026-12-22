//! 画面の大きさを替える ChangeDisplaySettingsA (CDS_FULLSCREEN と、始めの大きさへ戻す NULL)。
//!
//! 今と同じ大きさ、測った大きさ ([`Screen`])、始めの大きさ (NULL) に替える (guest/screenhd.golden・fullwin.golden)。体験版
//! 2199 は今と同じ大きさで全画面にする。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::run::Screen;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::user32::family::listed;
use crate::win::user32::display::{BITS, DM_SIZE, SIZES};
use crate::win::user32::seq::{self, Check, Done, Param, Send, Step};

/// WM_DISPLAYCHANGE。
pub(in crate::win::user32) const WM_DISPLAYCHANGE: u32 = 0x007E;
/// DISP_CHANGE_SUCCESSFUL・DISP_CHANGE_BADMODE。
const DISP_CHANGE_SUCCESSFUL: u32 = 0;
const DISP_CHANGE_BADMODE: u32 = (-2i32).cast_unsigned();
/// CDS_FULLSCREEN。
const CDS_FULLSCREEN: u32 = 4;
/// dmSize が DEVMODEA の全体 (dmPanningHeight まで) で dmDriverExtra が 0 の語。
const DEVMODE_WHOLE: u32 = 0x9C;
/// DEVMODEA の dmPelsWidth の位置。
const DM_WIDTH: u32 = 108;
/// DM_PELSWIDTH | DM_PELSHEIGHT。
const SIZE_FIELDS: u32 = 0x0018_0000;

/// ChangeDisplaySettingsA の求め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum Request {
    /// 今の大きさのまま。
    Same,
    /// 測った別の大きさへ。
    Switch(Screen),
    /// 一覧に無い大きさ (DISP_CHANGE_BADMODE)。
    Missing,
}

/// 今の画面 `now` で大きさ `size` を求めたときの扱い。
///
/// # 契約
/// - 拒む: 一覧 ([`SIZES`]) にあるが替えた後を測っていない大きさなら `UnmeasuredDisplaySize`
/// - 後: 今と同じ大きさ、測った大きさ ([`Screen`])、一覧に無い大きさのどれか @kani(user_display_request)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Screen, (u32, u32)) -> Result<Request, User32Case>)]
pub(in crate::win::user32) fn request(now: Screen, size: (u32, u32)) -> Result<Request, User32Case> {
    let is = |screen: Screen| {
        let (width, height) = screen.size();
        (width.cast_unsigned(), height.cast_unsigned()) == size
    };
    if is(now) {
        return Ok(Request::Same);
    }
    if let Some(screen) = Screen::ALL.into_iter().find(|screen| is(*screen)) {
        return Ok(Request::Switch(screen));
    }
    if SIZES.contains(&size) { Err(User32Case::UnmeasuredDisplaySize) } else { Ok(Request::Missing) }
}

/// DEVMODEA `mode` の幅と高さを読む。
///
/// # 契約
/// - 拒む: dmSize が 0x9C で dmDriverExtra が 0 でないか dmFields が DM_PELSWIDTH | DM_PELSHEIGHT でないか読めなければ `End` (測っていない)
/// - 後: dmPelsWidth と dmPelsHeight
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを借りて読んだ後で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<(u32, u32), End>)]
fn requested_size(ctx: &mut Ctx<'_, '_, User>, api: &'static str, mode: u32) -> Result<(u32, u32), End> {
    let base = Va::new(mode);
    let head: [u32; 2] = abi::read_value(ctx.core().process, ctx.env(), base.wrapping_add(DM_SIZE)).or_unsupported(api, User32Case::OtherDisplayMode)?;
    if head != [DEVMODE_WHOLE, SIZE_FIELDS] {
        return Err(unsupported(api, User32Case::OtherDisplayMode));
    }
    let [width, height]: [u32; 2] = abi::read_value(ctx.core().process, ctx.env(), base.wrapping_add(DM_WIDTH)).or_unsupported(api, User32Case::OtherDisplayMode)?;
    Ok((width, height))
}

/// # 契約
/// - 拒む: CDS_FULLSCREEN でない旗 (NULL なら 0 でない旗。試しは [`super::change`] が答える)、[`requested_size`] の拒む DEVMODEA、替えた後を測っていない大きさ、ウィンドウのあるときに始めの大きさへ戻す求め、見えるウィンドウのあるときに大きさを変える求め、呼んだスレッドの一つの親の無いウィンドウの他に親の無いウィンドウがあるときなら `End`
/// - 後: 今と同じ大きさはそのままで、測った別の大きさは画面の大きさを替えてカーソルを新しい画面の中央へ置き、親の無いウィンドウがあれば最後のエラーを 0 にして WM_DISPLAYCHANGE (wParam 32、lParam は新しい幅と高さ。子には送らない) を送り、DISP_CHANGE_SUCCESSFUL。一覧に無い大きさは何も変えずに DISP_CHANGE_BADMODE。NULL は始めの大きさへ戻し、もうそうなら何も送らずに DISP_CHANGE_SUCCESSFUL @test(sake::guests screenhd::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests fullpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画面の大きさを替えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn switch(ctx: &mut Ctx<'_, '_, User>, (mode, flags): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "ChangeDisplaySettingsA";
    let at = ctx.at();
    if flags != if mode == 0 { 0 } else { CDS_FULLSCREEN } {
        return Err(unsupported(API, User32Case::DisplayChangeFlags));
    }
    let now = ctx.dll().desktop.screen;
    let asked = if mode == 0 {
        let home = ctx.dll().desktop.home;
        if home == now {
            return Ok(Reply::Return(DISP_CHANGE_SUCCESSFUL));
        }
        Request::Switch(home)
    } else {
        let size = requested_size(ctx, API, mode)?;
        request(now, size).map_err(|case| unsupported(API, case))?
    };
    let screen = match asked {
        Request::Missing => return Ok(Reply::Return(DISP_CHANGE_BADMODE)),
        Request::Same => now,
        Request::Switch(screen) => screen,
    };
    let mut tops = ctx.dll().windows.iter().filter(|(_, window)| listed(window.family));
    let top = tops.next().map(|(hwnd, window)| (*hwnd, window.thread, window.visible));
    if tops.next().is_some() || top.is_some_and(|(_, thread, _)| thread != at.thread) {
        return Err(unsupported(API, User32Case::DisplayChangeOtherWindows));
    }
    if screen != now {
        if top.is_some_and(|(_, _, visible)| visible || mode == 0) {
            return Err(unsupported(API, User32Case::DisplaySizeWithWindows));
        }
        ctx.dll_mut().desktop.switch(screen);
    }
    let Some((hwnd, ..)) = top else { return Ok(Reply::Return(DISP_CHANGE_SUCCESSFUL)) };
    let (width, height) = screen.size();
    let told = Step::Send(Send { hwnd, message: WM_DISPLAYCHANGE, wparam: Param::Value(BITS), lparam: Param::Value(height.cast_unsigned() << 16 | width.cast_unsigned()), check: Check::Nothing });
    seq::run(ctx, at.thread, vec![Step::Succeed, told], Done::Value(DISP_CHANGE_SUCCESSFUL))
}
