//! msdmo の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// msdmo の、扱わない使い方。
    MsdmoCase, Msdmo {
        FormatNotAllocated = "CoTaskMemAlloc のブロックでない書式か型を放す",
    }
}
