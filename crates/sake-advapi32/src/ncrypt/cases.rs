//! ncrypt の関数が止める、扱わない使い方。

sake::cases! {
    /// ncrypt の、扱わない使い方。
    NcryptCase {
        UnreadableName = "読めないか長すぎる名前 (Windows で測っていない)",
        UnwritableOutput = "書けない出力先 (Windows で測っていない)",
        UnknownHandle = "渡していないか閉じた提供者のハンドル (Windows はハンドルの指す先を読む)",
        HandlesExhausted = "ハンドルを渡し尽くした NCryptOpenStorageProvider",
        HeapExhausted = "尽きたプロセスのヒープ",
        UnknownBuffer = "NCryptEnumAlgorithms の渡した並びでない番地の NCryptFreeBuffer (Windows で測っていない)",
    }
}
