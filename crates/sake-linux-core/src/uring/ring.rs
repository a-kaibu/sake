//! 二つの輪の進め方。ゲストが書いた末尾と先頭を読み、要求を取り出し、答えを置く。

use super::draining::Finished;
use std::collections::VecDeque;

use super::completion::{Completion, MORE};
use super::entry::Entry;
use super::layout::{
    CQ_ENTRIES, CQ_FLAGS, CQ_HEAD, CQ_MASK, CQ_TAIL, CQES, EVENTFD_DISABLED, Layout, OVERFLOWED, Part, SQ_DROPPED, SQ_ENTRIES, SQ_FLAGS, SQ_HEAD, SQ_MASK, SQ_TAIL,
};

/// ゲストと分け合うメモリ。
pub trait Shared {
    /// 読み書きの失敗。
    type Failure;

    /// `part` の `at` から `out` の長さを読む。
    ///
    /// # Errors
    ///
    /// 置いた内容の外か、ホストの失敗。
    fn read(&mut self, part: Part, at: u64, out: &mut [u8]) -> Result<(), Self::Failure>;

    /// `part` の `at` へ `data` を書く。
    ///
    /// # Errors
    ///
    /// 置いた内容の外か、ホストの失敗。
    fn write(&mut self, part: Part, at: u64, data: &[u8]) -> Result<(), Self::Failure>;
}

/// 要求の輪から取り出したもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 要求。
    Entry(Entry),
    /// 番号の列が輪の外を指していた。数えて捨てる。
    Dropped,
}

/// 一つの組の、OS の側が持つもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    layout: Layout,
    head: u32,
    tail: u32,
    /// eventfd へ知らせ終えた完了の末尾。
    announced: u32,
    /// 完了の輪に入らなかった答え。
    overflow: VecDeque<Completion>,
    /// 置いた答えのうち、要求の終わりの数。
    finished: Finished,
}

impl Ring {
    /// 形 `layout` の、空の組。
    #[must_use]
    pub const fn new(layout: Layout) -> Ring {
        Ring { layout, head: 0, tail: 0, announced: 0, overflow: VecDeque::new(), finished: Finished::NONE }
    }

    /// 形。
    #[must_use]
    pub const fn layout(&self) -> Layout {
        self.layout
    }

