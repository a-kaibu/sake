//! 偽のホストの振る舞いの選び方。

use super::*;

/// 取消の要求への応じ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CancelPolicy {
    /// 終端していなければ、取り消されたものとして直ちに終端する。
    Honor,
    /// 要求を無視し、元の結果のまま終端する (取消より完了が先に決まっていた場合)。
    Ignore,
}

/// 要求の終端の時刻を、ホストが前もって答えるか ([`Transfers::next_ready`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// 終端の時刻を答える ([`Ready::At`])。
    Announced,
    /// 終端するまで時刻を答えない ([`Ready::Pending`]、非同期の読み出しの実ホスト)。終端は
    /// [`Transfers::await_ready`] で待つ。
    Unannounced,
}

/// 記憶域の振る舞い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Behavior {
    /// 要求から終端までの時間。
    pub latency: Duration,
    /// 終端の時刻を前もって答えるか。
    pub timing: Timing,
    /// 一度の転送 (読み出しと書き込み) で運ぶ最大のバイト数。
    pub chunk: Option<u32>,
    /// 転送の代わりに返す失敗。
    pub fail: Option<StorageError>,
    /// 取消の要求への応じ方。
    pub cancel: CancelPolicy,
    /// 終端を二度通知するか。
    pub duplicate: bool,
    /// ゲストの命令一つにつき進める時刻。
    pub step_cost: Duration,
    /// この数の命令を実行した後は、実行を受け付けない ([`Control::halted`])。
    pub halt_after: Option<u64>,
    /// 時刻 0 の壁時計。壁時計は時刻と同じだけ進む。
    pub wall: WallClock,
}

impl Default for Behavior {
    fn default() -> Behavior {
        Behavior {
            latency: Duration::from_nanos(0),
            timing: Timing::Announced,
            chunk: None,
            fail: None,
            cancel: CancelPolicy::Honor,
            duplicate: false,
            step_cost: Duration::from_nanos(0),
            halt_after: None,
            wall: Behavior::WALL,
        }
    }
}

impl Behavior {
    /// 既定の時刻 0 の壁時計: 2026 年 1 月 1 日 0 時 (UTC)、日本の標準時。
    pub const WALL: WallClock = WallClock::FIXED;
}
