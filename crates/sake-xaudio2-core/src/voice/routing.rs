//! 声の送り先と、送りのフィルタ。

use sake_save::Save;
use crate::blend::Blend;
use crate::filter::Memory;
use crate::levels::Matrix;
use super::*;

/// フィルタを使う声の旗 (XAUDIO2_VOICE_USEFILTER)。
pub(crate) const USE_FILTER: u32 = 8;

/// Q の逆数の上限 (XAUDIO2_MAX_FILTER_ONEOVERQ)。
pub(super) const MOST_DAMPING: f32 = 1.5;

/// フィルタの種類の数。
pub(super) const KINDS: u32 = 6;

/// 一次の低域 (LowPassOnePoleFilter)。
pub(super) const ONE_POLE_LOW: u32 = 4;

/// 声のフィルタ (XAUDIO2_FILTER_PARAMETERS)。
#[derive(Clone, Copy, Debug, PartialEq, Save)]
#[save(valid = |filter: &Filter| Filter::new(filter.kind, filter.frequency, filter.damping).is_some())]
pub struct Filter {
    /// 種類 (XAUDIO2_FILTER_TYPE)。
    #[save(1)]
    pub(super) kind: u32,
    /// 周波数。
    #[save(2)]
    pub(super) frequency: f32,
    /// Q の逆数。
    #[save(3)]
    pub(super) damping: f32,
}

impl Filter {
    /// 声を作った時のフィルタ: 一次の低域の、何も落とさないもの。
    pub const FIRST: Filter = Filter { kind: ONE_POLE_LOW, frequency: 1.0, damping: 1.0 };

    /// アプリの頼んだフィルタ。
    ///
    /// # 契約
    /// - 拒む: 種類が 5 を越える、周波数が 0 から 1 の外、Q の逆数が 0 以下か 1.5 を越えるなら `None` @kani(xaudio2_filters_are_bounded)
    #[must_use]
    pub fn new(kind: u32, frequency: f32, damping: f32) -> Option<Filter> {
        let taken = kind < KINDS && (0.0..=1.0).contains(&frequency) && damping > 0.0 && damping <= MOST_DAMPING;
        taken.then_some(Filter { kind, frequency, damping })
    }

    /// XAUDIO2_FILTER_PARAMETERS の三つの語。
    #[must_use]
    pub const fn words(self) -> [u32; 3] {
        [self.kind, self.frequency.to_bits(), self.damping.to_bits()]
    }

    /// 音を変えるフィルタか。
    pub(crate) fn sounds(self) -> bool {
        self.kind != ONE_POLE_LOW || self.frequency < 1.0
    }
}

/// 送りのフィルタを使うか (XAUDIO2_SEND_USEFILTER)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SendFiltering {
    /// 使わない。
    #[save(1)]
    Without,
    /// 使える。
    #[save(2)]
    With,
}

/// 声の一つの送り先。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Send {
    /// 送り先の声。
    #[save(1)]
    pub(crate) to: VoiceId,
    /// 送りのフィルタを使えるか。
    #[save(2)]
    pub(crate) filtering: SendFiltering,
    /// 頼まれた行列。測っていない既定の行列なら `None`。
    #[save(3)]
    pub(crate) matrix: Option<Matrix>,
    /// 使っているフィルタ。
    #[save(4)]
    pub(crate) filter: Filter,
    /// 次に標本を通す拍から使うフィルタ。
    #[save(5)]
    pub(crate) next_filter: Option<Filter>,
    /// 鳴らすのに使う、音量と行列を掛けたもの。
    #[save(6)]
    pub(crate) blend: Blend,
    /// 送りのフィルタの、声のチャンネルごとの状態。
    #[save(7, absent = Vec::new())]
    pub(crate) memory: Vec<Memory>,
}

impl Send {
    /// 送り先の声。
    #[must_use]
    pub const fn to(&self) -> VoiceId {
        self.to
    }

    /// 送りのフィルタを使えるか。
    #[must_use]
    pub const fn filtering(&self) -> SendFiltering {
        self.filtering
    }

    /// 頼まれた行列 (GetOutputMatrix の答え)。
    #[must_use]
    pub const fn matrix(&self) -> Option<&Matrix> {
        self.matrix.as_ref()
    }

    /// 使っているフィルタ (GetOutputFilterParameters の答え)。
    #[must_use]
    pub const fn filter(&self) -> Filter {
        self.filter
    }
}
