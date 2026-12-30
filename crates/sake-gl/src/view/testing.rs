//! 処理の関数の試験の、呼ぶ側: 一つの文脈と、番地の表にしたゲストのメモリ。

use kome::{InstanceId, ProcessId};
use sake_geom::Size;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::guest::Guest;

use std::num::NonZeroU32;

use super::View;
use crate::context::Context;
use crate::format::Number;
use crate::shared::Shared;

/// 一つの文脈と、0x100 から 0x4ff のゲストのメモリ。
pub(crate) struct Host {
    pub context: Context,
    shared: Shared,
    pub memory: BTreeMap<u32, u8>,
}

impl Host {
    pub(crate) fn new() -> Host {
        let context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        Host { context, shared: Shared::default(), memory: (0x100..0x500).map(|at| (at, 0)).collect() }
    }

    pub(crate) fn view(&mut self) -> View<'_> {
        View { current: Some((&mut self.context, &mut self.shared)), guest: Guest::new(&mut self.memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
    }

    /// 番地 `at` から `bytes` を置く。
    pub(crate) fn place(&mut self, at: Va, bytes: &[u8]) {
        self.memory.extend((at.get()..).zip(bytes.iter().copied()));
    }

    /// 番地 `at` からの `len` バイト。
    pub(crate) fn bytes(&self, at: Va, len: usize) -> Vec<u8> {
        (at.get()..).take(len).map(|at| self.memory.get(&at).copied().unwrap()).collect()
    }

    /// 番地 `at` の語。
    pub(crate) fn word(&self, at: Va) -> u32 {
        u32::from_le_bytes(self.bytes(at, 4).try_into().unwrap())
    }
}
