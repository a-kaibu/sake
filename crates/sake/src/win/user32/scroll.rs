//! ウィンドウの縦横のスクロールバーの範囲: SetScrollInfo・GetScrollInfo・GetScrollPos。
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
//! - ウィンドウの題名の欄のアイコンをまだ尋ねていなければ、最後に尋ねる ([`super::caption::ask_icons`])。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use super::{Hwnd, Window};
use super::frame::{WS_CAPTION, WS_HSCROLL, WS_VSCROLL};
use super::seq::{self, Done, Step};

/// スクロールバーの範囲の関数。
pub static APIS: [Api; 3] = [
    api!(User32, "SetScrollInfo", set_scroll_info),
    api!(User32, "GetScrollInfo", get_scroll_info),
    api!(User32, "GetScrollPos", get_scroll_pos),
];

/// SCROLLINFO の大きさ。
const SIZE: u32 = 28;
/// SB_CTL。
const SB_CTL: u32 = 2;
/// SIF_POS。
const SIF_POS: u32 = 0x04;
/// SIF_ALL (SIF_RANGE | SIF_PAGE | SIF_POS | SIF_TRACKPOS)。
const SIF_ALL: u32 = 0x17;
/// SIF_ALL と SIF_DISABLENOSCROLL。
const SIF_ALL_DISABLE: u32 = SIF_ALL | 0x08;

/// どちらのスクロールバーか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// 横 (SB_HORZ)。
    Horizontal,
    /// 縦 (SB_VERT)。
    Vertical,
}

impl Side {
    /// 引数の `bar`。
    ///
    /// # 契約
    /// - 拒む: SB_HORZ (0) と SB_VERT (1) の他は `None`
    /// - 後: 0 は横、1 は縦 @kani(user_scroll_side)
    ///
    /// 篩型で絞らない: 引数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(u32) -> Option<Side>)]
    const fn of(bar: u32) -> Option<Side> {
        match bar {
            0 => Some(Side::Horizontal),
            1 => Some(Side::Vertical),
            _ => None,
        }
    }

    /// バーの見える様式。
    ///
    /// # 契約
    /// - 後: 横は WS_HSCROLL、縦は WS_VSCROLL @kani(user_scroll_side)
    ///
    /// 篩型で絞らない: どちらのバーでも (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn style(self) -> u32 {
        match self {
            Side::Horizontal => WS_HSCROLL,
            Side::Vertical => WS_VSCROLL,
        }
    }
}

/// 一つのバーの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Range {
    /// 最小 (nMin)。
    min: i32,
    /// 最大 (nMax)。
    max: i32,
    /// ページ (nPage)。
    page: u32,
    /// 位置 (nPos)。
    pos: i32,
}

impl Range {
    /// 覚えが有るになったときの、置かれていないバーの範囲。
    const DEFAULT: Range = Range { min: 0, max: 100, page: 0, pos: 0 };

    /// 渡された範囲を収めたもの。
    ///
    /// # 契約
    /// - 拒む: 最大が最小より小さいか、範囲の長さが 31 ビットに収まらなければ `None`
    /// - 後: ページを範囲の長さ (最大 - 最小 + 1) まで、位置を最小から最後のページの頭 (ページが 0 なら最大) までに収めた範囲 @kani(user_scroll_range_fits)
    ///
    /// 篩型で絞らない: 渡された範囲はどの値でも (桁あふれは拒む)
    #[flux_rs::spec(fn(Self) -> Option<Range>)]
    const fn fitted(self) -> Option<Range> {
        let Some(last) = self.max.checked_sub(self.min) else { return None };
        let Some(length) = last.checked_add(1) else { return None };
        if last < 0 {
            return None;
        }
        let length = length.cast_unsigned();
        let page = if self.page > length { length } else { self.page };
        let end = self.max.saturating_sub(page.saturating_sub(1).cast_signed());
        let pos = if self.pos < self.min {
            self.min
        } else if self.pos > end {
            end
        } else {
            self.pos
        };
        Some(Range { min: self.min, max: self.max, page, pos })
    }

