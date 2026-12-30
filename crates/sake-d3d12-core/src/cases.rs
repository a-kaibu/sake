//! d3d12 の関数が止める、扱わない使い方。

sake_core::cases! {
    /// d3d12 の、扱わない使い方。
    D3d12Case {
        AdapterAnswer = "DXCore のアダプターか、同じ照会に違う答えを返すアダプター",
        NotDirect3dObject = "Direct3D 12 のオブジェクトでないポインタ",
        ParametersOutside = "パラメーターの頭の並びが部分の外にある根の署名 (Windows は部分の外を読んで止まる)",
        UnreadableContainer = "読めない根の署名の入れ物",
        UnreadableDescription = "読めない根の署名の記述",
    }
}
