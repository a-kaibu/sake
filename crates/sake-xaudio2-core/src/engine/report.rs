//! エンジンが問い合わせに返す値と、送り先の指定。

use crate::effects::Opened;
use crate::units::{Frames, Rate};
use crate::voice::{SendFiltering, VoiceId};
use super::*;

/// 拍の間にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Idle {
    /// 拍を始めたか、眠りから覚めた。
    Ready,
    /// この時刻まで待つ。
    Until(Time),
    /// 起こされるまで眠る。
    Sleep,
}

/// 送り先の列を受けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendsError {
    /// XAUDIO2_E_INVALID_CALL で断る。
    Refused,
    /// このエンジンの声ではない番地を指している。
    NotVoice,
}

/// 送る側の声。
#[derive(Clone, Copy, Debug)]
pub struct Sender {
    /// 混ぜる声なら、その段。
    pub stage: Option<u32>,
    /// チャンネルの数。
    pub channels: crate::units::Channels,
    /// 話者の配置がチャンネルの数の既定の配置か。
    pub speakers: crate::format::Speakers,
    /// 送り先と同じでなければならない周波数 (XAUDIO2_VOICE_NOSRC の声)。
    pub fixed: Option<Rate>,
}

/// アプリの頼んだ一つの送り。
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// 送り先。
    pub to: VoiceId,
    /// フィルタの旗。
    pub filtering: SendFiltering,
}

/// エンジンを解放する時の、効果の順。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Departing {
    /// Reset を呼ぶ順。
    pub resets: Vec<Opened>,
    /// 外す順。
    pub unlocks: Vec<Opened>,
}

/// 段 `stage` (ソース声なら `None`) の声から、段 `target` (主の声なら `None`) の声へ送れるか。
///
/// # 契約
/// - 後: 主の声へは送れ、混ぜる声へは、ソース声か、より低い段の声だけが送れる @kani(xaudio2_sends_climb)
#[flux_rs::spec(fn(Option<u32>, Option<u32>) -> bool)]
pub(crate) const fn climbs(stage: Option<u32>, target: Option<u32>) -> bool {
    match (stage, target) {
        (_, None) | (None, Some(_)) => true,
        (Some(from), Some(to)) => from < to,
    }
}

/// GetPerformanceData の数える声の数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// 鳴っているソース声。
    pub active: usize,
    /// ソース声の全て。
    pub sources: usize,
    /// 鳴っている声の届く混ぜる声。
    pub submixes: usize,
    /// 使っている行列。
    pub matrices: usize,
    /// 出力の遅れの標本の数。
    pub latency: Frames,
}
