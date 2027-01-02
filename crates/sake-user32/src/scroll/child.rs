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
use crate::seq::{Check, Done, Effect, Param, Send, Step};
use sake_user32_core::listview::bars::{self, Bars, Occasion};
use sake_user32_core::styles::{WS_HSCROLL, WS_VSCROLL};
use sake_user32_core::invalidate::Change;
use sake_gdi32::surface::Area;
use crate::defproc::WM_ERASEBKGND;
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
    settle_child(ctx, api, hwnd, Placed { scroll, style, how: How::Child, side, range }, (redraw, range.pos.cast_unsigned()))
}

/// 子のウィンドウに置く範囲。
pub(super) struct Placed {
    /// 置く前の覚え。
    pub scroll: super::Scroll,
    /// 置く前の様式。
    pub style: u32,
    /// 置き方。
    pub how: How,
    /// 置くバー。
    pub side: Side,
    /// 置く範囲。
    pub range: Range,
}

/// `change` を覚えに置き、子のウィンドウに出して、`answer` を返す。
///
/// # 契約
/// - 拒む: [`Scroll::settle`] と [`target::put_child`] の拒むもの
/// - 後: 覚えと様式を替えた答え `answer` @test(sake::guests childinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, Placed, (bool, u32)) -> Result<Reply, End>)]
pub(super) fn settle_child(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, Placed { scroll, style, how, side, range }: Placed, (redraw, answer): (bool, u32)) -> Result<Reply, End> {
    let settled = scroll.settle(how, side, range, style).map_err(|case| unsupported(api, refused(case)))?;
    put_child(ctx, api, hwnd, (settled, style, how), redraw, Done::Value(answer))
}

/// 二つのバーの様式。
const BARS: u32 = WS_HSCROLL | WS_VSCROLL;

/// バーを置いた一覧のクライアント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Client {
    /// 大きさは変わらない。
    Kept,
    /// バーが現れて狭くなった。
    Narrowed,
    /// バーが消えて広がった。
    Widened,
}

/// 画面に出す SysListView32 `hwnd` の縦と横のバーを、子の SetScrollInfo (SIF_ALL) と同じにこの順で置く。答えは、クライアントの変わり方と段。
///
/// # 契約
/// - 拒む: [`Scroll::settle`] の拒むものなら `End`
/// - 後: 範囲を覚え、様式が変われば枠を変え、出入りしたバーごとに親へ消去を送る段。バーが変われば描き直す段。無いウィンドウは段なし @test(sake::guests listscroll::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 範囲を覚えた後で止まる
pub(crate) fn list_ranges(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, ranges: Bars, occasion: Occasion) -> Result<(Client, Vec<Step>), End> {
    const API: &str = "ListViewScroll";
    let Some(style) = ctx.dll().window(hwnd.0).map(|window| window.style) else { return Ok((Client::Kept, Vec::new())) };
    let scrolled = ctx.dll().scrolls.of(hwnd);
    for (side, range) in [(Side::Vertical, ranges.vertical), (Side::Horizontal, ranges.horizontal)] {
        let current = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?.style;
        let settled = ctx.dll().scrolls.of(hwnd).settle(How::Child, side, range, current).map_err(|case| unsupported(API, refused(case)))?;
        remember(ctx, hwnd, settled.scroll, settled.style)?;
    }
    let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
    let (now, family) = (window.style, window.family);
    let bars::Changes { appeared, vanished } = bars::changes(bars::Restyled { before: style, after: now });
    if appeared | vanished == 0 {
        let moved = ctx.dll().scrolls.of(hwnd) != scrolled && now & BARS != 0;
        return Ok((Client::Kept, moved.then_some(Step::Effect(Effect::ListBars { hwnd, whole: false })).into_iter().collect()));
    }
    // バーが消えるとクライアントが広がり、全体を描き直す。待っている更新の領域は、枠を変える前に引いておく。
    if vanished != 0 {
        let sake_geom::Size { width, height } = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?.client().size();
        crate::validate::change(ctx, hwnd, &[Area { left: 0, top: 0, right: width.into(), bottom: height.into() }], Change::Cut)?;
    }
    let mut steps = crate::menu::set::kept_steps(ctx, hwnd)?;
    // 親は、出入りしたバーごとに一度、一覧の窓のうち現れたときは新しいクライアントを除いた所を消す。
    if let (Occasion::Changed, crate::Family::Child { parent, .. }) = (occasion, family) {
        let window = ctx.dll().window(hwnd.0).ok_or(sake::win::state("範囲を置くウィンドウが無い"))?;
        let origin = ctx.dll().window(parent.0).ok_or(sake::win::state("範囲を置くウィンドウの親が無い"))?.client();
        let erase = bars::parent_erase(bars::Placed { window: window.window, client: window.client(), parent: origin }, if vanished == 0 { appeared } else { 0 });
        for _ in 0..bars::changed(appeared | vanished) {
            let wparam = Param::ParentDc { area: erase.area, hole: erase.hole };
            steps.push(Step::Send(Send { hwnd: parent, message: WM_ERASEBKGND, wparam, lparam: Param::Value(0), check: Check::Nothing }));
        }
    }
    steps.extend(crate::child::nonclient::remeasure_steps(ctx.dll(), hwnd, FRAMED_UNMOVED));
    steps.push(Step::Effect(Effect::ListBars { hwnd, whole: vanished != 0 }));
    Ok((if vanished == 0 { Client::Narrowed } else { Client::Widened }, steps))
}