    /// ページが範囲に足りず、バーを動かせるか。
    ///
    /// # 契約
    /// - 後: ページが最大と最小の差以下なら真 @kani(user_scroll_range_fits)
    const fn movable(self) -> bool {
        self.page <= self.max.abs_diff(self.min)
    }
}

/// 縦横の範囲の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ranges {
    horizontal: Range,
    vertical: Range,
}

impl Ranges {
    /// どちらも置かれていない組。
    const DEFAULT: Ranges = Ranges { horizontal: Range::DEFAULT, vertical: Range::DEFAULT };

    /// `side` の範囲。
    ///
    /// # 契約
    /// - 後: `side` の範囲 @kani(user_scroll_settles)
    const fn get(self, side: Side) -> Range {
        match side {
            Side::Horizontal => self.horizontal,
            Side::Vertical => self.vertical,
        }
    }

    /// `side` を `range` に替えた組。
    ///
    /// # 契約
    /// - 後: `side` だけを替えた組 @kani(user_scroll_settles)
    const fn with(self, side: Side, range: Range) -> Ranges {
        match side {
            Side::Horizontal => Ranges { horizontal: range, vertical: self.vertical },
            Side::Vertical => Ranges { horizontal: self.horizontal, vertical: range },
        }
    }
}

/// 前の呼び出しの跡: 次に範囲を置く呼び出しが最後のエラーを 0 にするか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Trail {
    /// 次の呼び出しは 0 にする (まだ範囲を置いていないか、前の呼び出しがバーの見えないまま枠を変えなかった)。
    #[default]
    Clears,
    /// 次の呼び出しは変えない (前の呼び出しが枠を変えたか、バーが見える)。
    Keeps,
    /// SIF_DISABLENOSCROLL で置いた後 (次の呼び出しを測っていない)。
    Disabled,
}

/// 範囲の組の覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Memory {
    /// 無い。
    #[default]
    Absent,
    /// 最後のバーを消して捨てた。GetScrollPos は無いと答え、GetScrollInfo だけが既定の組を答える (guest/wizscroll.golden の h.fit3 と
    /// guest/scrollbars.golden の VHvhq)。
    Erased,
    /// 有る。
    Held(Ranges),
}

impl Memory {
    /// 次に範囲を置くときと GetScrollInfo の見る組。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 有ればその組、捨てた後なら既定の組 @kani(user_scroll_settles)
    ///
    /// 篩型で絞らない: 組はどれでも (選ぶだけ)
    #[flux_rs::spec(fn(Self) -> Option<Ranges>)]
    const fn shown(self) -> Option<Ranges> {
        match self {
            Memory::Absent => None,
            Memory::Erased => Some(Ranges::DEFAULT),
            Memory::Held(ranges) => Some(ranges),
        }
    }
}

/// ウィンドウのスクロールバーの覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    memory: Memory,
    trail: Trail,
}

/// 範囲を置いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Settled {
    /// 後の覚え。
    scroll: Scroll,
    /// 後の様式。
    style: u32,
    /// 最後のエラー (`None` は変えない)。
    error: Option<WinError>,
    /// 枠を変えた後に題名の欄を描き直す数 (描き直すたびにアイコンを尋ねるウィンドウ [`super::frame::modal_window`] が見せる)。
    draws: usize,
}

