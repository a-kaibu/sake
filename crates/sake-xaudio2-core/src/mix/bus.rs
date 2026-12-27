//! 一回の混ぜ合わせで使うバス、枝と途中の状態。

use sake_raster::single::nearest_f32;
use sake_save::Save;
use crate::rack::Job;
use crate::units::{Channels, Rate};
use crate::voice::{Voice, VoiceId};
use super::*;

/// 声の音が行き着く声 (主の声か、[`Bus`]) と、そこまでの音量。
#[derive(Clone, Debug)]
pub(super) struct Arrival {
    /// 行き着く声。
    pub(super) sink: VoiceId,
    /// その声のチャンネルの数。
    pub(super) channels: Channels,
    /// その声のチャンネルごとに、元の声のチャンネルの順の音量。
    pub(super) gains: Vec<f32>,
}

/// 声から行き着く声まで届く音量。
#[derive(Clone, Debug)]
pub(super) struct Route {
    /// 行き着く声ごとの音量。
    pub(super) arrivals: Vec<Arrival>,
    /// 途中に音を変えるフィルタがあるか。
    pub(super) filtered: bool,
    /// 途中に、前の拍の音量から変わりきっていない所があるか。
    pub(super) moving: bool,
}

/// 入力を足し合わせてからフィルタと効果を掛ける混ぜる声の、この拍の入力。
#[derive(Clone, Debug, PartialEq, Save)]
pub(super) struct Bus {
    /// 声。
    #[save(1)]
    pub(super) voice: VoiceId,
    /// チャンネルの順に並んだ標本の和。
    #[save(2)]
    pub(super) input: Vec<f32>,
    /// この拍に入力があったか。
    #[save(3)]
    pub(super) fed: bool,
}

/// 効果に通している声。
#[derive(Clone, Debug, PartialEq, Save)]
pub(super) struct Work {
    /// 今の頼み。標本は、結果を受けたら結果になる。
    #[save(1)]
    pub(super) job: Job,
    /// 結果を受けたか。
    #[save(2)]
    pub(super) done: bool,
    /// 混ぜる声の効果か。
    #[save(3)]
    pub(super) bus: bool,
}

/// 拍の音を作る途中。
#[derive(Clone, Debug, PartialEq, Save)]
pub(crate) struct Mixing {
    /// 番の残っている声 (後ろから進める)。
    #[save(1)]
    pub(super) sources: Vec<VoiceId>,
    /// 入力を足し合わせる混ぜる声 (段の順)。
    #[save(2)]
    pub(super) buses: Vec<Bus>,
    /// 次に進める混ぜる声。
    #[save(3)]
    pub(super) next: u32,
    /// 出来た音。
    #[save(4)]
    pub(super) pieces: Vec<Piece>,
    /// 効果に通している声。
    #[save(5)]
    pub(super) work: Option<Work>,
}

impl Mixing {
    /// 出来た音。
    pub(crate) fn pieces(self) -> Vec<Piece> {
        self.pieces
    }

    /// 効果の結果を受ける。
    pub(crate) fn processed(&mut self, samples: Vec<f32>, silent: bool) {
        if let Some(work) = &mut self.work {
            work.job.samples = samples;
            work.job.silent = silent;
            work.done = true;
        }
    }
}

/// 拍の中の、声の標本の時。
#[derive(Clone, Copy, Debug)]
pub(super) struct Moment {
    /// 拍の初めから数えた声の標本の番号。
    pub(super) frame: u32,
    /// 一秒に進む声の標本の数 (周波数と比の積)。
    pub(super) speed: f32,
}

impl Moment {
    /// 周波数 `rate` で混ぜる段の音量が、前の拍の値から今の値へどれだけ進んだか: 1 ミリ秒の標本の数 (8 の倍数へ切り捨て) の間に、
    /// 0 から 1 へ真っすぐ進む。
    pub(super) fn part(self, rate: Rate) -> f32 {
        let length = (rate.hertz() / 1000) & !7;
        if length == 0 {
            return 1.0;
        }
        let out = nearest_f32(i64::from(self.frame)) * (nearest_f32(i64::from(rate.hertz())) / self.speed);
        (out / nearest_f32(i64::from(length))).min(1.0)
    }
}

/// 音の届いた声と、そこまでの音量。
pub(super) struct Reached {
    /// 混ぜる順の段。
    pub(super) stage: u64,
    /// 声。
    pub(super) voice: VoiceId,
    /// 声のチャンネルごとの、元の声のチャンネルの順の音量。
    pub(super) gains: Vec<f32>,
}

/// 経路の途中の声の送り方。
#[derive(Clone, Copy)]
pub(super) enum Leg {
    /// 音を出す声そのもの。番号があれば、その送りだけを通る。
    Origin(Option<usize>),
    /// その先の声。
    Further,
}

/// 声の標本の、送りの枝ごとの一組。
pub(super) struct Branch {
    /// この枝だけを通る送りの番号。`None` なら全ての送り。
    pub(super) only: Option<usize>,
    /// 声のフィルタと送りのフィルタを通した標本。
    pub(super) samples: Vec<f32>,
}

/// `waiting` から声 `voice` を取り出す。
pub(super) fn take(waiting: &mut Vec<Reached>, voice: VoiceId) -> Option<Reached> {
    let mut at = 0;
    for reached in waiting.iter() {
        if reached.voice == voice {
            return Some(waiting.swap_remove(at));
        }
        at = at.saturating_add(1);
    }
    None
}

/// `waiting` から、段の一番低い声を取り出す。
pub(super) fn take_lowest(waiting: &mut Vec<Reached>) -> Option<Reached> {
    let mut lowest: Option<(u64, VoiceId)> = None;
    for reached in waiting.iter() {
        let key = (reached.stage, reached.voice);
        if lowest.is_none_or(|lowest| key < lowest) {
            lowest = Some(key);
        }
    }
    take(waiting, lowest?.1)
}

/// `samples` の `at` 番目に `value` を足す。
pub(super) fn add_at(samples: &mut Vec<f32>, at: usize, value: f32) {
    if at >= samples.len() {
        samples.resize(at, 0.0);
        samples.push(value);
    } else if let Some(sum) = samples.get_mut(at) {
        *sum += value;
    }
}

/// `buses` のうち、声 `voice` のもの。
pub(super) fn bus_of(buses: &mut [Bus], voice: VoiceId) -> Option<&mut Bus> {
    buses.iter_mut().find(|bus| bus.voice == voice)
}

/// 声のチャンネルの数。
pub(super) fn width(voice: &Voice) -> usize {
    usize::from(voice.channels().count())
}

/// `size` 行 `size` 列の単位行列。
pub(super) fn identity(size: usize) -> Vec<f32> {
    let mut cells = vec![0.0; size.saturating_mul(size)];
    for (at, cell) in cells.iter_mut().enumerate() {
        if at.checked_rem(size.saturating_add(1)) == Some(0) {
            *cell = 1.0;
        }
    }
    cells
}

/// `sum` (送り先のチャンネルの行、元の声のチャンネルの列 `columns`) に、`gains` (送り先の行、途中の声の列 `middle`) と
/// `carried` (途中の声の行、元の声の列) の積を足す。
pub(super) fn add_product(sum: &mut [f32], carried: &[f32], gains: &[f32], columns: usize, middle: usize) {
    for (to, gains) in sum.chunks_exact_mut(columns).zip(gains.chunks_exact(middle)) {
        for (from, gain) in carried.chunks_exact(columns).zip(gains) {
            for (cell, value) in to.iter_mut().zip(from) {
                *cell += value * gain;
            }
        }
    }
}
