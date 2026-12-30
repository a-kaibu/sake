//! 走りの様子と、終わり方。

use super::*;

/// 入出力の列の上限 (背圧)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flow {
    /// 積める入力の数。
    pub inputs: NonZeroUsize,
    /// 取り出されるまで持つ出力の数。
    pub outputs: NonZeroUsize,
}

impl Default for Flow {
    fn default() -> Flow {
        Flow { inputs: NonZeroUsize::MIN.saturating_add(255), outputs: NonZeroUsize::MIN.saturating_add(63) }
    }
}

/// 入力を受け取れなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 積んだ入力が [`Flow::inputs`] に達している。実行を進めてから渡し直す。
    Full,
    /// 前に渡した入力より早い時刻 (入力は届く時刻の順に渡す)。
    Backwards {
        /// 前に渡した入力の時刻。
        last: Instant,
    },
}

/// 実行の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// 実行した命令の数。
    pub steps: u64,
    /// 仮想時刻。
    pub time: Instant,
    /// 積んだまま、まだゲストへ渡していない入力の数。
    pub inputs: usize,
    /// 取り出されるのを待つ出力の数。
    pub outputs: usize,
    /// ホストへ出している記憶域の要求の数。
    pub requests: usize,
}

/// 終わった実行: 結果、取り出されなかった出力、返すホスト。
#[derive(Debug)]
pub struct Ended<H> {
    /// 結果。
    pub outcome: Outcome,
    /// 取り出されなかった出力 (出た順)。
    pub outputs: Vec<Output>,
    /// ホスト。
    pub host: H,
}

impl<H> From<Stopped<H>> for Ended<H> {
    fn from(stopped: Stopped<H>) -> Ended<H> {
        Ended { outcome: stopped.outcome, outputs: stopped.outputs, host: stopped.host }
    }
}

/// 起動の結果。
#[derive(Debug)]
pub enum Started<H: Host + 'static, X: Executor, L: Leaves> {
    /// 動いている。
    Running(Session<H, X, L>),
    /// 起動の途中で終わった (壊れた実行ファイル、扱わない import など)。
    Ended(Ended<H>),
}

/// 区切った実行の結果。
#[derive(Debug)]
pub enum Advanced<H: Host + 'static, X: Executor, L: Leaves> {
    /// まだ終わっていない。
    Paused(Session<H, X, L>, Pause),
    /// 終わった。
    Ended(Ended<H>),
}

/// [`Session::stdin`] の結果。
#[derive(Debug)]
pub enum Fed<H: Host + 'static, X: Executor, L: Leaves> {
    /// 実行は続く。[`Written::Unread`] なら、ゲストは読む端を全て閉じたか、標準入力は後から書くものでない。
    Running(Session<H, X, L>, Written),
    /// 書いたことで起こす途中で終わった。
    Ended(Ended<H>),
}
