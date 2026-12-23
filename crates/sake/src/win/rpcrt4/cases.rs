//! rpcrt4 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// rpcrt4 の、扱わない使い方。
    Rpcrt4Case, Rpcrt4 {
        HeapExhausted = "文字列のブロックが取れないとき",
        NullUuid = "NULL の UUID の文字列",
        TextNotAllocated = "rpcrt4 の割り当てたブロックでない文字列を放す",
    }
}
