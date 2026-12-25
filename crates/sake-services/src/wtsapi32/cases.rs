//! wtsapi32 の関数が止める、扱わない使い方。

sake::cases! {
    /// wtsapi32 の、扱わない使い方。
    Wtsapi32Case {
        OtherThreadsWindow = "他のスレッドのウィンドウ",
        RegisteredAfterMixedRemoval = "両方の種類を登録してから一つ外したウィンドウの登録",
        RegistrationsRunOut = "登録の数が 32 ビットを超える",
    }
}
