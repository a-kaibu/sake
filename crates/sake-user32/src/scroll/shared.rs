//! [`super`] の関数を、呼ばれた関数の名前を受け取る形にしたもの (comctl32 の FlatSB_* が user32 の処理を使う)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, Number, ScrollBar};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_num::{Absent, OrAbsent};
use sake_user32_core::scroll::{How, LastError, Memory, Range, Ranges, Settled, Side};
use sake_user32_core::scrollread;

use super::target::{self, Seen, placing};
use super::{Done, Hwnd, SB_CTL, put, read, refused, sides};
use crate::User;
use crate::cases::User32Case;

/// GetScrollPos の処理を `api` の名で行う (comctl32 の FlatSB_GetScrollPos)。
///
/// # 契約
/// - 拒む: [`scrollread::get_scroll_pos`] の拒むもの
/// - 後: [`scrollread::get_scroll_pos`] の答えと最後のエラー @test(sake::guests qlieform::the_default_host_matches_windows)
pub fn position(ctx: &mut Ctx<'_, '_, User>, api: &'static str, args: (Hwnd, ScrollBar)) -> Result<Reply, End> {
    let outcome = scrollread::get_scroll_pos(read(ctx), args);
    sake::win::step::concluded(ctx, api, outcome)
}

/// GetScrollInfo の処理を `api` の名で行う (comctl32 の FlatSB_GetScrollInfo)。
///
/// # 契約
/// - 拒む: [`scrollread::get_scroll_info`] の拒むもの
/// - 後: [`scrollread::get_scroll_info`] の答えと最後のエラー @test(sake::guests flatinfo6::the_default_host_matches_windows)
pub fn get_info(ctx: &mut Ctx<'_, '_, User>, api: &'static str, args: (Hwnd, ScrollBar, Va)) -> Result<Reply, End> {
    let outcome = scrollread::get_scroll_info(read(ctx), args);
    sake::win::step::concluded(ctx, api, outcome)
}

/// GetScrollRange の処理を `api` の名で行う (comctl32 の FlatSB_GetScrollRange)。
///
/// # 契約
/// - 拒む: [`scrollread::get_scroll_range`] の拒むもの
/// - 後: [`scrollread::get_scroll_range`] の答えと最後のエラー @test(sake::guests flatinfo6::the_default_host_matches_windows)
pub fn get_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, args: (Hwnd, ScrollBar, Va, Va)) -> Result<Reply, End> {
    let outcome = scrollread::get_scroll_range(read(ctx), args);
    sake::win::step::concluded(ctx, api, outcome)
}

/// ShowScrollBar。
///
/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) と、[`placing`] と [`Scroll::show`] の拒むものなら `End`
/// - 後: 無いバーは FALSE と ERROR_INVALID_PARAMETER、無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE。他はバーを出し入れして TRUE。プロセスで初めて出したときの最後のエラーは 0 @test(sake::guests showbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Bool32)) -> Result<Reply, End>)]
pub(super) fn show_scroll_bar(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, show): (Hwnd, ScrollBar, Bool32)) -> Result<Reply, End> {
    show_bar(ctx, "ShowScrollBar", (hwnd, bar, show))
}

/// [`show_scroll_bar`] の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`show_scroll_bar`] の拒むもの
/// - 後: [`show_scroll_bar`] の答え @test(sake::guests flatinfo6::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar, Bool32)) -> Result<Reply, End>)]
pub fn show_bar(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, show): (Hwnd, ScrollBar, Bool32)) -> Result<Reply, End> {
    if bar.0 == SB_CTL {
        return Err(unsupported(api, User32Case::ScrollOtherBar));
    }
    if sides(bar.0).is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some((mut scroll, mut style)) = placing(ctx, api, hwnd, Seen::Refused)? else { return crate::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(FALSE)) };
    for side in sides(bar.0) {
        (scroll, style) = scroll.show(*side, show.0 != 0, style).map_err(|case| unsupported(api, refused(case)))?;
    }
    let first = show.0 != 0 && !core::mem::replace(&mut ctx.dll_mut().scroll_shown, true);
    let settled = Settled { scroll, style, error: first.then_some(LastError::Success), draws: 0 };
    put(ctx, api, hwnd, &settled, false, Done::Value(TRUE))
}

/// EnableScrollBar。
///
/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) と、[`placing`] と [`Scroll::enable`] の拒むものなら `End`
/// - 後: 無いバーは FALSE と ERROR_INVALID_PARAMETER、無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE。矢印の使える使えないが変われば覚えて TRUE、変わらなければ FALSE @test(sake::guests showbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Number)) -> Result<Reply, End>)]
pub(super) fn enable_scroll_bar(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, arrows): (Hwnd, ScrollBar, Number)) -> Result<Reply, End> {
    enable_bar(ctx, "EnableScrollBar", (hwnd, bar, arrows))
}

