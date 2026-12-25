//! ウィンドウの縦横のスクロールバーの覚えと、範囲・位置を置いた結果の規則。
//!
//! Windows 実機で測った規則は `sake-user32` の `scroll` にある。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// WS_VSCROLL。
pub const WS_VSCROLL: u32 = 0x0020_0000;
/// WS_HSCROLL。
pub const WS_HSCROLL: u32 = 0x0010_0000;
/// SCROLLINFO の大きさ。
pub const SIZE: u32 = 28;
/// SIF_ALL (SIF_RANGE | SIF_PAGE | SIF_POS | SIF_TRACKPOS)。
pub const SIF_ALL: u32 = 0x17;

/// 範囲を置く呼び方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// SetScrollInfo の SIF_ALL。
    Info,
    /// SetScrollRange。
    Range,
    /// SetScrollPos。
    Position,
}

/// 置いた後のスレッドの最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastError {
    /// ERROR_SUCCESS。
    Success,
    /// ERROR_NO_SCROLLBARS。
    NoScrollBars,
}

/// Windows で測っていないので断る形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// SIF_DISABLENOSCROLL で置いた後。
    AfterDisable,
    /// 測っていない状態での SIF_DISABLENOSCROLL。
    Disable,
    /// 枠を変えない置き方の外の形。
    OtherWindow,
    /// 最後のバーを消した後に位置だけを置く (GetScrollInfo 以外)。
    PositionAfterErase,
    /// 最後のバーを消した後の SetScrollRange・SetScrollPos。
    AfterErase,
    /// ShowScrollBar か EnableScrollBar の後の、隠れたバーへの SetScrollPos (その後の呼び出しの出し入れが測った規則で説明できない)。
    HiddenPosition,
}

/// どちらのスクロールバーか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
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
    #[must_use]
    pub const fn of(bar: u32) -> Option<Side> {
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
    #[must_use]
    pub const fn style(self) -> u32 {
        match self {
            Side::Horizontal => WS_HSCROLL,
            Side::Vertical => WS_VSCROLL,
        }
    }

    /// [`Wanted`] のビット。
    ///
    /// # 契約
    /// - 後: 横が 1、縦が 2 @test(wanting_remembers_each_bar)
    ///
    /// 篩型で絞らない: バーは二つ (表を引くだけ)
    #[flux_rs::spec(fn(Self) -> u8)]
    const fn bit(self) -> u8 {
        match self {
            Side::Horizontal => 1,
            Side::Vertical => 2,
        }
    }
}

/// 一つのバーの範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Range {
    /// 最小 (nMin)。
    #[save(1)]
    pub min: i32,
    /// 最大 (nMax)。
    #[save(2)]
    pub max: i32,
    /// ページ (nPage)。
    #[save(3)]
    pub page: u32,
    /// 位置 (nPos)。
    #[save(4)]
    pub pos: i32,
}

impl Range {
    /// 覚えが有るになったときの、置かれていないバーの範囲。
    pub const DEFAULT: Range = Range { min: 0, max: 100, page: 0, pos: 0 };

