//! dxgi の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dxgi の、扱わない使い方。
    DxgiCase, Dxgi {
        BadPointer = "読み書きできない番地",
        FactoryParent = "工場の GetParent",
        LaterInterface = "Windows 10 以後に足されたインターフェイスの照会",
        NotAdapter = "アダプタでないオブジェクト",
        NotDevice = "装置でないオブジェクト",
        NotObject = "DXGI と Direct3D 11 のオブジェクトでないポインタ",
        NullPrivateData = "大きさのある NULL のデータ",
    }
}
