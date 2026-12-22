//! imm32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// imm32 の、扱わない使い方。
    Imm32Case, Imm32 {
        FocusDetached = "入力文脈を外したウィンドウがフォーカスを持つスレッドの、IME の状態の変更",
        MissingWindow = "無いウィンドウ",
        OtherThreadsWindow = "他のスレッドのウィンドウ",
        NullStatusOutput = "NULL の出力への ImmGetConversionStatus",
        StatusWithoutIme = "IME の無い 1252 の Windows の IME の状態",
        UnknownContext = "既定の入力文脈の他の入力文脈 (ImmCreateContext は扱わない)",
        UnmeasuredNullWindow = "NULL のウィンドウに入力文脈を付ける",
        ContextsRunOut = "入力文脈の番号が尽きた",
    }
}
