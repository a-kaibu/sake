//! OS に依らない実行の障害。

use sake_mem::mem::MemoryBroken;

/// ランタイム内部の障害。ゲストの結果にしてはならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Broken {
    /// kome が、互換層の誤りを示す失敗を返した。
    Kernel(kome::Error),
    /// メモリの経路の障害。
    Memory(MemoryBroken),
    /// 互換層の状態が食い違っている。
    State(&'static str),
    /// プロセスが終わったのに資源が残っている。
    Leak,
    /// 実行器そのものの障害 (生成したコードや Wasm の実行器の誤り)。
    Executor(&'static str),
}

/// 実装している関数の、扱わない使い方の一つ。列挙は各 DLL が持ち、ここには DLL の一覧を置かない。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Case {
    list: &'static str,
    name: &'static str,
    text: &'static str,
}

impl Case {
    /// 列挙 `list` の列挙子 `name`。`text` はその使い方の説明。
    #[must_use]
    pub const fn new(list: &'static str, name: &'static str, text: &'static str) -> Self {
        Self { list, name, text }
    }
}

impl core::fmt::Debug for Case {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}::{}「{}」", self.list, self.name, self.text)
    }
}
