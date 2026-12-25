//! bcrypt の関数が止める、扱わない使い方。

sake::cases! {
    /// bcrypt の、扱わない使い方。
    BcryptCase {
        UnmeasuredAlgorithm = "測っていないアルゴリズムか提供者の BCryptOpenAlgorithmProvider",
        UnreadableName = "読めないか長すぎる名前の BCryptOpenAlgorithmProvider (Windows で測っていない)",
        UnwritableHandle = "書けない出力先の BCryptOpenAlgorithmProvider (Windows で測っていない)",
        UnknownHandle = "開いていないハンドルの bcrypt の関数 (Windows はハンドルの指す先を読む)",
        HandlesExhausted = "ハンドルを渡し尽くした BCryptOpenAlgorithmProvider",
        UnwritableRandom = "書けない受け取り先の BCryptGenRandom (Windows で測っていない)",
    }
}
