//! 体感の指標: 記録の時系列 ([`crate::event`]) から計算する、遊ぶ人が感じる速さと滑らかさ。
//!
//! | 指標 | 計算 |
//! | --- | --- |
//! | フレームの間隔 | 続いて見せた画面の時刻の差 (仮想の時刻と実時間のそれぞれ) |
//! | 入力から表示まで | 押す入力 ([`crate::InputKind::answered`]) から、その時刻以後に最初に見せた画面まで |
//! | 応えなかった入力 | 押す入力の後に一度も画面を見せなかった数 |
//! | 音の止まり | 音の出力装置が鳴らすものを失って止まった回数と、止まってから次に鳴るまでの仮想の時間 |
//! | 資源の山と増え | 資源の量の欄ごとの最大と、最初と最後の差 (減ったら 0) |
//!
//! 分布は、数・中央値・95 パーセンタイル・最大 (順位による値、[`Spread::of`])。仮想の時刻の指標は
//! 同じ記録の再生で同じ値になる (性能のゲートに載せられる)。実時間の指標は走らせた機械で変わる。

use crate::event::{Gauge, Gauges, Mark, Timed};
use crate::profile::Profile;

/// 分布の要約 (ナノ秒)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Spread {
    /// 数。
    pub count: u64,
    /// 中央値 (順位 ⌈n/2⌉ の値)。
    pub p50: u64,
    /// 95 パーセンタイル (順位 ⌈0.95n⌉ の値)。
    pub p95: u64,
    /// 最大。
    pub max: u64,
}

impl Spread {
    /// 値の並びの要約。
    ///
    /// # 契約
    /// - 後: 数と、小さい順に並べた順位 ⌈n/2⌉・⌈0.95n⌉ の値と最大。空なら全て 0。p50 <= p95 <= max @test(any_values_give_an_ordered_spread)
    ///
    /// 篩型で絞らない: 値の並びは任意の長さと内容。順位の値は並べ替えが決め、大小の関係は試験が確かめる
    #[must_use]
    #[flux_rs::spec(fn(&[u64]) -> Spread)]
    pub fn of(values: &[u64]) -> Spread {
        let mut sorted = values.to_vec();
        sorted.sort_unstable();
        let rank = |numerator: usize, denominator: usize| -> u64 {
            let n = sorted.len();
            let at = n.saturating_mul(numerator).div_ceil(denominator).max(1).saturating_sub(1);
            sorted.get(at).copied().unwrap_or(0)
        };
        Spread { count: u64::try_from(sorted.len()).unwrap_or(u64::MAX), p50: rank(1, 2), p95: rank(95, 100), max: sorted.last().copied().unwrap_or(0) }
    }
}

/// 体感の指標。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Experience {
    /// 見せた画面の数。
    pub frames: u64,
    /// フレームの間隔 (仮想の時刻)。
    pub frame_gap: Spread,
    /// フレームの間隔 (実時間)。
    pub frame_gap_wall: Spread,
    /// 押す入力から表示まで (仮想の時刻)。
    pub input_to_frame: Spread,
    /// 押す入力から表示まで (実時間)。
    pub input_to_frame_wall: Spread,
    /// 押す入力の後に一度も画面を見せなかった数。
    pub unanswered: u64,
    /// 音の出力装置が止まった回数。
    pub sound_starved: u64,
    /// 止まってから同じ流れが次に鳴るまで (仮想の時刻)。
    pub sound_gap: Spread,
    /// 資源の量の欄ごとの最大。
    pub peak: Gauges,
    /// 資源の量の欄ごとの、最初の記録から最後の記録への増え (減ったら 0)。
    pub growth: Gauges,
}

impl Experience {
    /// 記録 `profile` の時系列から計算する。
    ///
    /// # 契約
    /// - 後: 上の表の指標。時系列は記録の順 (起きた順) に読む @test(input_latency_is_measured_to_the_next_frame) @test(the_experience_reports_peaks_and_gaps)
    #[must_use]
    pub fn of(profile: &Profile) -> Experience {
        Experience::of_timeline(&profile.timeline)
    }

    /// 時系列 `timeline` (起きた順) から計算する。
    ///
    /// # 契約
    /// - 後: Experience::of と同じ @test(input_latency_is_measured_to_the_next_frame)
    ///
    /// 篩型で絞らない: 時系列は任意の長さと内容 (指標の算術は飽和で、絞るものがない)
    #[must_use]
    #[flux_rs::spec(fn(&[Timed]) -> Experience)]
    pub fn of_timeline(timeline: &[Timed]) -> Experience {
        let frames: Vec<&Timed> = timeline.iter().filter(|timed| matches!(timed.mark, Mark::Frame { .. })).collect();
        let gaps = |clock: fn(&Timed) -> u64| -> Vec<u64> { frames.windows(2).filter_map(|pair| Some(clock(pair.get(1)?).saturating_sub(clock(pair.first()?)))).collect() };
        let mut experience = Experience {
            frames: u64::try_from(frames.len()).unwrap_or(u64::MAX),
            frame_gap: Spread::of(&gaps(|timed| timed.at_ns)),
            frame_gap_wall: Spread::of(&gaps(|timed| timed.wall_ns)),
            ..Experience::default()
        };
        let (mut latency, mut latency_wall) = (Vec::new(), Vec::new());
        let mut first: Option<Gauges> = None;
        let mut last = Gauges::default();
        let mut starved: Vec<(u32, u64)> = Vec::new();
        let mut sound_gaps = Vec::new();
        // 応えを待つ入力 (仮想の時刻と実時間)。画面を見せたら、その時刻以前の入力に応えたとする。
        let mut waiting: Vec<(u64, u64)> = Vec::new();
        for timed in timeline {
            match &timed.mark {
                Mark::Input(kind) if kind.answered() => waiting.push((timed.at_ns, timed.wall_ns)),
                Mark::Frame { .. } => {
                    waiting.retain(|(at_ns, wall_ns)| {
                        let answered = *at_ns <= timed.at_ns;
                        if answered {
                            latency.push(timed.at_ns.saturating_sub(*at_ns));
                            latency_wall.push(timed.wall_ns.saturating_sub(*wall_ns));
                        }
                        !answered
                    });
                }
                Mark::SoundStarved { stream } => {
                    experience.sound_starved = experience.sound_starved.saturating_add(1);
                    starved.retain(|(waiting, _)| waiting != stream);
                    starved.push((*stream, timed.at_ns));
                }
                Mark::Sound { stream, .. } => {
                    if let Some(at) = starved.iter().position(|(waiting, _)| waiting == stream) {
                        let (_, since) = starved.swap_remove(at);
                        sound_gaps.push(timed.at_ns.saturating_sub(since));
                    }
                }
                Mark::Gauges(gauges) => {
                    experience.peak = experience.peak.max(*gauges);
                    first.get_or_insert(*gauges);
                    last = *gauges;
                }
                Mark::Input(_) | Mark::SoundOpen { .. } | Mark::Call { .. } | Mark::Stop { .. } => {}
            }
        }
        experience.unanswered = u64::try_from(waiting.len()).unwrap_or(u64::MAX);
        experience.input_to_frame = Spread::of(&latency);
        experience.input_to_frame_wall = Spread::of(&latency_wall);
        experience.sound_gap = Spread::of(&sound_gaps);
        if let Some(first) = first {
            for gauge in Gauge::ALL {
                experience.growth = experience.growth.with(gauge, last.get(gauge).saturating_sub(first.get(gauge)));
            }
        }
        experience
    }
}