    /// 渡された範囲を収めたもの。
    ///
    /// # 契約
    /// - 拒む: 最大が最小より小さいか、最大と最小の差が 31 ビットに収まらなければ `None`
    /// - 後: ページを範囲の長さ (最大 - 最小 + 1) まで、位置を最小から最後のページの頭 (ページが 0 なら最大) までに収めた範囲 @kani(user_scroll_range_fits)
    ///
    /// 篩型で絞らない: 渡された範囲はどの値でも (桁あふれは拒む)
    #[flux_rs::spec(fn(Self) -> Option<Range>)]
    #[must_use]
    pub const fn fitted(self) -> Option<Range> {
        let Some(last) = self.max.checked_sub(self.min) else { return None };
        if last < 0 {
            return None;
        }
        let length = last.cast_unsigned().saturating_add(1);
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

    /// 四つの値がどれも同じか。
    ///
    /// # 契約
    /// - 後: `==` と同じ @test(wanting_remembers_each_bar)
    ///
    /// 篩型で絞らない: 値はどれでも (比べるだけ)
    #[flux_rs::spec(fn(Self, Range) -> bool)]
    #[must_use]
    const fn same(self, other: Range) -> bool {
        self.min == other.min && self.max == other.max && self.page == other.page && self.pos == other.pos
    }

    /// ページが範囲に足りず、バーを動かせるか。
    ///
    /// # 契約
    /// - 後: 最小と最大が違って、ページがその差以下なら真 @kani(user_scroll_range_fits) @test(sake::guests flatsb::the_default_host_matches_windows)
    #[must_use]
    pub const fn movable(self) -> bool {
        self.max != self.min && self.page <= self.max.abs_diff(self.min)
    }

    /// GetScrollInfo が書く SCROLLINFO の語。
    ///
    /// # 契約
    /// - 後: 大きさ、SIF_ALL、最小、最大、ページ、位置、つまみの位置 (位置と同じ) の順 @kani(user_scroll_info_words) @test(sake::guests scrollbars::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> [u32; 7])]
    #[must_use]
    pub const fn words(self) -> [u32; 7] {
        let Range { min, max, page, pos } = self;
        [SIZE, SIF_ALL, min.cast_unsigned(), max.cast_unsigned(), page, pos.cast_unsigned(), pos.cast_unsigned()]
    }

    /// 0 から 0 までの、位置 0 の範囲か (子と、作る途中のウィンドウで測った範囲)。
    ///
    /// # 契約
    /// - 後: 最小・最大・位置が 0 なら真 (ページはどれでも) @kani(user_scroll_set_empty)
    #[must_use]
    pub const fn empty(self) -> bool {
        matches!(self, Range { min: 0, max: 0, page: _, pos: 0 })
    }
}

/// 縦横の範囲の組。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ranges {
    /// 横のバー。
    #[save(1)]
    pub horizontal: Range,
    /// 縦のバー。
    #[save(2)]
    pub vertical: Range,
}

impl Ranges {
    /// どちらも置かれていない組。
    pub const DEFAULT: Ranges = Ranges { horizontal: Range::DEFAULT, vertical: Range::DEFAULT };

    /// `side` の範囲。
    ///
    /// # 契約
    /// - 後: `side` の範囲 @kani(user_scroll_settles)
    #[must_use]
    pub const fn get(self, side: Side) -> Range {
        match side {
            Side::Horizontal => self.horizontal,
            Side::Vertical => self.vertical,
        }
    }

    /// `side` を `range` に替えた組。
    ///
    /// # 契約
    /// - 後: `side` だけを替えた組 @kani(user_scroll_settles)
    #[must_use]
    pub const fn with(self, side: Side, range: Range) -> Ranges {
        match side {
            Side::Horizontal => Ranges { horizontal: range, vertical: self.vertical },
            Side::Vertical => Ranges { horizontal: self.horizontal, vertical: range },
        }
    }
}

/// 前の呼び出しの跡: 次に範囲を置く呼び出しが最後のエラーを 0 にするか。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Trail {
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
pub enum Memory {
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
    #[must_use]
    pub const fn shown(self) -> Option<Ranges> {
        match self {
            Memory::Absent => None,
            Memory::Erased => Some(Ranges::DEFAULT),
            Memory::Held(ranges) => Some(ranges),
        }
    }
}

/// バーごとの、範囲を置く呼び出し (SetScrollInfo・SetScrollRange) が最後に決めた出し入れ。もう「出す」と決めたバーに同じ範囲を
/// 置き直しても様式は足さないので、ShowScrollBar で隠したバーは、範囲を変えるまで出ない (guest/showbar.golden)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Wanted {
    /// SB_HORZ が 1、SB_VERT が 2 のビットの和。
    #[save(1)]
    bits: u8,
}

impl Wanted {
    /// `side` の範囲の呼び出しが「出す」と決めたか。
    ///
    /// # 契約
    /// - 後: [`Wanted::with`] で最後に `side` に渡した値 @test(wanting_remembers_each_bar)
    #[must_use]
    pub const fn get(self, side: Side) -> bool {
        self.bits & side.bit() != 0
    }

