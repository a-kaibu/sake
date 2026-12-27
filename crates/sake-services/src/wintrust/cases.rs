//! wintrust の関数が止める、扱わない使い方。

sake::cases! {
    /// wintrust の、扱わない使い方。
    WintrustCase {
        UnreadAction = "WINTRUST_ACTION_GENERIC_VERIFY_V2 でない WinVerifyTrust",
        UnreadData = "画面なし・失効を調べないファイルの検証でない WINTRUST_DATA",
        UnreadablePointer = "読めない番地",
        UnwritableOut = "書けない出力",
        UnopenableFile = "読めないファイルの WinVerifyTrust",
        UnreadSignature = "戻り値を測っていない形の署名",
        UnknownState = "渡していない状態のハンドル",
        HeapExhausted = "状態のハンドルのヒープが取れない",
    }
}