impl Scroll {
    /// `side` に、収めた範囲 `range` を SIF_ALL で置いた結果。`style` は今の様式。
    ///
    /// # 契約
    /// - 拒む: SIF_DISABLENOSCROLL で置いた後なら、その場合
    /// - 後: `range` を動かせれば `side` の様式のビットを立て、動かせなければ落とす。どちらのバーも動かせなくなれば ERROR_NO_SCROLLBARS で、様式が変わったなら覚えを捨てた後 ([`Memory::Erased`])、変わらなければ覚え無し。他は、前の跡が [`Trail::Clears`] か、最後のバーを消したなら最後のエラーは 0、そうでなければ変えない。跡は、様式が変わったかバーが見えれば [`Trail::Keeps`]、他は [`Trail::Clears`]。題名の欄は、`range` を動かせれば 3 度、動かせなければ 1 度描き直し、前の跡が [`Trail::Clears`] で覚えが残ればその倍 (guest/wizscroll.golden) @kani(user_scroll_settles) @test(sake::guests scrollbars::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (二つのビットを替えるだけ)
    #[flux_rs::spec(fn(Self, Side, Range, u32) -> Result<Settled, User32Case>)]
    const fn settle(self, side: Side, range: Range, style: u32) -> Result<Settled, User32Case> {
        const BARS: u32 = WS_HSCROLL | WS_VSCROLL;
        let clears = match self.trail {
            Trail::Clears => true,
            Trail::Keeps => false,
            Trail::Disabled => return Err(User32Case::ScrollAfterDisable),
        };
        let before = match self.memory.shown() {
            Some(ranges) => ranges,
            None => Ranges::DEFAULT,
        };
        let ranges = before.with(side, range);
        let after = if range.movable() { style | side.style() } else { style & !side.style() };
        let changed = after != style;
        let seen = after & BARS != 0;
        let kept = ranges.horizontal.movable() || ranges.vertical.movable();
        let error = if !kept {
            Some(WinError::NO_SCROLLBARS)
        } else if clears || (changed && !seen) {
            Some(WinError::SUCCESS)
        } else {
            None
        };
        let memory = match (kept, changed) {
            (true, _) => Memory::Held(ranges),
            (false, true) => Memory::Erased,
            (false, false) => Memory::Absent,
        };
        let draws = match (range.movable(), clears && kept) {
            (true, true) => 6,
            (true, false) => 3,
            (false, true) => 2,
            (false, false) => 1,
        };
        let trail = if changed || seen { Trail::Keeps } else { Trail::Clears };
        Ok(Settled { scroll: Scroll { memory, trail }, style: after, error, draws })
    }

    /// `side` に、収めた範囲 `range` を SIF_ALL | SIF_DISABLENOSCROLL で置いた後の覚え。`style` は今の様式。
    ///
    /// # 契約
    /// - 拒む: 測った形 (覚えを捨てた後で、跡が [`Trail::Keeps`] で、どちらのバーも見えず、`range` を動かせない) でなければ、その場合
    /// - 後: 既定の組の `side` の範囲だけを替えた組を覚え、跡は [`Trail::Disabled`] @kani(user_scroll_disabled) @test(sake::guests wizform::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
    #[flux_rs::spec(fn(Self, Side, Range, u32) -> Result<Scroll, User32Case>)]
    const fn disable(self, side: Side, range: Range, style: u32) -> Result<Scroll, User32Case> {
        match (self.memory, self.trail) {
            (Memory::Erased, Trail::Keeps) if style & (WS_HSCROLL | WS_VSCROLL) == 0 && !range.movable() => Ok(Scroll { memory: Memory::Held(Ranges::DEFAULT.with(side, range)), trail: Trail::Disabled }),
            _ => Err(User32Case::ScrollDisable),
        }
    }

