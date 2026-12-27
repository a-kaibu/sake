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
use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, FALSE, TRUE, unsupported};
use sake::win::args::{Bool32, Number, ScrollBar};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use super::family::WS_CHILD;
use super::{Hwnd, Window};
use super::derived::bar::Extent;
#[cfg(kani)]
mod proofs;

use super::frame::{WS_HSCROLL, WS_VSCROLL};
pub use sake_user32_core::scroll::Scroll;
pub(super) use sake_user32_core::scroll::{Range, Ranges};
use sake_user32_core::scroll::{Arrows, How, Wanted, LastError, Memory, Refusal, SIF_ALL, SIZE, Settled, Side, Trail};
use super::seq::{self, Done, Step};

/// スクロールバーの範囲の関数。
pub static APIS: [Api; 8] = [
    row!(User32, "SetScrollInfo", portable set_scroll_info),
    row!(User32, "GetScrollInfo", portable get_scroll_info),
    row!(User32, "GetScrollPos", portable get_scroll_pos),
    row!(User32, "SetScrollRange", portable set_scroll_range),
    row!(User32, "SetScrollPos", portable set_scroll_pos),
    row!(User32, "GetScrollRange", portable get_scroll_range),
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`place_range`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
fn set_scroll_info(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    place_range(ctx, "SetScrollInfo", args)
}

/// SetScrollInfo の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: SB_HORZ・SB_VERT 以外のバー、大きさが 28 でない SCROLLINFO、[`quiet_range`] か [`framed_range`] の拒むもの、題名の欄の無い、隠れた子でないウィンドウなら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE。SCROLLINFO に触れられなければ access violation。クライアントを決める前のウィンドウと隠れた子は [`quiet_range`]、他は [`framed_range`] の答え @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests flatform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲と様式を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End>)]
pub fn place_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, info, redraw): (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
    let (hwnd, bar, info, redraw) = (hwnd.0, bar.0, info.get(), redraw.0);
    let side = Side::of(bar).ok_or(unsupported(api, User32Case::ScrollOtherBar))?;
    if ctx.dll().window(hwnd).is_none() {
        return super::imewnd::missing(ctx, hwnd, 0);
    }
    super::paint::own(ctx, api, hwnd)?;
    let [size, mask, min, max, page, pos, _] = match ctx.read_or_raise::<[u32; 7]>(Va::new(info))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if size != SIZE {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let given = Range { min: min.cast_signed(), max: max.cast_signed(), page, pos: pos.cast_signed() };
    let window = ctx.dll().window(hwnd).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let creating = window.life == super::Life::Creating && window.border == super::Border::Raw;
    if creating || !super::frame::captioned(window.style) && window.style & WS_CHILD != 0 && !window.visible() {
        return quiet_range(ctx, api, Hwnd(hwnd), side, (mask, given), creating);
    }
    if !super::frame::captioned(window.style) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    framed_range(ctx, api, Hwnd(hwnd), side, (mask, given), redraw != 0)
}

/// クライアントを決める前 (`creating`) か隠れた子の、枠を変えないウィンドウ `hwnd` の範囲を置く。
///
/// # 契約
/// - 拒む: SIF_ALL でない mask と [`Scroll::quiet`] の拒むものなら `End`
/// - 後: 範囲を覚えて 0。子は最後のエラーを ERROR_INVALID_HANDLE にし、クライアントを決める前は変えない @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を覚えた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Side, (u32, Range), bool) -> Result<Reply, End>)]
fn quiet_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, side: Side, (mask, given): (u32, Range), creating: bool) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let (scroll, style) = (remembered(window), window.style);
    let range = given.fitted().filter(|_| mask == SIF_ALL).ok_or(unsupported(api, User32Case::ScrollOtherCall))?;
    let after = scroll.quiet(side, range, style, !creating).map_err(|case| unsupported(api, refused(case)))?;
    remember(ctx, hwnd, after, style)?;
    if creating { Ok(Reply::Return(0)) } else { ctx.fail(WinError::INVALID_HANDLE, 0) }
}

