//! gdiplus の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// gdiplus の、扱わない使い方。
    GdiplusCase, Gdiplus {
        DebugCallback = "DebugEventCallback を渡した起動",
        OwnThread = "裏のスレッドを作らせず、呼び元に回させる起動",
        UnmeasuredVersion = "起動できない版に、呼び戻しか裏のスレッドの抑えを付けた起動",
        NotRunning = "起動していないときの終了",
        WatchedThreads = "裏のスレッドの始まりを知らせる DLL か TLS の関数があるプロセスの起動",
        NullToken = "NULL の印の出力先への起動",
        UnknownToken = "起動で渡していないか、もう終えた印の終了",
        TokensRunOut = "印の番号が尽きた",
        UnknownMatrix = "渡していないか、もう消した行列のポインタ",
        MatricesRunOut = "行列のポインタの番号が尽きた",
        ManyPoints = "写しを確保できるかが空きで決まるほど多い INT の点の変換",
    }
}