    /// `side` だけを `show` にする。
    ///
    /// # 契約
    /// - 後: `side` が `show` で、もう一方は前のまま @test(wanting_remembers_each_bar)
    #[must_use]
    pub const fn with(self, side: Side, show: bool) -> Wanted {
        let bits = if show { self.bits | side.bit() } else { self.bits & !side.bit() };
        Wanted { bits }
    }
}

/// EnableScrollBar で使えなくした矢印。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Arrows {
    /// 下の 2 ビットが SB_HORZ、次の 2 ビットが SB_VERT の ESB_* の値。
    #[save(1)]
    bits: u8,
}

impl Arrows {
    /// `side` の矢印を `disabled` (ESB_* の下の 2 ビット) にする。
    ///
    /// # 契約
    /// - 後: `side` の 2 ビットだけが `disabled` の下の 2 ビット @test(disabling_arrows_keeps_the_other_bar)
    #[must_use]
    pub const fn with(self, side: Side, disabled: u32) -> Arrows {
        let two = disabled.to_le_bytes()[0] & 3;
        let bits = match side {
            Side::Horizontal => (self.bits & !0b11) | two,
            Side::Vertical => (self.bits & !0b1100) | (two << 2),
        };
        Arrows { bits }
    }
}

/// ウィンドウのスクロールバーの覚え。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Scroll {
    /// 置いた範囲の覚え。
    #[save(1)]
    pub memory: Memory,
    /// 前の置き方の跡。
    #[save(2)]
    pub trail: Trail,
    /// 範囲の呼び出しが決めた出し入れ。
    #[save(3, absent = Wanted::default())]
    pub wanted: Wanted,
    /// 使えなくした矢印。
    #[save(4, absent = Arrows::default())]
    pub arrows: Arrows,
    /// ShowScrollBar か EnableScrollBar を呼んだ後か。
    #[save(5, absent = false)]
    pub toggled: bool,
}

/// 範囲を置いた結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settled {
    /// 後の覚え。
    pub scroll: Scroll,
    /// 後の様式。
    pub style: u32,
    /// 最後のエラー (`None` は変えない)。
    pub error: Option<LastError>,
    /// 枠を変えた後に題名の欄を描き直す数 (描き直すたびにアイコンを尋ねるウィンドウ [`super::frame::modal_window`] が見せる)。
    pub draws: usize,
}

