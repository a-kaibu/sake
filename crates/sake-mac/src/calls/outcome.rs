//! 一回のシステムコールの結果。

use super::Spawned;

/// システムコールを処理した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 答えを書いて続ける。
    Continue,
    /// ハンドラから戻る (`sigreturn`)。
    Sigreturn,
    /// プロセスが終わる。値は終了コード。
    Exit(u8),
    /// 標準入力に何も届いていない。何も変えていないので、届いてから同じ呼び出しを行う。
    Wait,
    /// スレッドを作って続ける。
    Spawn(Spawned),
    /// 待つスレッドが終わっていない。何も変えていないので、後で同じ呼び出しを行う。
    Blocked,
    /// 期限 (起動からのナノ秒) まで待つ。何も変えていないので、後で同じ呼び出しを行う。
    Sleeping(u64),
    /// 今のスレッドが終わる。
    Over,
    /// 他のスレッドに譲ってから続ける。
    Yield,
}