    /// `side` の位置だけを `pos` にした覚えと、収めた位置。
    ///
    /// # 契約
    /// - 拒む: 覚えを捨てた後 ([`Memory::Erased`]。Windows で測っていない) なら、その場合
    /// - 後: 覚えが無ければ `None`。有れば `side` の位置を収めて置いた覚え (跡は変えない) と、その位置 @kani(user_scroll_moves) @test(sake::guests scrollbars::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲に収める)
    #[flux_rs::spec(fn(Self, Side, i32) -> Result<Option<(Scroll, i32)>, User32Case>)]
    const fn moved(self, side: Side, pos: i32) -> Result<Option<(Scroll, i32)>, User32Case> {
        let ranges = match self.memory {
            Memory::Absent => return Ok(None),
            Memory::Erased => return Err(User32Case::ScrollPositionAfterErase),
            Memory::Held(ranges) => ranges,
        };
        let old = ranges.get(side);
        let Some(range) = (Range { min: old.min, max: old.max, page: old.page, pos }).fitted() else { return Ok(None) };
        Ok(Some((Scroll { memory: Memory::Held(ranges.with(side, range)), trail: self.trail }, range.pos)))
    }
}

/// # 契約
/// - 拒む: SB_HORZ・SB_VERT 以外のバー、大きさが 28 でない SCROLLINFO、SIF_ALL (と SIF_DISABLENOSCROLL) と SIF_POS 以外の mask、ダイアログの枠のウィンドウ ([`super::frame::modal_window`]) の SIF_ALL 以外の mask、描き直しを求めない呼び出し、別のスレッドの・見える・メニューのある・題名の欄の無い・枠を測っていないウィンドウ、最大が最小より小さいか長さが 31 ビットに収まらない範囲、測っていない SIF_DISABLENOSCROLL なら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE。SCROLLINFO に触れられなければ access violation。他は範囲か位置を覚え ([`Scroll::settle`]・[`Scroll::disable`]・[`Scroll::moved`])、様式が変われば枠を変える列を送り、まだならアイコンを尋ね (ダイアログの枠のウィンドウは描き直す数だけ)、収めた位置を返す @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 範囲と様式を覚えた後で列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn set_scroll_info(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, info, redraw): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "SetScrollInfo";
    let at = ctx.at();
    let side = Side::of(bar).ok_or(unsupported(API, User32Case::ScrollOtherBar))?;
    let Some(window) = ctx.dll().window(hwnd) else { return ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0) };
    if window.menu.is_some() || window.style & WS_CAPTION != WS_CAPTION {
        return Err(unsupported(API, User32Case::ScrollOtherWindow));
    }
    super::menu::set::framable(ctx, API, at, hwnd)?;
    let [size, mask, min, max, page, pos, _] = match ctx.read_or_raise::<[u32; 7]>(Va::new(info))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let window = ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?;
    // ダイアログの枠のウィンドウは SIF_ALL だけを測った (guest/wizscroll.golden)。
    if size != SIZE || redraw == 0 || mask != SIF_ALL && super::frame::modal_window(window.style & !(WS_HSCROLL | WS_VSCROLL), window.ex_style) {
        return Err(unsupported(API, User32Case::ScrollOtherCall));
    }
    let handle = Hwnd(hwnd);
    let (scroll, style) = (remembered(window), window.style);
    if mask == SIF_POS {
        let Some((moved, pos)) = scroll.moved(side, pos.cast_signed()).map_err(|case| unsupported(API, case))? else { return ctx.fail(WinError::NO_SCROLLBARS, 0) };
        remember(ctx, handle, moved, style)?;
        return Ok(Reply::Return(pos.cast_unsigned()));
    }
    let given = Range { min: min.cast_signed(), max: max.cast_signed(), page, pos: pos.cast_signed() };
    let range = given.fitted().ok_or(unsupported(API, User32Case::ScrollReversedRange))?;
    let settled = match mask {
        SIF_ALL => scroll.settle(side, range, style),
        SIF_ALL_DISABLE => scroll.disable(side, range, style).map(|scroll| Settled { scroll, style, error: None, draws: 1 }),
        _ => return Err(unsupported(API, User32Case::ScrollOtherCall)),
    }
    .map_err(|case| unsupported(API, case))?;
    remember(ctx, handle, settled.scroll, settled.style)?;
    let mut steps = if settled.style == style { Vec::new() } else {
        let mut steps = super::menu::set::frame_steps(ctx, handle, super::menu::set::MENU_REFRAME)?;
        steps.push(Step::AskIcons(handle));
        steps
    };
    if let Some(error) = settled.error {
        steps.push(Step::Error(error));
    }
    steps.extend(core::iter::repeat_n(Step::AskIcons(handle), settled.draws));
    seq::run(ctx, at.thread, steps, Done::Value(range.pos.cast_unsigned()))
}