impl Scroll {
    /// `side` に、収めた範囲 `range` を SIF_ALL で置いた結果。`style` は今の様式。
    ///
    /// # 契約
    /// - 拒む: SIF_DISABLENOSCROLL で置いた後なら、その場合
    /// - 後: `range` を動かせれば `side` の様式のビットを立て、動かせなければ落とす。どちらのバーも動かせなくなれば ERROR_NO_SCROLLBARS で、様式が変わったなら覚えを捨てた後 ([`Memory::Erased`])、変わらなければ覚え無し。他は、前の跡が [`Trail::Clears`] か、最後のバーを消したなら最後のエラーは 0、そうでなければ変えない。跡は、様式が変わったかバーが見えれば [`Trail::Keeps`]、他は [`Trail::Clears`]。題名の欄は、`range` を動かせれば 3 度、動かせなければ 1 度描き直し、前の跡が [`Trail::Clears`] で覚えが残ればその倍 (guest/wizscroll.golden) @kani(user_scroll_settles) @test(sake::guests scrollbars::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (二つのビットを替えるだけ)
    #[flux_rs::spec(fn(Self, How, Side, Range, u32) -> Result<Settled, Refusal>)]
    pub const fn settle(self, how: How, side: Side, range: Range, style: u32) -> Result<Settled, Refusal> {
        const BARS: u32 = WS_HSCROLL | WS_VSCROLL;
        let clears = match self.trail {
            Trail::Clears => true,
            Trail::Keeps => false,
            Trail::Disabled => return Err(Refusal::AfterDisable),
        };
        if matches!((how, self.memory), (How::Range | How::Position, Memory::Erased)) {
            return Err(Refusal::AfterErase);
        }
        let before = match self.memory.shown() {
            Some(ranges) => ranges,
            None => Ranges::DEFAULT,
        };
        let ranges = before.with(side, range);
        let (after, wanted) = match how {
            How::Position => (style, self.wanted),
            How::Info | How::Range if !range.movable() => (style & !side.style(), self.wanted.with(side, false)),
            How::Info | How::Range if self.wanted.get(side) && range.same(before.get(side)) => (style, self.wanted),
            How::Info | How::Range => (style | side.style(), self.wanted.with(side, true)),
        };
        if matches!(how, How::Position) && self.toggled && after & side.style() == 0 {
            return Err(Refusal::HiddenPosition);
        }
        let changed = after != style;
        let seen = after & BARS != 0;
        let kept = ranges.horizontal.movable() || ranges.vertical.movable();
        let discards = matches!(how, How::Info) && !kept;
        let extra = matches!(how, How::Info) && changed && !seen;
        // SetScrollPos が最後のエラーを 0 にするのは、そのバーが見えているときだけ
        let clears = clears && (!matches!(how, How::Position) || after & side.style() != 0);
        let error = if discards {
            Some(LastError::NoScrollBars)
        } else if clears || extra {
            Some(LastError::Success)
        } else {
            None
        };
        let memory = match (!discards, changed) {
            (true, _) => Memory::Held(ranges),
            (false, true) => Memory::Erased,
            (false, false) => Memory::Absent,
        };
        let draws = match (range.movable(), clears && !discards) {
            (true, true) => 6,
            (true, false) => 3,
            (false, true) => 2,
            (false, false) => 1,
        };
        // 同じ範囲を置き直すだけの SetScrollRange は、隠れたバーの跡を変えない
        let repeated = matches!(how, How::Range) && self.wanted.get(side) && range.same(before.get(side));
        let trail = match how {
            How::Info if changed || seen => Trail::Keeps,
            How::Range | How::Position if seen => Trail::Keeps,
            How::Range if repeated => self.trail,
            How::Info | How::Range | How::Position => Trail::Clears,
        };
        Ok(Settled { scroll: Scroll { memory, trail, wanted, arrows: self.arrows, toggled: self.toggled }, style: after, error, draws })
    }

    /// ShowScrollBar で `side` を出し入れした後の覚えと様式。
    ///
    /// # 契約
    /// - 拒む: SIF_DISABLENOSCROLL で置いた後と、覚えを捨てた後なら、その場合
    /// - 後: `side` の様式のビットだけが `show`。出すときに覚えが無ければ既定の範囲を覚える。跡・出し入れの決め・矢印は変えない @test(sake::guests showbar::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (ビットを足すか引くだけ)
    #[flux_rs::spec(fn(Self, Side, bool, u32) -> Result<(Scroll, u32), Refusal>)]
    pub const fn show(self, side: Side, show: bool, style: u32) -> Result<(Scroll, u32), Refusal> {
        if matches!(self.trail, Trail::Disabled) {
            return Err(Refusal::AfterDisable);
        }
        let memory = match self.memory {
            Memory::Erased => return Err(Refusal::AfterErase),
            Memory::Absent if show => Memory::Held(Ranges::DEFAULT),
            Memory::Absent => Memory::Absent,
            Memory::Held(ranges) => Memory::Held(ranges),
        };
        let style = if show { style | side.style() } else { style & !side.style() };
        Ok((Scroll { memory, toggled: true, ..self }, style))
    }