/// 題名の欄のあるウィンドウ `hwnd` の範囲か位置を置く (`redraw` は描き直しを求めるか)。
///
/// # 契約
/// - 拒む: SIF_ALL (と SIF_DISABLENOSCROLL) と SIF_POS 以外の mask、ダイアログの枠のウィンドウ ([`super::frame::modal_window`]) の SIF_ALL 以外の mask、アイコンをまだ尋ねていないのに描き直しを求めないかメニューの行のあるウィンドウ、枠を測っていないウィンドウ、メニューの行のあるウィンドウの様式を変えるもの、最大が最小より小さいか長さが 31 ビットに収まらない範囲、測っていない SIF_DISABLENOSCROLL、見えるウィンドウの SIF_ALL 以外かダイアログの枠か [`shown_unchanged`] でないものなら `End`
/// - 後: 範囲か位置を覚え ([`Scroll::settle`]・[`Scroll::disable`]・[`Scroll::moved`])、様式が変われば枠を変える列を送り、題名の欄を描き直す数だけ、まだならアイコンを尋ねてメニューの行の WM_UAHINITMENU を送り、収めた位置を返す @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows) @test(sake::guests flatsb::the_default_host_matches_windows) @test(sake::guests formmenu::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲と様式を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Side, (u32, Range), bool) -> Result<Reply, End>)]
fn framed_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, side: Side, (mask, given): (u32, Range), redraw: bool) -> Result<Reply, End> {
    let at = ctx.at();
    let window = super::menu::set::own_frame(ctx, api, at, handle.0)?;
    let row = super::menu::init::has_row(ctx.dll(), window);
    // ダイアログの枠のウィンドウは SIF_ALL だけを測った (guest/wizscroll.golden)。
    if (!redraw || row) && !window.icons.asked() || mask != SIF_ALL && super::frame::modal_window(Styles { style: window.style & !(WS_HSCROLL | WS_VSCROLL), ex_style: window.ex_style }) {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let (scroll, style, seen) = (remembered(window), window.style, window.visible());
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲と様式を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルと結果はどの値でも (覚えて列にするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, &Settled, bool, Done) -> Result<Reply, End>)]
fn put(ctx: &mut Ctx<'_, '_, User>, api: &'static str, handle: Hwnd, settled: &Settled, reframes_row: bool, done: Done) -> Result<Reply, End> {
    let at = ctx.at();
    if reframes_row {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    let window = ctx.dll().window(handle.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let (row, style) = (super::menu::init::has_row(ctx.dll(), window), window.style);
    remember(ctx, handle, settled.scroll, settled.style)?;
    let mut steps = if settled.style == style { Vec::new() } else {
        let mut steps = super::menu::set::frame_steps(ctx, handle, super::menu::set::MENU_REFRAME)?;
        steps.push(Step::AskIcons(handle));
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
///
/// 篩型で絞らない: どの形でも (表を引くだけ)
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

/// 範囲やバーを置くウィンドウの覚えと様式。無いウィンドウは `None`。
///
/// # 契約
/// - 拒む: 別のスレッドのウィンドウ、題名の欄の無いか見えるウィンドウ、メニューの行のあるウィンドウ、枠を測っていないウィンドウなら `End`
/// - 後: ウィンドウが無ければ `None`、他は覚えと様式 @test(sake::guests scrollbar::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(&Ctx<User>, &str, Hwnd) -> Result<Option<(Scroll, u32)>, End>)]
fn placing(ctx: &Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd) -> Result<Option<(Scroll, u32)>, End> {
    let at = ctx.at();
    if ctx.dll().window(hwnd.0).is_none() {
        return Ok(None);
    }
    super::paint::own(ctx, api, hwnd.0)?;
    let window = super::menu::set::own_frame(ctx, api, at, hwnd.0)?;
    if !super::frame::captioned(window.style) || window.visible() || super::frame::modal_window(Styles { style: window.style & !(WS_HSCROLL | WS_VSCROLL), ex_style: window.ex_style }) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    if super::menu::init::has_row(ctx.dll(), window) {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    Ok(Some((remembered(window), window.style)))
}

/// SB_HORZ・SB_VERT・SB_BOTH の指すバー。
///
/// # 契約
/// - 後: 横か縦か両方。SB_CTL と他の値は空 @test(sake::guests showbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> &[Side])]
const fn sides(bar: u32) -> &'static [Side] {
    match bar {
        0 => &[Side::Horizontal],
        1 => &[Side::Vertical],
        SB_BOTH => &[Side::Horizontal, Side::Vertical],
        _ => &[],
    }
}

/// ShowScrollBar。
///
/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) と、[`placing`] と [`Scroll::show`] の拒むものなら `End`
/// - 後: 無いバーは FALSE と ERROR_INVALID_PARAMETER、無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE。他はバーを出し入れして TRUE。プロセスで初めて出したときの最後のエラーは 0 @test(sake::guests showbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Bool32)) -> Result<Reply, End>)]
fn show_scroll_bar(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, show): (Hwnd, ScrollBar, Bool32)) -> Result<Reply, End> {
    const API: &str = "ShowScrollBar";
    if bar.0 == SB_CTL {
        return Err(unsupported(API, User32Case::ScrollOtherBar));
    }
    if sides(bar.0).is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some((mut scroll, mut style)) = placing(ctx, API, hwnd)? else { return super::imewnd::missing(ctx, hwnd.0, FALSE) };
    for side in sides(bar.0) {
        (scroll, style) = scroll.show(*side, show.0 != 0, style).map_err(|case| unsupported(API, refused(case)))?;
    }
    let first = show.0 != 0 && !core::mem::replace(&mut ctx.dll_mut().scroll_shown, true);
    let settled = Settled { scroll, style, error: first.then_some(LastError::Success), draws: 0 };
    put(ctx, API, hwnd, &settled, false, Done::Value(TRUE))
}

/// EnableScrollBar。
///
/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) と、[`placing`] と [`Scroll::enable`] の拒むものなら `End`
/// - 後: 無いバーは FALSE と ERROR_INVALID_PARAMETER、無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE。矢印の使える使えないが変われば覚えて TRUE、変わらなければ FALSE @test(sake::guests showbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Number)) -> Result<Reply, End>)]
fn enable_scroll_bar(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, arrows): (Hwnd, ScrollBar, Number)) -> Result<Reply, End> {
    const API: &str = "EnableScrollBar";
    if bar.0 == SB_CTL {
        return Err(unsupported(API, User32Case::ScrollOtherBar));
    }
    if sides(bar.0).is_empty() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some((scroll, style)) = placing(ctx, API, hwnd)? else { return super::imewnd::missing(ctx, hwnd.0, FALSE) };
    let wanted = sides(bar.0).iter().fold(scroll.arrows, |all, side| all.with(*side, arrows.0));
    let Some((scroll, error)) = scroll.enable(wanted).map_err(|case| unsupported(API, refused(case)))? else { return Ok(Reply::Return(FALSE)) };
    let settled = Settled { scroll, style, error, draws: 0 };
    put(ctx, API, hwnd, &settled, false, Done::Value(TRUE))
}

