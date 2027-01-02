//! 題名の欄の無い子ウィンドウの範囲を置く (guest/flatform.golden と guest/scrollframe.golden)。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_user32_core::scroll::{How, SIF_ALL, SIF_PAGE, SIF_POS, SIF_RANGE, merged};

use super::memory::remember;
use super::target::{FRAMED_UNMOVED, Seen, placing, put_child};
use super::{Range, Side, put, refused};
use crate::cases::User32Case;
use crate::seq::{Check, Done, Param, Send, Step};
use crate::defproc::WM_ERASEBKGND;
use sake_user32_core::listview::bars::strip;
use crate::{Hwnd, User};

/// クライアントを決める前 (`creating`) か隠れた子の、枠を変えないウィンドウ `hwnd` の範囲を置く。
///
/// # 契約
/// - 拒む: SIF_ALL でない mask と [`Scroll::quiet`] の拒むものなら `End`
/// - 後: 範囲を覚えて 0。子は最後のエラーを ERROR_INVALID_HANDLE にし、クライアントを決める前は変えない @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Side, (u32, Range), bool) -> Result<Reply, End>)]
pub(super) fn quiet_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, side: Side, (mask, given): (u32, Range), creating: bool) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let (scroll, style) = (ctx.dll().scrolls.of(hwnd), window.style);
    let range = given.fitted().filter(|_| mask == SIF_ALL).ok_or(unsupported(api, User32Case::ScrollOtherCall))?;
    let after = scroll.quiet(side, range, style, !creating).map_err(|case| unsupported(api, refused(case)))?;
    remember(ctx, hwnd, after, style)?;
    if creating { Ok(Reply::Return(0)) } else { ctx.fail(WinError::INVALID_HANDLE, 0) }
}

/// 隠れた親の中の子 `hwnd` の範囲の、`mask` の指す欄を置く。
///
/// # 契約
/// - 拒む: SIF_ALL の外の旗を持つか範囲・ページ・位置のどれも指さない mask、枠を測っていないウィンドウ、長さが 31 ビットに収まらない範囲、[`Scroll::settle`] の拒むものなら `End`
/// - 後: 指す欄を置き、最大が最小より小さければ最大を最小にして収め ([`merged`]・[`Range::upright`]・[`Scroll::settle`])、様式が変われば枠を変える列を送り、収めた位置を返す @test(sake::guests scrollframe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Side, (u32, Range)) -> Result<Reply, End>)]
pub(super) fn hidden_child_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, side: Side, (mask, given): (u32, Range)) -> Result<Reply, End> {
    if mask & !SIF_ALL != 0 || mask & (SIF_RANGE | SIF_PAGE | SIF_POS) == 0 {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let at = ctx.at();
    let style = crate::menu::set::own_frame(ctx, api, at, hwnd.0)?.style;
    let scroll = ctx.dll().scrolls.of(hwnd);
    let range = merged(scroll.memory.ranges().get(side), mask, given).upright().fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    let settled = scroll.settle(How::Child, side, range, style).map_err(|case| unsupported(api, refused(case)))?;
    put(ctx, api, hwnd, &settled, false, Done::Value(range.pos.cast_unsigned()))
}

/// 見える親の中の、題名の欄の無い見える子 `hwnd` の範囲を置く (`redraw` は棒の描き直しを求めるか)。
///
/// # 契約
/// - 拒む: SIF_ALL でない mask (Windows で測っていない)、[`placing`] と [`target::put_child`] の拒むもの、最大が最小より小さいか長さが 31 ビットに収まらない範囲なら `End`
/// - 後: 範囲を覚え、様式が変われば枠を変える列を送り、収めた位置を返す。無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE @test(sake::guests childinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Side, (u32, Range), bool) -> Result<Reply, End>)]
pub(super) fn shown_child_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, side: Side, (mask, given): (u32, Range), redraw: bool) -> Result<Reply, End> {
    if mask != SIF_ALL {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let Some((scroll, style)) = placing(ctx, api, hwnd, Seen::Child)? else { return crate::imewnd::missing(ctx, hwnd.0, crate::imewnd::Answer(0)) };
    let range = given.fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    let settled = scroll.settle(How::Child, side, range, style).map_err(|case| unsupported(api, refused(case)))?;
    put_child(ctx, api, hwnd, (settled, style, How::Child), redraw, Done::Value(range.pos.cast_unsigned()))
}

/// 画面に出す SysListView32 `hwnd` のバー `side` を、隠れた親か見える親の中の子の SetScrollInfo (SIF_ALL) と同じに置く段。
///
/// # 契約
/// - 拒む: [`Scroll::settle`] の拒むものなら `End`
/// - 後: 範囲を覚え、様式が変われば枠を変える段。無いウィンドウは段なし @test(sake::guests listscroll::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 範囲を覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Side, Range) -> Result<Vec<Step>, End>)]
pub(crate) fn list_range(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, side: Side, range: Range) -> Result<Vec<Step>, End> {
    const API: &str = "ListViewScroll";
    let Some(style) = ctx.dll().window(hwnd.0).map(|window| window.style) else { return Ok(Vec::new()) };
    let scroll = ctx.dll().scrolls.of(hwnd);
    let settled = scroll.settle(How::Child, side, range, style).map_err(|case| unsupported(API, refused(case)))?;
    remember(ctx, hwnd, settled.scroll, settled.style)?;
    if settled.style == style {
        return Ok(Vec::new());
    }
    let mut steps = crate::menu::set::kept_steps(ctx, hwnd)?;
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let (client, family) = (window.client(), window.family);
    // 現れたバーの帯は親が消す。
    if let (crate::Family::Child { parent, .. }, Some(area)) = (family, strip(client, settled.style & !style)) {
        let origin = ctx.dll().window(parent.0).ok_or(sake::win::state("範囲を置くウィンドウの親が無い"))?.client();
        let local = [area.left.saturating_sub(origin.left), area.top.saturating_sub(origin.top), area.right.saturating_sub(origin.left), area.bottom.saturating_sub(origin.top)];
        steps.push(Step::Send(Send { hwnd: parent, message: WM_ERASEBKGND, wparam: Param::StripDc(local), lparam: Param::Value(0), check: Check::Nothing }));
    }
    steps.extend(crate::child::nonclient::remeasure_steps(ctx.dll(), hwnd, FRAMED_UNMOVED));
    Ok(steps)
}
