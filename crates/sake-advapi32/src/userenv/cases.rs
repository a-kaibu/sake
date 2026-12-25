//! userenv の関数が止める、扱わない使い方。

sake::cases! {
    /// userenv の、扱わない使い方。
    UserenvCase {
        OtherToken = "自分のプロセスの、中身を読めるトークンでない GetUserProfileDirectoryW (Windows で測っていない)",
    }
}
