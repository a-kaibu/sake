//! 呼んだスレッドを待たせる頼み。

use kome::{Deadline, ObjectId, WaitMode, WaitOutcome};
use sake_save::Save;

use crate::step::Ask;

#[cfg(test)]
mod tests;

/// 待つ合図の並び。同じ合図は一度だけ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Signals {
    /// 無い (期限だけを待つ)。
    #[save(1)]
    None,
    /// 一つ。
    #[save(2)]
    One(#[save(1)] ObjectId),
    /// 二つ以上。
    #[save(3)]
    Many(#[save(1)] Vec<ObjectId>),
}

impl Signals {
    /// 並び。
    #[must_use]
    pub const fn as_slice(&self) -> &[ObjectId] {
        match self {
            Self::None => &[],
            Self::One(signal) => core::slice::from_ref(signal),
            Self::Many(signals) => signals.as_slice(),
        }
    }
}

/// 呼んだスレッドを、合図か期限まで待たせる。
///
/// 警告可能な待ちは、積まれた非同期の手続きを先に全て呼び、合図を取らずに [`Woken::Alerted`] で解ける。待つ間に積まれたときも同じ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wait {
    /// 待つ合図。
    pub signals: Signals,
    /// どれかか、全てか。
    pub mode: WaitMode,
    /// 期限。
    pub deadline: Deadline,
    /// 積まれた手続きを受けるか。
    pub alertable: bool,
}

/// 待ちの解け方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Woken {
    /// 並びの `0` 番目の合図を取った。
    Signaled(u32),
    /// 全ての合図を取った。
    All,
    /// 期限が来た。
    TimedOut,
    /// 積まれた手続きを全て呼んだ。合図は取っていない。
    Alerted,
    /// 待ちを始める資源が無い。
    Refused,
}

impl Ask for Wait {
    type Reply = Woken;
}

impl From<WaitOutcome> for Woken {
    fn from(outcome: WaitOutcome) -> Self {
        match outcome {
            WaitOutcome::Signaled { index } => Self::Signaled(index),
            WaitOutcome::AllSignaled => Self::All,
            WaitOutcome::TimedOut => Self::TimedOut,
            WaitOutcome::Interrupted => Self::Alerted,
        }
    }
}
