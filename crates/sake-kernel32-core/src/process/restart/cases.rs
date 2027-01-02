//! 再起動の登録の扱わない使い方。

sake_core::cases! {
    /// 再起動の登録の扱わない使い方。
    RestartCase {
        CommandTooLong = "RESTART_MAX_CMD_LINE より長い再起動のコマンド行",
        OtherProcess = "自分の疑似ハンドルでないプロセスの再起動の登録",
    }
}
