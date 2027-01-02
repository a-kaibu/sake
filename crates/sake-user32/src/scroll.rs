//! ウィンドウの縦横のスクロールバーの範囲: SetScrollInfo・GetScrollInfo・GetScrollPos と、comctl32 の FlatSB_SetScrollInfo・
//! FlatSB_GetScrollPos の処理。
//!
//! Windows 実機 (guest/scrollbars.golden の 69 通りの台本と guest/wizform.golden、隠れた題名の欄のあるウィンドウ) で測った規則:
//! - ウィンドウの覚えは、縦横の二つの範囲の組が有るか無いか。範囲を置くと有るになり、もう一方は 0..100・ページ 0・位置 0 で始まる。
//!   ページは範囲の長さまで、位置は最後のページの頭までに収める。答えは収めた位置。
//! - ページが範囲に足りない (`page <= max - min`) バーを様式 (WS_HSCROLL・WS_VSCROLL) に現し、足りるバーを消す。様式が変われば枠を
//!   変える SetWindowPos と同じ列を送る ([`super::menu::set`])。
//! - 置いた後にどちらの範囲もページに足りれば、覚えを捨てて ERROR_NO_SCROLLBARS。その呼び出しが枠も変えたなら、GetScrollInfo だけは既定の範囲の組を答える ([`Memory::Erased`])。
//! - 他の最後のエラーは [`Trail`]: バーの見えないまま枠を変えなかった呼び出しの次の呼び出しと、最後のバーを消した呼び出しは 0 に
//!   し、他は変えない。
//! - 位置だけ (SIF_POS) は、覚えが無ければ 0 と ERROR_NO_SCROLLBARS、有れば位置を収めて置き、最後のエラーは変えない。
//! - 見えるウィンドウでも、バーの無いまま変わらなければ同じで、描き直しは来ない (guest/wizbar.golden)。
//! - ウィンドウの題名の欄のアイコンをまだ尋ねていなければ、最後に尋ねる ([`super::caption::ask_icons`])。メニューの行があれば、題名の欄を
//!   描き直す数だけ WM_UAHINITMENU も送る (guest/formmenu.golden)。
//! - クライアントを決める前の WM_NCCREATE の間は範囲を置くだけで、両方の範囲がページに足りても覚えを捨てず、最後のエラーも変えない
//!   (guest/flatsb.golden)。
//! - 隠れた子 (guest/flatform.golden) は覚えを捨てず、両方が 0..0 になるともう片方を既定の範囲に戻す。最後のエラーは
//!   ERROR_INVALID_HANDLE で、何も送らない。

use sake_user32_core::template::Styles;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, unsupported};
use sake::win::args::{Bool32, ScrollBar};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::step::Guest as Caller;
use sake_user32_core::scrollread;
use sake_user32_core::stray::Strays;
use super::family::WS_CHILD;
use super::Hwnd;
mod child;
mod memory;
mod target;
mod shared;
pub use shared::{enable_bar, get_info, get_range, position, set_pos, set_range, show_bar};
use shared::{enable_scroll_bar, set_scroll_pos, set_scroll_range, show_scroll_bar};
#[cfg(kani)]
mod proofs;
pub(crate) use child::{Client, list_ranges};
use child::{hidden_child_range, quiet_range, shown_child_range};

use memory::{remember, shown_unchanged};
pub(super) use memory::hold;
pub use sake_user32_core::scroll::Scroll;
pub(super) use sake_user32_core::scroll::{Range, Ranges};
use sake_user32_core::scroll::{How, LastError, Refusal, SIF_ALL, SIZE, Settled, Side};
use super::seq::{self, Done, Step};

/// スクロールバーの範囲の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "SetScrollInfo", portable set_scroll_info),
    row!(User32, "GetScrollInfo", pure(read) scrollread::get_scroll_info),
    row!(User32, "GetScrollPos", pure(read) scrollread::get_scroll_pos),
    row!(User32, "SetScrollRange", portable set_scroll_range),
    row!(User32, "SetScrollPos", portable set_scroll_pos),
    row!(User32, "GetScrollRange", pure(read) scrollread::get_scroll_range),
    row!(User32, "ShowScrollBar", portable show_scroll_bar),
    row!(User32, "EnableScrollBar", enable_scroll_bar),
];

/// SB_CTL。
const SB_CTL: u32 = 2;
/// SB_BOTH。
const SB_BOTH: u32 = 3;
/// SIF_POS。
const SIF_POS: u32 = 0x04;
/// SIF_ALL と SIF_DISABLENOSCROLL。
const SIF_ALL_DISABLE: u32 = SIF_ALL | 0x08;

