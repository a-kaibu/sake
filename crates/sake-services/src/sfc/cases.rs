//! sfc の関数が止める、扱わない使い方。

sake::cases! {
    /// sfc の、扱わない使い方。
    SfcCase {
        InvalidProtectedName = "誤りのある名前の SfcIsFileProtected",
        RemoteServer = "NULL でない RPC のハンドル",
        UnmeasuredSystemFile = "保護の有無を測っていない C:\\Windows の下のファイル",
    }
}
