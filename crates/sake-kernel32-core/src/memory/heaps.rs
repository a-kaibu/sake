//! プロセスのヒープと `HeapCreate` のヒープ。
//!
//! ブロックの覚えはホストに置き、ゲストのメモリには中身だけを置く。領域は 1 MiB ずつ (それより大きい要求は
//! その大きさで) 取り、ブロックは 8 バイト (x64 のプログラムは 16 バイト) の境に揃える (Windows 実機のヒープと
//! 同じ揃え。guest/heap.golden・guest/x64locks.golden)。FreeType の Windows の ftsystem.c は、プロセスの
//! ヒープに確保・伸縮・解放を頼む。
//!
//! `HeapCreate` のヒープは、64 KiB の境の区画の先頭をハンドルにし (guest/heapcreate.golden の create.low)、
//! 先頭のページはヒープの見出しとしてブロックに使わない。区画は予約し、確定するのは初めの大きさ (ページに
//! 切り上げ、少なくとも 1 ページ) だけ。区画の長さは、伸びるヒープ (最大の大きさが 0) なら初めの大きさを
//! 64 KiB に切り上げて 64 KiB 足した長さ、伸びないヒープなら最大の大きさ (と初めの大きさの大きい方)。空いた
//! 範囲が足りなければ、確定した範囲の後ろに「容量 + 見出し」をページに切り上げた分を確定して足す
//! (Windows 実機の区画の確定と予約の長さ: guest/heapcommit.golden)。予約の残りでも足りなければ、伸びる
//! ヒープはプロセスのヒープと同じく領域を足し、伸びないヒープは NULL と `ERROR_NOT_ENOUGH_MEMORY`
//! (fixed.over)。`HeapDestroy` は全ての領域を返す。

use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::Memory;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::heap::{Align, Block, Heap};
use super::space::{Mapper, Space};
use crate::cases::Kernel32Case;

pub mod arena;
pub mod calls;
pub mod entry;
pub mod global;
pub mod information;
pub mod walk;

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;

/// `GetProcessHeap` のハンドル。
pub const PROCESS_HEAP: u32 = 0x0001_0000;
/// `HEAP_NO_SERIALIZE`。
pub const HEAP_NO_SERIALIZE: u32 = 0x0000_0001;
/// `HEAP_ZERO_MEMORY`。
pub const HEAP_ZERO_MEMORY: u32 = 0x0000_0008;

/// ブロックの境。
#[must_use]
pub const fn align(word: Word) -> Align {
    match word {
        Word::Narrow => Align::Eight,
        Word::Wide => Align::Sixteen,
    }
}

/// 覚えと照らして食い違った (内部の障害)。
pub(crate) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// `HeapCreate` のヒープの区画の、確定した終わりと予約の終わり。
#[derive(Debug, Clone, Copy, Save)]
pub struct Reserved {
    /// 確定した範囲の終わり。
    pub committed: u32,
    /// 予約した範囲の終わり。
    pub end: u32,
}

/// 低断片化ヒープ (HeapCompatibilityInformation の値)。
pub const LOW_FRAGMENTATION: u32 = 2;

/// `HeapCreate` のヒープ。
#[derive(Debug, Save)]
pub struct Made {
    /// ブロックの覚え。
    pub heap: Heap,
    /// 取った領域の先頭。
    pub regions: Vec<u32>,
    /// 最大の大きさが無い。
    pub growable: bool,
    /// `HEAP_GENERATE_EXCEPTIONS`。
    pub raises: bool,
    /// はじめの区画。
    pub reserved: Reserved,
    /// `HEAP_NO_SERIALIZE`。
    pub unserialized: bool,
    /// 低断片化ヒープにした (`HeapSetInformation`)。
    pub low_fragmentation: bool,
}

/// プロセスの全てのヒープ。
#[derive(Debug, Default, Save)]
pub struct Heaps {
    /// プロセスのヒープ。
    pub process: Heap,
    /// ハンドルごとの、作ったヒープ。
    pub made: BTreeMap<u32, Made>,
}

/// ハンドルと旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    /// `hHeap`。
    pub heap: u32,
    /// `dwFlags`。
    pub flags: u32,
}

