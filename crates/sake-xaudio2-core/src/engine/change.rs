//! 声の設定の変更と、操作の組が確定するまでの待ち。

use sake_save::Save;
use crate::units::Ratio;
use crate::voice::{Filter, VoiceId};
use super::*;

/// 声への一つの変更。
#[derive(Clone, Debug, PartialEq, Save)]
pub enum Change {
    /// 音量を頼んで作り直した、送り先への音量 (SetVolume、SetChannelVolumes)。
    Blend {
        /// 送り先。
        to: VoiceId,
        /// 音量。
        gains: Vec<f32>,
    },
    /// 行列を頼んで作り直した、送り先への音量 (SetOutputMatrix)。
    Matrix {
        /// 送り先。
        to: VoiceId,
        /// 音量。
        gains: Vec<f32>,
    },
    /// 送りが替わって、効く所の無くなった変更。
    Unlinked,
    /// SetFilterParameters。
    Filter(Filter),
    /// SetOutputFilterParameters。
    SendFilter {
        /// 送り先。
        to: VoiceId,
        /// フィルタ。
        filter: Filter,
    },
    /// SetFrequencyRatio。
    Ratio(Ratio),
    /// Start。
    Start,
    /// Stop。
    Stop,
    /// ExitLoop。
    ExitLoop,
    /// FlushSourceBuffers。
    Flush,
    /// Discontinuity。
    Discontinuity,
    /// 他のスレッドの足したバッファを使えるようにする。
    Join,
    /// EnableEffect と DisableEffect。
    EffectSwitch {
        /// 効果の番号。
        at: u32,
        /// 掛けるか。
        on: bool,
    },
    /// SetEffectParameters。
    EffectParameters {
        /// 効果の番号。
        at: u32,
        /// パラメータ。
        bytes: Vec<u8>,
    },
}

impl Change {
    /// 送りが替わった: 送りへの変更は、効く所が無くなる。
    pub(super) fn unlink(&mut self) {
        if matches!(self, Change::Blend { .. } | Change::Matrix { .. } | Change::SendFilter { .. }) {
            *self = Change::Unlinked;
        }
    }

    /// 鳴らすスレッドの知らせの中で頼んでも、次の拍の始めまで待つ変更か。
    pub(super) const fn waits(&self) -> bool {
        match self {
            Change::Blend { .. } | Change::Start | Change::Stop | Change::Flush | Change::Discontinuity | Change::Join => true,
            Change::Matrix { .. } | Change::Unlinked | Change::Filter(_) | Change::SendFilter { .. } | Change::Ratio(_) | Change::ExitLoop | Change::EffectSwitch { .. } | Change::EffectParameters { .. } => false,
        }
    }
}

/// CommitChanges を待つ変更。
#[derive(Clone, Debug, PartialEq, Save)]
pub(super) struct Deferred {
    /// 操作の組。
    pub(super) set: OperationSet,
    /// 声。
    pub(super) voice: VoiceId,
    /// 変更。
    pub(super) change: Change,
}

/// 次の拍の始めに行う変更。
#[derive(Clone, Debug, PartialEq, Save)]
pub(crate) struct Order {
    /// 声。
    pub(crate) voice: VoiceId,
    /// 変更。
    pub(crate) change: Change,
}
