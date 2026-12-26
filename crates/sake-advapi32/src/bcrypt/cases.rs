//! bcrypt の関数が止める、扱わない使い方。

sake::cases! {
    /// bcrypt の、扱わない使い方。
    BcryptCase {
        UnmeasuredAlgorithm = "測っていないアルゴリズムか提供者の BCryptOpenAlgorithmProvider",
        UnreadableName = "読めないか長すぎる名前の BCryptOpenAlgorithmProvider (Windows で測っていない)",
        UnwritableHandle = "書けない出力先の BCryptOpenAlgorithmProvider (Windows で測っていない)",
        UnknownHandle = "開いていないハンドルの bcrypt の関数 (Windows はハンドルの指す先を読む)",
        UnmeasuredHashUse = "測っていない bcrypt のハッシュの使い方",
        HandlesExhausted = "ハンドルを渡し尽くした BCryptOpenAlgorithmProvider",
        UnwritableRandom = "書けない受け取り先の BCryptGenRandom (Windows で測っていない)",
        RandomFromPublicKeyProvider = "公開鍵の提供者の BCryptGenRandom (Windows で測っていない)",
        UnmeasuredImport = "測っていない使い方の BCryptImportKeyPair",
        UnmeasuredVerify = "測っていない使い方の BCryptVerifySignature",
        UnmeasuredGenerate = "測っていない使い方の BCryptGenerateKeyPair か BCryptFinalizeKeyPair",
        UnmeasuredSign = "測っていない使い方の BCryptSignHash",
        UnmeasuredExport = "測っていない使い方の BCryptExportKey",
        UnknownKey = "渡していないか壊した鍵の bcrypt の関数 (Windows はハンドルの指す先を読む)",
        KeysExhausted = "鍵のハンドルを渡し尽くした BCryptImportKeyPair",
    }
}
