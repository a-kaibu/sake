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

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{Bool32, ScrollBar};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use super::family::WS_CHILD;
use super::{Hwnd, Window};
use super::derived::bar::Extent;
use super::frame::{WS_HSCROLL, WS_VSCROLL};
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Range {
    /// 最小 (nMin)。
    #[save(1)]
    min: i32,
    /// 最大 (nMax)。
    #[save(2)]
    max: i32,
    /// ページ (nPage)。
    #[save(3)]
    page: u32,
    /// 位置 (nPos)。
    #[save(4)]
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
    /// - 後: 最小と最大が違って、ページがその差以下なら真 @kani(user_scroll_range_fits) @test(sake::guests flatsb::the_default_host_matches_windows)
    const fn movable(self) -> bool {
        self.max != self.min && self.page <= self.max.abs_diff(self.min)
    }

    /// GetScrollInfo が書く SCROLLINFO の語。
    ///
    /// # 契約
    /// - 後: 大きさ、SIF_ALL、最小、最大、ページ、位置、つまみの位置 (位置と同じ) の順 @kani(user_scroll_info_words) @test(sake::guests scrollbars::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 7])]
    const fn words(self) -> [u32; 7] {
        let Range { min, max, page, pos } = self;
        [SIZE, SIF_ALL, min.cast_unsigned(), max.cast_unsigned(), page, pos.cast_unsigned(), pos.cast_unsigned()]
    }

    /// 0 から 0 までの、位置 0 の範囲か (子と、作る途中のウィンドウで測った範囲)。
    ///
    /// # 契約
    /// - 後: 最小・最大・位置が 0 なら真 (ページはどれでも) @kani(user_scroll_set_empty)
    const fn empty(self) -> bool {
        matches!(self, Range { min: 0, max: 0, page: _, pos: 0 })
    }
}

/// 縦横の範囲の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Ranges {
    #[save(1)]
    horizontal: Range,
    #[save(2)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) enum Trail {
    /// 次の呼び出しは 0 にする (まだ範囲を置いていないか、前の呼び出しがバーの見えないまま枠を変えなかった)。
    #[default]
    #[save(1)]
    Clears,
    /// 次の呼び出しは変えない (前の呼び出しが枠を変えたか、バーが見える)。
    #[save(2)]
    Keeps,
    /// SIF_DISABLENOSCROLL で置いた後 (次の呼び出しを測っていない)。
    #[save(3)]
    Disabled,
}