    /// 始めの内容 (輪の大きさと番号の下の桁の型) を書く。
    ///
    /// # 契約
    /// - 後: 大きさと型の欄 @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn prepare<M: Shared>(&self, memory: &mut M) -> Result<(), M::Failure> {
        let (requests, completions) = (self.layout.requests(), self.layout.completions());
        for (at, value) in [(SQ_MASK, requests.wrapping_sub(1)), (CQ_MASK, completions.wrapping_sub(1)), (SQ_ENTRIES, requests), (CQ_ENTRIES, completions)] {
            memory.write(Part::Rings, at, &value.to_le_bytes())?;
        }
        Ok(())
    }

    /// 受け付けられる要求の数。
    ///
    /// # 契約
    /// - 後: ゲストの末尾と OS の先頭の差で、輪の大きさ以下 @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn waiting<M: Shared>(&self, memory: &mut M) -> Result<u32, M::Failure> {
        Ok(load(memory, SQ_TAIL)?.wrapping_sub(self.head).min(self.layout.requests()))
    }

    /// 次の要求を取り出して、ゲストに見せる先頭を進める。
    ///
    /// # 契約
    /// - 前: [`Ring::waiting`] が 0 でない @caller
    /// - 後: 番号の列の指す要求。番号が輪の外なら、捨てた数を増やす @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn take<M: Shared>(&mut self, memory: &mut M) -> Result<Taken, M::Failure> {
        let mask = self.layout.requests().wrapping_sub(1);
        let slot = self.head & mask;
        let index = match self.layout.array() {
            Some(array) => {
                let mut bytes = [0; 4];
                memory.read(Part::Rings, u64::from(array).saturating_add(u64::from(slot).saturating_mul(4)), &mut bytes)?;
                u32::from_le_bytes(bytes)
            }
            None => slot,
        };
        self.head = self.head.wrapping_add(1);
        memory.write(Part::Rings, SQ_HEAD, &self.head.to_le_bytes())?;
        if index >= self.layout.requests() {
            let dropped = load(memory, SQ_DROPPED)?.wrapping_add(1);
            memory.write(Part::Rings, SQ_DROPPED, &dropped.to_le_bytes())?;
            return Ok(Taken::Dropped);
        }
        let mut bytes = [0; 64];
        memory.read(Part::Entries, u64::from(index).saturating_mul(u64::from(self.layout.entry_size())), &mut bytes)?;
        Ok(Taken::Entry(Entry::read(&bytes)))
    }

    /// 完了の輪にまだ読まれていない答えの数。
    ///
    /// # 契約
    /// - 後: OS の末尾とゲストの先頭の差 @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn ready<M: Shared>(&self, memory: &mut M) -> Result<u32, M::Failure> {
        Ok(self.tail.wrapping_sub(load(memory, CQ_HEAD)?))
    }

    /// これまでに置いた答えの数 (2^32 で回る)。
    ///
    /// # 契約
    /// - 後: 答えを置くたびに増える @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    #[must_use]
    pub const fn placed(&self) -> u32 {
        self.tail
    }

    /// 置いた答えのうち、要求の終わりの数 (続きのある答えは数えない)。折り返す。
    #[must_use]
    pub const fn finished(&self) -> Finished {
        self.finished
    }

    /// 取っておかずに置ける答えの数。
    ///
    /// # 契約
    /// - 後: 取っておいた答えがあれば 0 @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    pub fn room<M: Shared>(&self, memory: &mut M) -> Result<u32, M::Failure> {
        if !self.overflow.is_empty() {
            return Ok(0);
        }
        Ok(self.layout.completions().saturating_sub(self.ready(memory)?))
    }

    /// 前に調べてから答えが置かれ、ゲストが eventfd への知らせを止めていなければ `true`。
    ///
    /// # 契約
    /// - 後: 同じ答えを二度は知らせない @test(sake-linux-core uring::tests::new_completions_are_announced_once)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn announce<M: Shared>(&mut self, memory: &mut M) -> Result<bool, M::Failure> {
        if self.tail == self.announced {
            return Ok(false);
        }
        self.announced = self.tail;
        Ok(load(memory, CQ_FLAGS)? & EVENTFD_DISABLED == 0)
    }

    /// 答えを置く。輪が一杯か、先に溢れた答えがあれば、取っておいて旗を立てる。
    ///
    /// # 契約
    /// - 後: 答えは置いた順のまま @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn post<M: Shared>(&mut self, memory: &mut M, completion: Completion) -> Result<(), M::Failure> {
        if !self.overflow.is_empty() || self.ready(memory)? >= self.layout.completions() {
            self.overflow.push_back(completion);
            return flag(memory, true);
        }
        self.place(memory, completion)
    }

    /// 取っておいた答えを、輪の空きの分だけ置く。
    ///
    /// # 契約
    /// - 後: 全て置ければ旗を下ろす @test(sake-linux-core uring::tests::the_ring_keeps_its_protocol)
    ///
    /// # Errors
    ///
    /// `memory` の失敗。
    pub fn flush<M: Shared>(&mut self, memory: &mut M) -> Result<(), M::Failure> {
        while !self.overflow.is_empty() && self.ready(memory)? < self.layout.completions() {
            let Some(completion) = self.overflow.pop_front() else { break };
            self.place(memory, completion)?;
        }
        if self.overflow.is_empty() { flag(memory, false) } else { Ok(()) }
    }

    fn place<M: Shared>(&mut self, memory: &mut M, completion: Completion) -> Result<(), M::Failure> {
        if completion.flags & MORE == 0 {
            self.finished = self.finished.another();
        }
        let slot = self.tail & self.layout.completions().wrapping_sub(1);
        let at = u64::from(CQES).saturating_add(u64::from(slot).saturating_mul(u64::from(self.layout.completion_size())));
        let mut bytes = completion.bytes().to_vec();
        if self.layout.completion_size() == 32 {
            bytes.resize(32, 0);
        }
        memory.write(Part::Rings, at, &bytes)?;
        self.tail = self.tail.wrapping_add(1);
        memory.write(Part::Rings, CQ_TAIL, &self.tail.to_le_bytes())
    }
}

fn load<M: Shared>(memory: &mut M, at: u64) -> Result<u32, M::Failure> {
    let mut bytes = [0; 4];
    memory.read(Part::Rings, at, &mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn flag<M: Shared>(memory: &mut M, overflowed: bool) -> Result<(), M::Failure> {
    let flags = load(memory, SQ_FLAGS)?;
    let next = if overflowed { flags | OVERFLOWED } else { flags & !OVERFLOWED };
    memory.write(Part::Rings, SQ_FLAGS, &next.to_le_bytes())
}
