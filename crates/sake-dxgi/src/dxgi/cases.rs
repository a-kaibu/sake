//! dxgi の関数が止める、扱わない使い方。

sake::cases! {
    /// dxgi の、扱わない使い方。
    DxgiCase {
        BadPointer = "読み書きできない番地",
        ChainBufferBound = "裏の面を見る見え方の残る鎖の最後の Release",
        NotAdapter = "アダプタでないオブジェクト",
        NotDevice = "装置でないオブジェクト",
        NotObject = "DXGI と Direct3D 11 のオブジェクトでないポインタ",
    }
}