/// 範囲の組の覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) enum Memory {
    /// 無い。
    #[default]
    #[save(1)]
    Absent,
    /// 最後のバーを消して捨てた。GetScrollPos は無いと答え、GetScrollInfo だけが既定の組を答える (guest/wizscroll.golden の h.fit3 と
    /// guest/scrollbars.golden の VHvhq)。
    #[save(2)]
    Erased,
    /// 有る。
    #[save(3)]
    Held(#[save(1)] Ranges),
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Scroll {
    #[save(1)]
    memory: Memory,
    #[save(2)]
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

    /// `side` に、空の範囲 `range` ([`Range::empty`]) を、枠も最後のエラーも変えずに置いた後の覚え。`child` は隠れた子か (偽なら、
    /// クライアントを決める前のウィンドウ)。`style` は今の様式。
    ///
    /// # 契約
    /// - 拒む: 空でない範囲か、バーの様式のあるウィンドウか、SIF_DISABLENOSCROLL で置いた後 (Windows で測っていない) なら、その場合
    /// - 後: `side` だけを替えた組を覚える。子で両方が動かせなくなれば、もう片方は既定の範囲に戻る。跡は変えない @kani(user_scroll_set_empty) @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests qlieform::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
    #[flux_rs::spec(fn(Self, Side, Range, u32, bool) -> Result<Scroll, User32Case>)]
    const fn quiet(self, side: Side, range: Range, style: u32, child: bool) -> Result<Scroll, User32Case> {
        if !range.empty() || style & (WS_HSCROLL | WS_VSCROLL) != 0 || matches!(self.trail, Trail::Disabled) {
            return Err(User32Case::ScrollOtherWindow);
        }
        let before = match self.memory.shown() {
            Some(ranges) => ranges,
            None => Ranges::DEFAULT,
        };
        let ranges = before.with(side, range);
        let reset = child && !ranges.horizontal.movable() && !ranges.vertical.movable();
        let ranges = if reset { Ranges::DEFAULT.with(side, range) } else { ranges };
        Ok(Scroll { memory: Memory::Held(ranges), trail: self.trail })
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
pub(in crate::win) fn place_range(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar, info, redraw): (Hwnd, ScrollBar, Va, Bool32)) -> Result<Reply, End> {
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
    let window = ctx.dll().window(hwnd).ok_or(crate::win::state("範囲を置くウィンドウが無い"))?;
    let creating = window.life == super::Life::Creating && window.border == super::Border::Raw;
    if creating || !super::frame::captioned(window.style) && window.style & WS_CHILD != 0 && !window.visible {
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
    let window = ctx.dll().window(hwnd.0).ok_or(crate::win::state("範囲を置くウィンドウが無い"))?;
    let (scroll, style) = (remembered(window), window.style);
    let range = given.fitted().filter(|_| mask == SIF_ALL).ok_or(unsupported(api, User32Case::ScrollOtherCall))?;
    let after = scroll.quiet(side, range, style, !creating).map_err(|case| unsupported(api, case))?;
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
    if (!redraw || row) && !window.icons.asked() || mask != SIF_ALL && super::frame::modal_window(window.style & !(WS_HSCROLL | WS_VSCROLL), window.ex_style) {
        return Err(unsupported(api, User32Case::ScrollOtherCall));
    }
    let (scroll, style, seen) = (remembered(window), window.style, window.visible);
    if seen && (mask != SIF_ALL || super::frame::modal_window(style, window.ex_style)) {
        return Err(unsupported(api, User32Case::VisibleWindow));
    }
    if mask == SIF_POS {
        let Some((moved, pos)) = scroll.moved(side, given.pos).map_err(|case| unsupported(api, case))? else { return ctx.fail(WinError::NO_SCROLLBARS, 0) };
        remember(ctx, handle, moved, style)?;
        return Ok(Reply::Return(pos.cast_unsigned()));
    }
    let range = given.fitted().ok_or(unsupported(api, User32Case::ScrollReversedRange))?;
    let settled = match mask {
        SIF_ALL => scroll.settle(side, range, style),
        SIF_ALL_DISABLE => scroll.disable(side, range, style).map(|scroll| Settled { scroll, style, error: None, draws: 1 }),
        _ => return Err(unsupported(api, User32Case::ScrollOtherCall)),
    }
    .map_err(|case| unsupported(api, case))?;
    if row && settled.style != style {
        return Err(unsupported(api, User32Case::ScrollOtherWindow));
    }
    if seen && !shown_unchanged(style, settled.style) {
        return Err(unsupported(api, User32Case::VisibleWindow));
    }
    remember(ctx, handle, settled.scroll, settled.style)?;
    let mut steps = if settled.style == style { Vec::new() } else {
        let mut steps = super::menu::set::frame_steps(ctx, handle, super::menu::set::MENU_REFRAME)?;
        steps.push(Step::AskIcons(handle));
        steps
    };
    if let Some(error) = settled.error {
        steps.push(Step::Error(error));
    }
    for _ in 0..settled.draws {
        steps.push(Step::AskIcons(handle));
        if row {
            steps.push(super::menu::init::init_step(handle));
        }
    }
    seq::run(ctx, at.thread, steps, Done::Value(range.pos.cast_unsigned()))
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
    window.scroll.as_deref().copied().unwrap_or_default()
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
    let window = ctx.dll_mut().windows.get_mut(&hwnd).ok_or(crate::win::state("範囲を置く欄が無い"))?;
    window.scroll = Some(Box::new(Scroll { memory: Memory::Held(ranges), trail: Trail::Disabled }));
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
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, ScrollBar, Va)) -> Result<Reply, End>)]
fn get_scroll_info(ctx: &mut Ctx<'_, '_, User>, (hwnd, bar, info): (Hwnd, ScrollBar, Va)) -> Result<Reply, End> {
    const API: &str = "GetScrollInfo";
    let (hwnd, bar, info) = (hwnd.0, bar.0, info.get());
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
    let bytes = crate::guest::le_bytes(&ranges.get(side).words());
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
pub(in crate::win) fn position(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (hwnd, bar): (Hwnd, ScrollBar)) -> Result<Reply, End> {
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
