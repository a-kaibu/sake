//! 翻訳した範囲と、その書き換えの見張り。

use sake_guestmem::backing::Backing;
use sake_guestmem::backing::{Generation, MapId};
use sake_guestmem::Page;
use sake_isa::Address;
use std::rc::Rc;

/// 実行中のブロックの命令が占めるバイト (`start` から `bytes` バイト。番地の型 `A` の端で回る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span<A = u32> {
    /// 最初のバイト。
    pub start: A,
    /// バイト数。
    pub bytes: u32,
}

impl<A: Address> Span<A> {
    /// `addr` から `len` バイトと重なるか。
    ///
    /// # 契約
    /// - 後: `addr` から `len` バイトが、命令の占めるバイトと重なるか (番地の型の端で回る) @test(a_block_that_rewrites_its_own_next_instruction_runs_the_new_instruction)
    #[must_use]
    pub fn overlaps(self, addr: A, len: u32) -> bool {
        addr.since(self.start) < u64::from(self.bytes) || (self.bytes > 0 && self.start.since(addr) < u64::from(len))
    }
}

/// 一つの module に取り込める呼び出し先の範囲の数。
pub const CALLEES_MOST: usize = 4;

/// 一つの module の命令が占める範囲: 入口から続く範囲と、取り込んだ呼び出し先の範囲 (互いに離れていてよい)。
///
/// 置き場はブロックごとにこれを持つので、呼び出し先の範囲は取り込んだブロックだけが別に確保する (写しは参照の数を増やすだけ)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spans<A = u32> {
    /// 入口から続く範囲。
    pub first: Span<A>,
    callees: Option<Rc<[Span<A>]>>,
}

impl<A: Copy> Spans<A> {
    /// 続いた一つの範囲だけ。
    ///
    /// # 契約
    /// - 後: `first` だけの範囲の列 @test(spans_overlap_exactly_where_any_of_them_does)
    #[must_use]
    pub const fn one(first: Span<A>) -> Self {
        Spans { first, callees: None }
    }

    /// 呼び出し先の範囲 `callee` を足したもの。
    ///
    /// # 契約
    /// - 拒む: 呼び出し先が [`CALLEES_MOST`] 個あれば `None`
    /// - 後: 今の範囲と `callee` @test(spans_overlap_exactly_where_any_of_them_does)
    #[must_use]
    pub fn with(mut self, callee: Span<A>) -> Option<Self> {
        let held = self.callees();
        if held.len() >= CALLEES_MOST {
            return None;
        }
        self.callees = Some(held.iter().copied().chain(core::iter::once(callee)).collect());
        Some(self)
    }

    fn callees(&self) -> &[Span<A>] {
        match &self.callees {
            Some(callees) => callees,
            None => &[],
        }
    }

    /// 全ての範囲 (先頭が最初)。
    ///
    /// # 契約
    /// - 後: 入口からの範囲と、足した順の呼び出し先の範囲 @test(spans_overlap_exactly_where_any_of_them_does)
    pub fn iter(&self) -> impl Iterator<Item = Span<A>> {
        core::iter::once(self.first).chain(self.callees().iter().copied())
    }
}

impl<A: Address> Spans<A> {
    /// `addr` から `len` バイトがどれかの範囲と重なるか。
    ///
    /// # 契約
    /// - 後: どれかの範囲の [`Span::overlaps`] @test(spans_overlap_exactly_where_any_of_them_does)
    #[must_use]
    pub fn overlaps(&self, addr: A, len: u32) -> bool {
        self.iter().any(|span| span.overlaps(addr, len))
    }
}

/// 一つの module が見張れる頁の数: 範囲ごとに二頁まで。
pub const PAGES_MOST: usize = 2 * (1 + CALLEES_MOST);

