//! 処理の関数の試験で共に使う道具。

use kome::{AddrWidth, InstanceId, Kernel, Limits, PageSize, ProcessId};
use sake_ordered::BTreeMap;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::{Guest, Va};

use crate::view::Texts;

/// ゲストのメモリを読み書きする 32 ビットのプロセス。
pub(crate) fn process() -> ProcessId {
    let (mut kernel, _) = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap();
    kernel.create_process(AddrWidth::Bits32, PageSize::new(4096).unwrap()).unwrap().0
}

/// 番地 `at` に `bytes` を置いたメモリに足す。
pub(crate) fn place(memory: &mut BTreeMap<u32, u8>, at: Va, bytes: &[u8]) {
    memory.extend((at.get()..).zip(bytes.iter().copied()));
}

/// 欧文のコードページの、文字列を読む処理の借りるもの。
pub(crate) fn texts(memory: &mut BTreeMap<u32, u8>) -> Texts<'_> {
    Texts { guest: Guest::new(memory, process()), code_page: CodePage::Western }
}
