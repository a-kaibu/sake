//! 翻訳した範囲と、その書き換えの見張り。

use sake_guestmem::backing::Backing;
use sake_guestmem::backing::{Generation, MapId};
use sake_guestmem::Page;
use sake_isa::Address;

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

/// 実行中のブロックが占める頁と、翻訳したときの世代 (二頁まで)。書き込みの後に世代が変わって
/// いれば、どのアドレス (別名を含む) からの書き込みでも、ブロックの命令のバイトが変わったかも
/// しれない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch<P = Page> {
    pub(super) first: Held<P>,
    pub(super) second: Option<Held<P>>,
}

/// 頁と、翻訳したときのその頁の世代 (組にしないのは、総称の型の導いた `Clone` が組の欄で Flux を止めるため)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Held<P> {
    pub(super) page: P,
    pub(super) generation: Generation,
}

impl<P: Copy> Watch<P> {
    /// 頁と世代の列から作る。三頁以上なら `None` (そのブロックは置かない)。
    ///
    /// # 契約
    /// - 拒む: 頁が無いか三頁以上なら `None`
    /// - 後: 一頁か二頁の頁と翻訳したときの世代 @test(a_write_through_an_alias_rewrites_the_running_block)
    #[must_use]
    pub const fn new(pages: &[(P, Generation)]) -> Option<Self> {
        match *pages {
            [(page, generation)] => Some(Watch { first: Held { page, generation }, second: None }),
            [(page, generation), (next, after)] => Some(Watch { first: Held { page, generation }, second: Some(Held { page: next, generation: after }) }),
            [] | [_, _, _, ..] => None,
        }
    }

    /// 占める頁。
    ///
    /// # 契約
    /// - 後: 占める頁 (一つ目、あれば二つ目) @test(a_write_through_an_alias_rewrites_the_running_block)
    pub fn pages(&self) -> impl Iterator<Item = P> {
        core::iter::once(self.first).chain(self.second).map(|held| held.page)
    }

    /// 占める頁と、翻訳したときのその頁の対応と保護 ([`Generation::map`])。
    ///
    /// # 契約
    /// - 後: 占める頁 (一つ目、あれば二つ目) と、翻訳したときのその頁の対応と保護 @test(a_remapped_linked_block_between_runs_runs_the_new_code)
    pub fn mappings(&self) -> impl Iterator<Item = (P, MapId)> {
        core::iter::once(self.first).chain(self.second).map(|held| (held.page, held.generation.map))
    }

    /// どれかの頁の世代が変わったか。
    ///
    /// # 契約
    /// - 後: どれかの頁の `bus` の今の世代が、翻訳したときの世代と違うか @test(a_write_through_an_alias_rewrites_the_running_block)
    #[must_use]
    pub fn changed<A, B: Backing<A, P> + ?Sized>(&self, bus: &B) -> bool {
        let moved = |held: Held<P>| bus.generation(held.page) != held.generation;
        moved(self.first) || self.second.is_some_and(moved)
    }
}

/// 実行中のブロックの命令: 占めるバイトと、占める頁の世代。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Running<A = u32, P = Page> {
    /// 命令が占めるバイト。
    pub span: Span<A>,
    /// 命令が占める頁の世代。
    pub watch: Watch<P>,
}