    /// 矢印を `arrows` にした後の覚えと、最後のエラー。変わらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: SIF_DISABLENOSCROLL で置いた後と、覚えを捨てた後なら、その場合
    /// - 後: 矢印が同じなら `None`。違えば、覚えが無ければ既定の範囲を覚え、跡が [`Trail::Clears`] で矢印を使えなくするなら最後のエラーは 0 で、跡は [`Trail::Keeps`] @test(sake::guests showbar::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 矢印はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Self, Arrows) -> Result<Option<(Scroll, Option<LastError>)>, Refusal>)]
    pub const fn enable(self, arrows: Arrows) -> Result<Option<(Scroll, Option<LastError>)>, Refusal> {
        if matches!(self.trail, Trail::Disabled) {
            return Err(Refusal::AfterDisable);
        }
        if matches!(self.memory, Memory::Erased) {
            return Err(Refusal::AfterErase);
        }
        if arrows.bits == self.arrows.bits {
            return Ok(None);
        }
        // 使えるようにするだけの呼び出しは、最後のエラーも跡も変えない
        let disables = arrows.bits & !self.arrows.bits != 0;
        let error = if disables && matches!(self.trail, Trail::Clears) { Some(LastError::Success) } else { None };
        let trail = if disables { Trail::Keeps } else { self.trail };
        let memory = match self.memory {
            Memory::Held(ranges) => Memory::Held(ranges),
            Memory::Absent | Memory::Erased => Memory::Held(Ranges::DEFAULT),
        };
        Ok(Some((Scroll { memory, trail, arrows, toggled: true, ..self }, error)))
    }

    /// `side` に、収めた範囲 `range` を SIF_ALL | SIF_DISABLENOSCROLL で置いた後の覚え。`style` は今の様式。
    ///
    /// # 契約
    /// - 拒む: 測った形 (覚えを捨てた後で、跡が [`Trail::Keeps`] で、どちらのバーも見えず、`range` を動かせない) でなければ、その場合
    /// - 後: 既定の組の `side` の範囲だけを替えた組を覚え、跡は [`Trail::Disabled`] @kani(user_scroll_disabled) @test(sake::guests wizform::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
    #[flux_rs::spec(fn(Self, Side, Range, u32) -> Result<Scroll, Refusal>)]
    pub const fn disable(self, side: Side, range: Range, style: u32) -> Result<Scroll, Refusal> {
        match (self.memory, self.trail) {
            (Memory::Erased, Trail::Keeps) if style & (WS_HSCROLL | WS_VSCROLL) == 0 && !range.movable() => Ok(Scroll { memory: Memory::Held(Ranges::DEFAULT.with(side, range)), trail: Trail::Disabled, ..self }),
            _ => Err(Refusal::Disable),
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
    #[flux_rs::spec(fn(Self, Side, Range, u32, bool) -> Result<Scroll, Refusal>)]
    pub const fn quiet(self, side: Side, range: Range, style: u32, child: bool) -> Result<Scroll, Refusal> {
        if !range.empty() || style & (WS_HSCROLL | WS_VSCROLL) != 0 || matches!(self.trail, Trail::Disabled) {
            return Err(Refusal::OtherWindow);
        }
        let before = match self.memory.shown() {
            Some(ranges) => ranges,
            None => Ranges::DEFAULT,
        };
        let ranges = before.with(side, range);
        let reset = child && !ranges.horizontal.movable() && !ranges.vertical.movable();
        let ranges = if reset { Ranges::DEFAULT.with(side, range) } else { ranges };
        Ok(Scroll { memory: Memory::Held(ranges), ..self })
    }

    /// `side` の位置だけを `pos` にした覚えと、収めた位置。
    ///
    /// # 契約
    /// - 拒む: 覚えを捨てた後 ([`Memory::Erased`]。Windows で測っていない) なら、その場合
    /// - 後: 覚えが無ければ `None`。有れば `side` の位置を収めて置いた覚え (跡は変えない) と、その位置 @kani(user_scroll_moves) @test(sake::guests scrollbars::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲に収める)
    #[flux_rs::spec(fn(Self, Side, i32) -> Result<Option<(Scroll, i32)>, Refusal>)]
    pub const fn moved(self, side: Side, pos: i32) -> Result<Option<(Scroll, i32)>, Refusal> {
        let ranges = match self.memory {
            Memory::Absent => return Ok(None),
            Memory::Erased => return Err(Refusal::PositionAfterErase),
            Memory::Held(ranges) => ranges,
        };
        let old = ranges.get(side);
        let Some(range) = (Range { min: old.min, max: old.max, page: old.page, pos }).fitted() else { return Ok(None) };
        Ok(Some((Scroll { memory: Memory::Held(ranges.with(side, range)), ..self }, range.pos)))
    }
}
