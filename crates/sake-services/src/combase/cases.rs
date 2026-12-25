//! combase の関数が止める、扱わない使い方。

sake::cases! {
    /// combase の、扱わない使い方。
    CombaseCase {
        BadKindOnInitializedThread = "初期化してあるスレッドへの、一本でも複数でもない種類",
    }
}