/// SetScrollRange。
///
/// # 契約
/// - 拒む: [`placing`] の拒むものと [`Scroll::settle`] の拒むものなら `End`
/// - 後: 無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE、最大が最小より小さいか差が 31 ビットに収まらなければ FALSE と ERROR_INVALID_SCROLLBAR_RANGE。他は範囲を置いて (ページは残し、位置は収める) TRUE @test(sake::guests scrollbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Number, Number, Bool32)) -> Result<Reply, End>)]
fn set_scroll_range(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, min, max, _): (Hwnd, ScrollBar, Number, Number, Bool32)) -> Result<Reply, End> {
    const API: &str = "SetScrollRange";
    let Some(side) = Side::of(bar.0) else { return Err(unsupported(API, User32Case::ScrollOtherBar)) };
    let Some((scroll, style)) = placing(ctx, API, hwnd)? else { return super::imewnd::missing(ctx, hwnd.0, FALSE) };
    let (min, max) = (min.0.cast_signed(), max.0.cast_signed());
    let old = scroll.memory.shown().absent(Absent::Unset, Ranges::DEFAULT).get(side);
    let Some(range) = (Range { min, max, ..old }).fitted() else { return ctx.fail(WinError::INVALID_SCROLLBAR_RANGE, FALSE) };
    let settled = scroll.settle(How::Range, side, range, style).map_err(|case| unsupported(API, refused(case)))?;
    put(ctx, API, hwnd, &settled, false, Done::Value(TRUE))
}

/// SetScrollPos。
///
/// # 契約
/// - 拒む: [`placing`] の拒むものと [`Scroll::settle`] の拒むものなら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE、覚えの無いウィンドウは 0 と ERROR_NO_SCROLLBARS。他は位置を収めて置き、前の位置を返す @test(sake::guests scrollbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 位置を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Number, Bool32)) -> Result<Reply, End>)]
fn set_scroll_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, pos, _): (Hwnd, ScrollBar, Number, Bool32)) -> Result<Reply, End> {
    const API: &str = "SetScrollPos";
    let Some(side) = Side::of(bar.0) else { return Err(unsupported(API, User32Case::ScrollOtherBar)) };
    let Some((scroll, style)) = placing(ctx, API, hwnd)? else { return super::imewnd::missing(ctx, hwnd.0, 0) };
    if scroll.memory == Memory::Absent {
        return ctx.fail(WinError::NO_SCROLLBARS, 0);
    }
    let old = scroll.memory.shown().absent(Absent::Unset, Ranges::DEFAULT).get(side);
    let range = (Range { pos: pos.0.cast_signed(), ..old }).fitted().ok_or(sake::win::state("覚えた範囲が収まらない"))?;
    let settled = scroll.settle(How::Position, side, range, style).map_err(|case| unsupported(API, refused(case)))?;
    put(ctx, API, hwnd, &settled, false, Done::Value(old.pos.cast_unsigned()))
}

