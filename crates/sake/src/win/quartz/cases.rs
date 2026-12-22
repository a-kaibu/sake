//! quartz の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// quartz の、扱わない使い方。
    QuartzCase, Quartz {
        NotGraph = "フィルタグラフでないポインタ",
        NullInterfaceOut = "照会の出力先か IID が NULL",
        UnmeasuredInterface = "フィルタグラフが答えるか測っていない IID",
    }
}