/// 実行中のブロックが占める頁と、翻訳したときの世代 ([`PAGES_MOST`] 頁まで)。書き込みの後に世代が変わって
/// いれば、どのアドレス (別名を含む) からの書き込みでも、ブロックの命令のバイトが変わったかも
/// しれない。
///
/// 続いた一つの範囲のブロックは二頁までで、その二つは中に持つ。呼び出し先を取り込んだブロックの残りの頁だけを別に
/// 確保する (写しは参照の数を増やすだけ)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watch<P = Page> {
    pub(super) first: Held<P>,
    pub(super) second: Option<Held<P>>,
    pub(super) rest: Option<Rc<[Held<P>]>>,
}

/// 頁と、翻訳したときのその頁の世代 (組にしないのは、総称の型の導いた `Clone` が組の欄で Flux を止めるため)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Held<P> {
    pub(super) page: P,
    pub(super) generation: Generation,
}

impl<P: Copy> Watch<P> {
    /// 頁と世代の列から作る。[`PAGES_MOST`] を超えたら `None` (そのブロックは置かない)。
    ///
    /// # 契約
    /// - 拒む: 頁が無いか [`PAGES_MOST`] を超えれば `None`
    /// - 後: 与えた順の頁と翻訳したときの世代 @test(a_write_through_an_alias_rewrites_the_running_block) @test(a_watch_changes_exactly_when_one_of_its_pages_does)
    #[must_use]
    pub fn new(pages: &[(P, Generation)]) -> Option<Self> {
        let (&(page, generation), rest) = pages.split_first()?;
        if rest.len() >= PAGES_MOST {
            return None;
        }
        let held = |&(page, generation): &(P, Generation)| Held { page, generation };
        let (second, rest) = match rest.split_first() {
            Some((second, [])) => (Some(held(second)), None),
            Some((second, rest)) => (Some(held(second)), Some(rest.iter().map(held).collect())),
            None => (None, None),
        };
        Some(Watch { first: Held { page, generation }, second, rest })
    }

    fn held(&self) -> impl Iterator<Item = Held<P>> {
        let rest: &[Held<P>] = match &self.rest {
            Some(rest) => rest,
            None => &[],
        };
        core::iter::once(self.first).chain(self.second).chain(rest.iter().copied())
    }

    /// 占める頁。
    ///
    /// # 契約
    /// - 後: 占める頁 (作ったときの順) @test(a_write_through_an_alias_rewrites_the_running_block)
    pub fn pages(&self) -> impl Iterator<Item = P> {
        self.held().map(|held| held.page)
    }

    /// 占める頁と、翻訳したときのその頁の対応と保護 ([`Generation::map`])。
    ///
    /// # 契約
    /// - 後: 占める頁 (作ったときの順) と、翻訳したときのその頁の対応と保護 @test(a_remapped_linked_block_between_runs_runs_the_new_code)
    pub fn mappings(&self) -> impl Iterator<Item = (P, MapId)> {
        self.held().map(|held| (held.page, held.generation.map))
    }

    /// どれかの頁の世代が変わったか。
    ///
    /// # 契約
    /// - 後: どれかの頁の `bus` の今の世代が、翻訳したときの世代と違うか @test(a_write_through_an_alias_rewrites_the_running_block) @test(a_watch_changes_exactly_when_one_of_its_pages_does)
    #[must_use]
    pub fn changed<A, B: Backing<A, P> + ?Sized>(&self, bus: &B) -> bool {
        self.differs(|page| bus.generation(page))
    }

    /// `now` の答える世代が、どれかの頁で翻訳したときの世代と違うか。
    fn differs<F: Fn(P) -> Generation>(&self, now: F) -> bool {
        self.held().any(|held| now(held.page) != held.generation)
    }
}

/// 実行中のブロックの命令: 占めるバイトと、占める頁の世代。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running<A = u32, P = Page> {
    /// 命令が占める範囲。
    pub span: Spans<A>,
    /// 命令が占める頁の世代。
    pub watch: Watch<P>,
}

#[cfg(test)]
mod tests;