/// [`enable_scroll_bar`] の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`enable_scroll_bar`] の拒むもの
/// - 後: [`enable_scroll_bar`] の答え @test(sake::guests flatinfo6::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar, Number)) -> Result<Reply, End>)]
pub fn enable_bar(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, arrows): (Hwnd, ScrollBar, Number)) -> Result<Reply, End> {
    if bar.0 == SB_CTL {
        return Err(unsupported(api, User32Case::ScrollOtherBar));
    }
    if sides(bar.0).is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some((scroll, style)) = placing(ctx, api, hwnd, Seen::Refused)? else { return crate::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(FALSE)) };
    let wanted = sides(bar.0).iter().fold(scroll.arrows, |all, side| all.with(*side, arrows.0));
    let Some((scroll, error)) = scroll.enable(wanted).map_err(|case| unsupported(api, refused(case)))? else { return Ok(Reply::Return(FALSE)) };
    let settled = Settled { scroll, style, error, draws: 0 };
    put(ctx, api, hwnd, &settled, false, Done::Value(TRUE))
}

/// SetScrollRange。
///
/// # 契約
/// - 拒む: [`placing`] の拒むものと [`Scroll::settle`] の拒むものなら `End`
/// - 後: 無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE、最大が最小より小さいか差が 31 ビットに収まらなければ FALSE と ERROR_INVALID_SCROLLBAR_RANGE。他は範囲を置いて (ページは残し、位置は収める) TRUE @test(sake::guests scrollbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Number, Number, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_scroll_range(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, min, max, redraw): (Hwnd, ScrollBar, Number, Number, Bool32)) -> Result<Reply, End> {
    set_range(ctx, "SetScrollRange", (hwnd, bar, min, max, redraw))
}

/// [`set_scroll_range`] の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`set_scroll_range`] の拒むもの
/// - 後: [`set_scroll_range`] の答え @test(sake::guests flatinfo6::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar, Number, Number, Bool32)) -> Result<Reply, End>)]
pub fn set_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, min, max, redraw): (Hwnd, ScrollBar, Number, Number, Bool32)) -> Result<Reply, End> {
    let Some(side) = Side::of(bar.0) else { return crate::control::scrollbar::set_range(ctx, api, (hwnd, bar.0), (min.0.cast_signed(), max.0.cast_signed(), redraw.0 != 0)) };
    let Some((scroll, style)) = placing(ctx, api, hwnd, Seen::Child)? else { return crate::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(FALSE)) };
    let (min, max) = (min.0.cast_signed(), max.0.cast_signed());
    let old = scroll.memory.shown().absent(Absent::Unset, Ranges::DEFAULT).get(side);
    let Some(range) = (Range { min, max, ..old }).fitted() else { return ctx.fail(WinError::INVALID_SCROLLBAR_RANGE, FALSE) };
    let settled = scroll.settle(How::Range, side, range, style).map_err(|case| unsupported(api, refused(case)))?;
    target::put_child(ctx, api, hwnd, (settled, style, How::Range), redraw.0 != 0, Done::Value(TRUE))
}

/// SetScrollPos。
///
/// # 契約
/// - 拒む: [`placing`] の拒むものと [`Scroll::settle`] の拒むものなら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE、覚えの無いウィンドウは 0 と ERROR_NO_SCROLLBARS。他は位置を収めて置き、前の位置を返す @test(sake::guests scrollbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Number, Bool32)) -> Result<Reply, End>)]
pub(super) fn set_scroll_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, pos, redraw): (Hwnd, ScrollBar, Number, Bool32)) -> Result<Reply, End> {
    set_pos(ctx, "SetScrollPos", (hwnd, bar, pos, redraw))
}

/// [`set_scroll_pos`] の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: [`set_scroll_pos`] の拒むもの
/// - 後: [`set_scroll_pos`] の答え @test(sake::guests flatinfo6::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar, Number, Bool32)) -> Result<Reply, End>)]
pub fn set_pos(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, pos, redraw): (Hwnd, ScrollBar, Number, Bool32)) -> Result<Reply, End> {
    let Some(side) = Side::of(bar.0) else { return crate::control::scrollbar::set_pos(ctx, api, (hwnd, bar.0), (pos.0.cast_signed(), redraw.0 != 0)) };
    let Some((scroll, style)) = placing(ctx, api, hwnd, Seen::Child)? else { return crate::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(0)) };
    if scroll.memory == Memory::Absent {
        return ctx.fail(WinError::NO_SCROLLBARS, 0);
    }
    let old = scroll.memory.shown().absent(Absent::Unset, Ranges::DEFAULT).get(side);
    let range = (Range { pos: pos.0.cast_signed(), ..old }).fitted().ok_or(sake::win::state("覚えた範囲が収まらない"))?;
    let settled = scroll.settle(How::Position, side, range, style).map_err(|case| unsupported(api, refused(case)))?;
    target::put_child(ctx, api, hwnd, (settled, style, How::Position), redraw.0 != 0, Done::Value(old.pos.cast_unsigned()))
}