/// GetScrollRange。
///
/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) と、覚えを捨てた後なら `End`
/// - 後: 無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE、無いバーは FALSE と ERROR_INVALID_PARAMETER で、何も書かない。覚えが無ければ 0 と 0 を書いて TRUE と ERROR_NO_SCROLLBARS。有れば最小と最大を書いて TRUE @test(sake::guests scrollbar::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Va, Va)) -> Result<Reply, End>)]
fn get_scroll_range(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, min, max): (Hwnd, ScrollBar, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetScrollRange";
    if bar.0 == SB_CTL {
        return Err(unsupported(API, User32Case::ScrollOtherBar));
    }
    let Some(window) = ctx.dll().window(hwnd.0) else { return super::imewnd::missing(ctx, hwnd.0, FALSE) };
    let memory = remembered(window).memory;
    let Some(side) = Side::of(bar.0) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let (range, held) = match memory {
        Memory::Absent => ((0, 0), false),
        Memory::Erased => return Err(unsupported(API, User32Case::ScrollAfterErase)),
        Memory::Held(ranges) => {
            let range = ranges.get(side);
            ((range.min, range.max), true)
        }
    };
    for (at, value) in [(min, range.0), (max, range.1)] {
        if let Err(reply) = ctx.write_or_raise(Va::new(at.get()), &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    if !held {
        ctx.set_last_error(WinError::NO_SCROLLBARS)?;
    }
    Ok(Reply::Return(TRUE))
}

/// 様式を `before` から `after` にする呼び出しが、見えるウィンドウで測った形 (バーの無いまま) か。
///
/// # 契約
/// - 後: 前にも後にも WS_HSCROLL も WS_VSCROLL も無ければ真 @kani(user_scroll_shown) @test(sake::guests wizbar::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどのビットでも (ビットを比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> bool)]
const fn shown_unchanged(before: u32, after: u32) -> bool {
    const BARS: u32 = WS_HSCROLL | WS_VSCROLL;
    before & BARS == 0 && after & BARS == 0
}

/// ウィンドウのスクロールバーの覚え。
///
/// # 契約
/// - 後: 範囲を置いていなければ既定の覚え @test(sake::guests scrollbars::the_default_host_matches_windows)
///
/// 篩型で絞らない: ウィンドウはどれでも (写すだけ)
#[flux_rs::spec(fn(&Window) -> Scroll)]
fn remembered(window: &Window) -> Scroll {
    window.scroll.as_deref().copied().absent_default(Absent::Unset)
}

/// 手続きが自分で置いた、欄 `hwnd` の縦と、あれば横の範囲 (0 から最大まで、位置は 0) を覚える。
///
/// # 契約
/// - 拒む: 31 ビットに収まらない範囲は `Unsupported`、無いウィンドウは内部の不変条件の違反
/// - 後: 縦の範囲が `vertical`、横の範囲が `horizontal` (無ければ既定) で、次の SetScrollInfo は測っていないので断る跡 ([`Trail::Disabled`]) @test(sake::wizard wizlines_matches_japanese_windows) @test(sake::wizard wizmemo_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 範囲はどの値でも (収まらなければ断る)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Extent, Option<Extent>) -> Result<(), End>)]
pub(super) fn hold(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, vertical: Extent, horizontal: Option<Extent>) -> Result<(), End> {
    let range = |Extent { max, page }| match i32::try_from(max) {
        Ok(max) => Ok(Range { min: 0, max, page, pos: 0 }),
        Err(_) => Err(unsupported("元の手続きのスクロールバー", User32Case::RichTextOverLimit)),
    };
    let mut ranges = Ranges::DEFAULT.with(Side::Vertical, range(vertical)?);
    if let Some(horizontal) = horizontal {
        ranges = ranges.with(Side::Horizontal, range(horizontal)?);
    }
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(sake::win::state("範囲を置く欄が無い"))?;
    window.scroll = Some(Box::new(Scroll { memory: Memory::Held(ranges), trail: Trail::Disabled, wanted: Wanted::default(), arrows: Arrows::default(), toggled: false }));
    Ok(())
}

/// [`hold`] で置いた、`window` の縦の範囲。
///
/// # 契約
/// - 拒む: 範囲が無いか、最小か位置が 0 でなければ `None`
/// - 後: その範囲 @test(sake::wizard wizrich_matches_japanese_windows)
#[must_use]
pub(super) fn held(window: &Window) -> Option<Extent> {
    let Memory::Held(ranges) = remembered(window).memory else { return None };
    match ranges.vertical {
        Range { min: 0, max, page, pos: 0 } => u32::try_from(max).ok().map(|max| Extent { max, page }),
        Range { .. } => None,
    }
}

/// ウィンドウ `hwnd` のスクロールバーの覚えと様式を替える。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ内部の不変条件の違反
/// - 後: 覚えが `scroll`、様式が `style` @test(sake::guests scrollbars::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 様式はどのビットでも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Scroll, u32) -> Result<(), End>)]
fn remember(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, scroll: Scroll, style: u32) -> Result<(), End> {
    let window = ctx.dll_mut().windows.get_mut(hwnd).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    window.scroll = Some(Box::new(scroll));
    window.style = style;
    Ok(())
}

/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) と、大きさが 28 でないか mask が SIF_ALL でない SCROLLINFO なら `End`
/// - 後: 無いウィンドウは FALSE と ERROR_INVALID_WINDOW_HANDLE、無いバーは FALSE と ERROR_INVALID_PARAMETER @test(sake::guests scrollbar::the_default_host_matches_windows)。SCROLLINFO に触れられなければ access violation。覚えが無ければ何も書かずに FALSE と ERROR_NO_SCROLLBARS。有れば範囲・ページ・位置と、つまみの位置 (位置と同じ) を書いて TRUE、最後のエラーは変えない @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Va)) -> Result<Reply, End>)]
fn get_scroll_info(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, info): (Hwnd, ScrollBar, Va)) -> Result<Reply, End> {
    const API: &str = "GetScrollInfo";
    let (hwnd, bar, info) = (hwnd.0, bar.0, info.get());
    if bar == SB_CTL {
        return Err(unsupported(API, User32Case::ScrollOtherBar));
    }
    let Some(window) = ctx.dll().window(hwnd) else { return super::imewnd::missing(ctx, hwnd, FALSE) };
    let scroll = remembered(window);
    let Some(side) = Side::of(bar) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let words = match ctx.read_or_raise::<[u32; 2]>(Va::new(info))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if words != [SIZE, SIF_ALL] {
        return Err(unsupported(API, User32Case::ScrollOtherCall));
    }
    let Some(ranges) = scroll.memory.shown() else { return ctx.fail(WinError::NO_SCROLLBARS, FALSE) };
    let bytes = sake::guest::le_bytes(&ranges.get(side).words());
    Ok(match ctx.write_or_raise(Va::new(info), &bytes)? {
        Ok(()) => Reply::Return(TRUE),
        Err(reply) => reply,
    })
}

