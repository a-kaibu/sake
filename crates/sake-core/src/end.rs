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
