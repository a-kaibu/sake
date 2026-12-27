//! ncrypt の関数が止める、扱わない使い方。

sake::cases! {
    /// ncrypt の、扱わない使い方。
    NcryptCase {
        UnreadableName = "読めないか長すぎる名前 (Windows で測っていない)",
        UnwritableOutput = "書けない出力先 (Windows で測っていない)",
        UnknownHandle = "渡していないか閉じた提供者のハンドル (Windows はハンドルの指す先を読む)",
        UnmeasuredOpen = "測っていない使い方の NCryptOpenKey",
        UnknownWalk = "渡していない状態の番地の NCryptEnumKeys (Windows は指す先を読む)",
        UnmeasuredCreate = "測っていない使い方の NCryptCreatePersistedKey か NCryptFinalizeKey",
        UnmeasuredImport = "測っていない使い方の NCryptImportKey",
        UnmeasuredExport = "測っていない使い方の NCryptExportKey",
        UnmeasuredSign = "測っていない使い方の NCryptSignHash",
        UnmeasuredCrypt = "測っていない使い方の NCryptEncrypt か NCryptDecrypt",
        UnmeasuredAgreement = "測っていない使い方の NCryptSecretAgreement",
        UnmeasuredDerive = "測っていない使い方の NCryptDeriveKey",
        UnmeasuredVerify = "測っていない使い方の NCryptVerifySignature",
        UnmeasuredProperty = "測っていない使い方の NCryptGetProperty か NCryptSetProperty",
        HandlesExhausted = "ハンドルを渡し尽くした NCryptOpenStorageProvider",
        HeapExhausted = "尽きたプロセスのヒープ",
        UnknownBuffer = "NCryptEnumAlgorithms の渡した並びでない番地の NCryptFreeBuffer (Windows で測っていない)",
    }
}
