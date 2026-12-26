//! 区切った実行の長さと待ち方、区切りが終わらずに返った理由。実行統括 ([`crate::run`]) が決め、
//! 区切って進める前段 ([`crate::session::Session`]) が受け取る (実行統括は前段を知らない)。

use kome::Instant;

/// 区切った実行の長さと、待ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slice {
    /// この区切りで実行する命令の数。この数に達した後の、最初の実行権の切れ目で返す (実行権の
    /// 途中では切らないので、一度に貸す命令の数 [`kome::Limits`] の quantum だけ超えうる)。
    /// 0 なら命令を実行せずに返す。
    pub steps: u64,
    /// 実行できるスレッドが無いときの待ち方。
    pub wait: Wait,
}

/// 実行できるスレッドが無いときの待ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// ホストの時計で次の出来事まで待つ ([`crate::host::Clock::sleep_until`])。待つ出来事が
    /// 無ければ、実行は [`crate::end::End::Hung`] で終わる。
    Sleep,
    /// 待たずに [`Pause::Idle`] で返す。待つ出来事が無くても終わらない (後から入力を渡せる)。
    Return,
}

/// 区切った実行が、終わらずに返った理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pause {
    /// [`Slice::steps`] の命令を実行した。
    Budget,
    /// 取り出されていない出力が [`crate::session::Flow::outputs`] だけ溜まった。取り出すまで実行は進まない。
    Backlog,
    /// 実行できるスレッドが無い ([`Wait::Return`])。次の出来事の時刻 (分からなければ `None`) か、
    /// 終端の時刻の分からない要求の終端 ([`Requests::Unannounced`]) の早い方で進め直す。
    Idle {
        /// 次の出来事の時刻。
        until: Option<Instant>,
        /// 終端の時刻の分からない要求があるか (あれば [`crate::host::Storage::await_ready`] で待てる)。
        host: Requests,
    },
}

/// 実行が止まって待つときの、ホストの要求の様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requests {
    /// 終端の時刻の分からない要求は無い (待つ出来事は時刻か入力だけ)。
    Settled,
    /// 終端の時刻の分からない要求がある。終端すれば実行を進め直せる。
    Unannounced,
}

/// 後から書く標準入力 ([`crate::run::Stdin::Fed`]) への操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed<'a> {
    /// 書く。
    Bytes(&'a [u8]),
    /// 書く側を閉じる (ゲストは残りを読むと終わりになる)。
    Close,
}