/// ウィンドウのスクロールバーの覚え。
///
/// # 契約
/// - 後: 範囲を置いていなければ既定の覚え @test(sake::guests scrollbars::the_default_host_matches_windows)
///
/// 篩型で絞らない: ウィンドウはどれでも (写すだけ)
#[flux_rs::spec(fn(&Window) -> Scroll)]
fn remembered(window: &Window) -> Scroll {
    window.scroll.as_deref().copied().unwrap_or_default()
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
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(crate::win::state("範囲を置くウィンドウが無い"))?;
    window.scroll = Some(Box::new(scroll));
    window.style = style;
    Ok(())
}

/// # 契約
/// - 拒む: SB_HORZ・SB_VERT 以外のバー、無いウィンドウ、大きさが 28 でないか mask が SIF_ALL でない SCROLLINFO なら `End`
/// - 後: SCROLLINFO に触れられなければ access violation。覚えが無ければ何も書かずに FALSE と ERROR_NO_SCROLLBARS。有れば範囲・ページ・位置と、つまみの位置 (位置と同じ) を書いて TRUE、最後のエラーは変えない @test(sake::guests scrollbars::the_default_host_matches_windows) @test(sake::guests wizform::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_scroll_info(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, info): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetScrollInfo";
    let side = Side::of(bar).ok_or(unsupported(API, User32Case::ScrollOtherBar))?;
    let scroll = remembered(ctx.dll().window(hwnd).ok_or(unsupported(API, User32Case::MissingWindow))?);
    let words = match ctx.read_or_raise::<[u32; 2]>(Va::new(info))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    if words != [SIZE, SIF_ALL] {
        return Err(unsupported(API, User32Case::ScrollOtherCall));
    }
    let Some(ranges) = scroll.memory.shown() else { return ctx.fail(WinError::NO_SCROLLBARS, FALSE) };
    let Range { min, max, page, pos } = ranges.get(side);
    let bytes = crate::guest::le_bytes(&[SIZE, SIF_ALL, min.cast_unsigned(), max.cast_unsigned(), page, pos.cast_unsigned(), pos.cast_unsigned()]);
    Ok(match ctx.write_or_raise(Va::new(info), &bytes)? {
        Ok(()) => Reply::Return(TRUE),
        Err(reply) => reply,
    })
}

/// # 契約
/// - 拒む: SB_CTL (Windows で測っていない) なら `End`
/// - 後: 無いウィンドウは 0 と ERROR_INVALID_WINDOW_HANDLE、無いバーは 0 と ERROR_INVALID_PARAMETER (guest/wizscroll.golden)、覚えが無いか捨てた後なら 0 と ERROR_NO_SCROLLBARS。有れば位置を返し、最後のエラーは変えない @test(sake::guests wizpop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_scroll_pos(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar): (u32, u32)) -> Result<Reply, End> {
    if bar == SB_CTL {
        return Err(unsupported("GetScrollPos", User32Case::ScrollOtherBar));
    }
    let Some(window) = ctx.dll().window(hwnd) else { return ctx.fail(WinError::INVALID_WINDOW_HANDLE, 0) };
    let Some(side) = Side::of(bar) else { return ctx.fail(WinError::INVALID_PARAMETER, 0) };
    match remembered(window).memory {
        Memory::Held(ranges) => Ok(Reply::Return(ranges.get(side).pos.cast_unsigned())),
        Memory::Erased | Memory::Absent => ctx.fail(WinError::NO_SCROLLBARS, 0),
    }
}
