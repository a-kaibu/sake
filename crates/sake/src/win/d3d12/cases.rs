//! d3d12 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3d12 の、扱わない使い方。
    D3d12Case, D3d12 {
        ExperimentalConfiguration = "実験の機能の設定の値",
        FeaturesWithDevice = "装置がある間の実験の機能の切り替え",
        GivenAdapter = "NULL でないアダプター",
        NotDirect3dObject = "Direct3D 12 のオブジェクトでないポインタ",
        NullInterfaceOut = "装置の他のオブジェクトへの照会の、NULL の出力先",
        ParametersOutside = "パラメーターの頭の並びが部分の外にある根の署名 (Windows は部分の外を読んで止まる)",
        UnreadableContainer = "読めない根の署名の入れ物",
        UnreadableDescription = "読めない根の署名の記述",
    }
}