/// ヒープの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// プロセスのヒープ。
    Process,
    /// 作ったヒープ。
    Made(u32),
}

impl Heaps {
    /// 呼び出しのハンドルと旗が指すヒープ。
    ///
    /// # Errors
    /// 測っていない旗か、ヒープでないハンドルは [`Halt::Refused`]。
    pub fn which(&self, Target { heap: handle, flags }: Target) -> Result<Which, Halt> {
        if flags & !(HEAP_NO_SERIALIZE | HEAP_ZERO_MEMORY) != 0 {
            return Err(Halt::Refused(Kernel32Case::OtherHeapFlags.into()));
        }
        if handle == PROCESS_HEAP {
            return Ok(Which::Process);
        }
        if self.made.contains_key(&handle) {
            return Ok(Which::Made(handle));
        }
        Err(Halt::Refused(Kernel32Case::NotProcessOrCreatedHeap.into()))
    }

    /// 呼び出しの指すヒープを低断片化にする (プロセスのヒープは始めから低断片化)。できないヒープは偽。
    ///
    /// # 契約
    /// - 拒む: [`Heaps::which`] の拒むもの
    /// - 後: 大きくできて直列化するヒープは [`Heaps::compatibility`] が [`LOW_FRAGMENTATION`] になり真。固定の大きさか `HEAP_NO_SERIALIZE` のヒープは何も変えず偽 @test(each_kind_answers_as_measured)
    ///
    /// # Errors
    /// 上の拒むもの。
    pub fn fragment(&mut self, target: Target) -> Result<bool, Halt> {
        let Which::Made(handle) = self.which(target)? else { return Ok(true) };
        let made = self.made.get_mut(&handle).ok_or(broken("作ったヒープでない"))?;
        let able = made.growable && !made.unserialized;
        made.low_fragmentation |= able;
        Ok(able)
    }

    /// HeapCompatibilityInformation の値。
    ///
    /// # 契約
    /// - 拒む: [`Heaps::which`] の拒むもの
    /// - 後: プロセスのヒープと低断片化にしたヒープは [`LOW_FRAGMENTATION`]、他は 0 @test(each_kind_answers_as_measured) @test(sake::guests miscq::the_default_host_matches_windows)
    ///
    /// # Errors
    /// 上の拒むもの。
    pub fn compatibility(&self, target: Target) -> Result<u32, Halt> {
        let low = match self.which(target)? {
            Which::Process => true,
            Which::Made(handle) => self.made.get(&handle).ok_or(broken("作ったヒープでない"))?.low_fragmentation,
        };
        Ok(if low { LOW_FRAGMENTATION } else { 0 })
    }

    /// ヒープのブロックの覚え。
    #[must_use]
    pub fn heap(&self, which: Which) -> Option<&Heap> {
        match which {
            Which::Process => Some(&self.process),
            Which::Made(handle) => self.made.get(&handle).map(|made| &made.heap),
        }
    }

    fn heap_mut(&mut self, which: Which) -> Result<&mut Heap, Halt> {
        match which {
            Which::Process => Ok(&mut self.process),
            Which::Made(handle) => self.made.get_mut(&handle).map(|made| &mut made.heap).ok_or(broken("作ったヒープでない")),
        }
    }

    /// `start` のブロックに頼まれた大きさ。
    #[must_use]
    pub fn size(&self, which: Which, start: u32) -> Option<u32> {
        self.heap(which)?.block(start).map(Block::size)
    }
}

/// 一つのプロセスの、マッピングの口とメモリ。
pub trait Process: Mapper + Memory {}

impl<T: Mapper + Memory> Process for T {}

/// ヒープと仮想メモリの覚えと、プロセスの口を借りた一手。
pub struct Arena<'a> {
    /// ヒープの覚え。
    pub heaps: &'a mut Heaps,
    /// 仮想メモリの覚え。
    pub space: &'a mut Space,
    /// プロセスの口。
    pub process: &'a mut dyn Process,
    /// プロセス。
    pub id: kome::ProcessId,
    /// ゲストの幅。
    pub word: Word,
}