/// # 契約
/// - 拒む: [`place_range`] の拒むもの
/// - 後: [`place_range`] の答え @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`place_range`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
fn set_scroll_info(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    place_range(ctx, "SetScrollInfo", args)
}

/// SetScrollInfo の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: SB_HORZ・SB_VERT 以外のバー、大きさが 28 でない SCROLLINFO、[`quiet_range`] か [`framed_range`] の拒むもの、題名の欄の無い、子でないか見える親の中の見えるウィンドウなら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE。SCROLLINFO に触れられなければ access violation。クライアントを決める前のウィンドウと隠れた子は [`quiet_range`]、隠れた親の中の子は [`hidden_child_range`]、他は [`framed_range`] の答え @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests scrollframe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
pub fn place_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, info, redraw): (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    let (hwnd, bar, info, redraw) = (hwnd.0, bar.0, info.get(), redraw.0);
    let Some(side) = Side::of(bar) else { return super::control::scrollbar::set_info(ctx, api, (Hwnd(hwnd), bar), (info, redraw != 0)) };
    let Some(_) = ctx.dll().window(hwnd) else { return super::imewnd::missing(ctx, hwnd, crate::imewnd::Answer(0)) };
    super::paint::own(ctx, api, hwnd)?;
    let super::control::scrollbar::Info { size, mask, given } = match super::control::scrollbar::read_info(ctx, info)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    if size != SIZE {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let window = ctx.dll().window(hwnd).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let creating = matches!(window.life, super::Life::Unborn | super::Life::Creating) && ctx.dll().paints.get(Hwnd(hwnd)).is_some_and(|paint| paint.border == super::Border::Raw);
    if creating || !super::frame::captioned(window.style) && window.style & WS_CHILD != 0 && !window.visible() {
        return quiet_range(ctx, api, Hwnd(hwnd), side, (mask, given), creating);
    }
    if !super::frame::captioned(window.style) {
        return match window.family {
            super::Family::Child { parent, .. } if !ctx.dll().windows.shown(parent) => hidden_child_range(ctx, api, Hwnd(hwnd), side, (mask, given)),
            super::Family::Child { .. } if window.visible() => shown_child_range(ctx, api, Hwnd(hwnd), side, (mask, given), redraw != 0),
            super::Family::Child { .. } | super::Family::Top | super::Family::Owned { .. } => Err(unsupported(api, User32Case::ScrollOtherWindow)),
        };
    }
    framed_range(ctx, api, Hwnd(hwnd), side, (mask, given), redraw != 0)
}

/// 題名の欄のあるウィンドウ `hwnd` の範囲か位置を置く (`redraw` は描き直しを求めるか)。
///
/// # 契約
/// - 拒む: SIF_ALL (と SIF_DISABLENOSCROLL) と SIF_POS 以外の mask、ダイアログの枠のウィンドウ ([`super::frame::modal_window`]) の SIF_ALL 以外の mask、アイコンをまだ尋ねていないのに描き直しを求めないかメニューの行のあるウィンドウ、枠を測っていないウィンドウ、メニューの行のあるウィンドウの様式を変えるもの、最大が最小より小さいか長さが 31 ビットに収まらない範囲、測っていない SIF_DISABLENOSCROLL、見えるウィンドウの SIF_ALL 以外かダイアログの枠か [`shown_unchanged`] でないものなら `End`
/// - 後: 範囲か位置を覚え ([`Scroll::settle`]・[`Scroll::disable`]・[`Scroll::moved`])、様式が変われば枠を変える列を送り、題名の欄を描き直す数だけ、まだならアイコンを尋ねてメニューの行の WM_UAHINITMENU を送り、収めた位置を返す @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests formmenu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Side, (u32, Range), bool) -> Result<Reply, End>)]
fn framed_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, side: Side, (mask, given): (u32, Range), redraw: bool) -> Result<Reply, End> {
    let at = ctx.at();
    let window = super::menu::set::own_frame(ctx, api, at, handle.0)?;
    let row = super::menu::init::has_row(ctx.dll(), handle);
    // ダイアログの枠のウィンドウは SIF_ALL だけを測った (guest/wizscroll.golden)。
    if (!redraw || row) && !ctx.dll().caption_icons.of(handle).asked() || mask != SIF_ALL && super::frame::modal_window(Styles { style: sake_user32_core::styles::without_bars(window.style), ex_style: window.ex_style }) {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let (scroll, style, seen) = (ctx.dll().scrolls.of(handle), window.style, window.visible());
    if seen && (mask != SIF_ALL || super::frame::modal_window(Styles { style, ex_style: window.ex_style })) {
        return Err(unsupported(api, User32Case::VisibleWindow));
    }
    if mask == SIF_POS {
        let Some((moved, pos)) = scroll.moved(side, given.pos).map_err(|case| unsupported(api, refused(case)))? else { return ctx.fail(WinError::NO_SCROLLBARS, 0) };
        remember(ctx, handle, moved, style)?;
        return Ok(Reply::Return(pos.cast_unsigned()));
    }
    let range = given.fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    let settled = match mask {
        SIF_ALL => scroll.settle(How::Info, side, range, style),
        SIF_ALL_DISABLE => scroll.disable(side, range, style).map(|scroll| Settled { scroll, style, error: None, draws: 1 }),
        _ => return Err(unsupported(api, User32Case::ScrollOtherCall)),
    }
    .map_err(|case| unsupported(api, refused(case)))?;
    if seen && !shown_unchanged(style, settled.style) {
        return Err(unsupported(api, User32Case::VisibleWindow));
    }
    put(ctx, api, handle, &settled, row && settled.style != style, Done::Value(range.pos.cast_unsigned()))
}

/// 置いた結果 `settled` を覚え、様式が変われば枠を変える列を送り、最後のエラーを決めて、題名の欄を描き直す数だけ、まだならアイコンを
/// 尋ねてメニューの行の WM_UAHINITMENU を送る列を始め、`done` で終える。
///
/// # 契約
/// - 拒む: `reframes_row` (メニューの行のあるウィンドウの様式を変える) なら `End`
/// - 後: 覚えと様式を替えて列を始める @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests scrollbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, &Settled, bool, Done) -> Result<Reply, End>)]
fn put(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, settled: &Settled, reframes_row: bool, done: Done) -> Result<Reply, End> {
    let at = ctx.at();
    if reframes_row {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    let window = ctx.dll().window(handle.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let (row, style) = (super::menu::init::has_row(ctx.dll(), handle), window.style);
    remember(ctx, handle, settled.scroll, settled.style)?;
    // バーが一度現れた後の ShowScrollBar は、プロセスで初めて出すときの最後のエラーを置かない (guest/flatinfo6.golden)。
    ctx.dll_mut().scroll_shown |= settled.shows_new_bar(style);
    let mut steps = if settled.style == style { Vec::new() } else {
        let mut steps = target::reframed(ctx, handle)?;
        steps.extend((settled.style & WS_CHILD == 0).then_some(Step::AskIcons(handle)));
        steps.extend(super::child::nonclient::remeasure_steps(ctx.dll(), handle, target::FRAMED_UNMOVED));
        steps
    };
    if let Some(error) = settled.error {
        steps.push(Step::Error(match error {
            LastError::Success => WinError::SUCCESS,
            LastError::NoScrollBars => WinError::NO_SCROLLBARS,
        }));
    }
    for _ in 0..settled.draws {
        steps.push(Step::AskIcons(handle));
        if row {
            steps.push(super::menu::init::init_step(handle));
        }
    }
    seq::run(ctx, at.thread, steps, done)
}

/// 断る形ごとの場合。
///
/// # 契約
/// - 後: 形ごとの場合 @test(sake::guests scrollbars::the_default_host_matches_windows)
#[flux_rs::spec(fn(Refusal) -> User32Case)]
const fn refused(case: Refusal) -> User32Case {
    match case {
        Refusal::AfterDisable => User32Case::ScrollAfterDisable,
        Refusal::Disable => User32Case::ScrollDisable,
        Refusal::OtherWindow => User32Case::ScrollOtherWindow,
        Refusal::PositionAfterErase => User32Case::ScrollPositionAfterErase,
        Refusal::AfterErase => User32Case::ScrollAfterErase,
        Refusal::HiddenPosition => User32Case::ScrollHiddenPosition,
    }
}

/// SB_HORZ・SB_VERT・SB_BOTH の指すバー。
///
/// # 契約
/// - 後: 横か縦か両方。SB_CTL と他の値は空 @test(sake::guests showbar::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> &[Side])]
const fn sides(bar: u32) -> &'static [Side] {
    match bar {
        0 => &[Side::Horizontal],
        1 => &[Side::Vertical],
        SB_BOTH => &[Side::Horizontal, Side::Vertical],
        _ => &[],
    }
}

fn read<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> scrollread::View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    scrollread::View { windows: &user.windows, strays, scrolls: &user.scrolls, controls: &user.roles, guest: Caller::new(env, process) }
}
