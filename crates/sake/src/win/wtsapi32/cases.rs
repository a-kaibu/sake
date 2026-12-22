//! wtsapi32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// wtsapi32 の、扱わない使い方。
    Wtsapi32Case, Wtsapi32 {
        OtherThreadsWindow = "他のスレッドのウィンドウ",
        RegisteredAfterMixedRemoval = "両方の種類を登録してから一つ外したウィンドウの登録",
        RegistrationsRunOut = "登録の数が 32 ビットを超える",
    }
}
