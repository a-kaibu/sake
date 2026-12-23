//! combase の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// combase の、扱わない使い方。
    CombaseCase, Combase {
        BadKindOnInitializedThread = "初期化してあるスレッドへの、一本でも複数でもない種類",
    }
}