/// # 契約
/// - 拒む: [`position`] の拒むもの
/// - 後: [`position`] の答え @test(sake::guests wizpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar)) -> Result<Reply, End>)]
fn get_scroll_pos(ctx: &mut Ctx<'_, '_, User>, args: (Hwnd, ScrollBar)) -> Result<Reply, End> {
    position(ctx, "GetScrollPos", args)
}

/// GetScrollPos の処理 (`api` は呼ばれた関数の名前)。
///
/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) なら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE、無いバーは 0 と ERROR_INVALID_PARAMETER (guest/wizscroll.golden)、覚えが無いか捨てた後なら 0 と ERROR_NO_SCROLLBARS (guest/qlieform.golden の flat.pos も)。有れば位置を返し、最後のエラーは変えない @test(sake::guests wizpop::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hwnd, ScrollBar)) -> Result<Reply, End>)]
pub fn position(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar): (Hwnd, ScrollBar)) -> Result<Reply, End> {
    let (hwnd, bar) = (hwnd.0, bar.0);
    if bar == SB_CTL {
        return Err(unsupported(api, User32Case::ScrollOtherBar));
    }
    let Some(window) = ctx.dll().window(hwnd) else { return super::imewnd::missing(ctx, hwnd, 0) };
    let Some(side) = Side::of(bar) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    match remembered(window).memory {
        Memory::Held(ranges) => Ok(Reply::Return(ranges.get(side).pos.cast_unsigned())),
        Memory::Erased | Memory::Absent => ctx.fail(WinError::NO_SCROLLBARS, 0),
    }
}
