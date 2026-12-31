//! 性質の試験の模型が使う、プロセスを一つだけ持つメモリとヒープ。

#[cfg(test)]
mod tests;

use sake_ordered::BTreeMap;

use super::{Blocks, Dated};
use crate::error::WinError;
use crate::guest::{Guest, ProcessId, Va, sole_process};
use crate::step::Halt;

/// ヒープの先頭。
const HEAP: u32 = 0x1000;
/// 読み書きできる範囲の終わり。
const END: u32 = 0x8000;
/// ブロックの後ろを空ける幅。
const GAP: u32 = 16;

/// 一つのプロセスのメモリとヒープ。
#[derive(Clone, Debug)]
pub struct SoleHeap {
    /// 番地ごとのバイト。
    pub memory: BTreeMap<u32, u8>,
    /// 取って放していないブロックの大きさ。
    pub blocks: BTreeMap<u32, u32>,
    next: u32,
    /// 書かれた最後のエラー。
    pub error: Option<WinError>,
}

impl Default for SoleHeap {
    fn default() -> Self {
        Self::new()
    }
}

impl SoleHeap {
    /// 0x10 から 0x8000 までを読み書きできて、ブロックの無いもの。
    #[must_use]
    pub fn new() -> Self {
        SoleHeap { memory: (GAP..END).map(|at| (at, 0xCC)).collect(), blocks: BTreeMap::default(), next: HEAP, error: None }
    }

    /// 処理の関数へ貸すメモリ。
    pub fn guest(&mut self) -> Guest<'_> {
        Guest::sole(&mut self.memory)
    }

    /// `at` からの `len` バイト。読めない番地があれば、その前まで。
    #[must_use]
    pub fn read(&self, at: Va, len: u32) -> Vec<u8> {
        (0..len).map_while(|offset| self.memory.get(&at.get().wrapping_add(offset)).copied()).collect()
    }
}

crate::forward_memory!(SoleHeap, memory);

impl Blocks for SoleHeap {
    fn process(&self) -> ProcessId {
        sole_process()
    }

    fn take(&mut self, size: u32, zeroed: bool) -> Result<Option<u32>, Halt> {
        let start = self.next;
        let Some(end) = start.checked_add(size) else { return Ok(None) };
        let Some(next) = end.checked_add(GAP) else { return Ok(None) };
        if next > END {
            return Ok(None);
        }
        self.next = next;
        self.blocks.insert(start, size);
        if zeroed {
            for at in start..end {
                self.memory.insert(at, 0);
            }
        }
        Ok(Some(start))
    }

    fn give(&mut self, start: u32) -> Result<bool, Halt> {
        Ok(self.blocks.remove(&start).is_some())
    }

    fn size(&mut self, start: u32) -> Result<Option<u32>, Halt> {
        Ok(self.blocks.get(&start).copied())
    }

    fn keep_error(&mut self, error: WinError) -> Result<(), Halt> {
        self.error = Some(error);
        Ok(())
    }
}

impl Dated for SoleHeap {
    fn this_year(&mut self) -> u32 {
        2026
    }
}
