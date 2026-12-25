//! 拍で使った標本に、主の声まで届く音量を掛ける。
//!
//! 流れは主の声のチャンネルの数の単精度で、周波数は声のもの。比は流れの速さとして渡し、周波数の変換と、流れどうしの足し合わせは
//! ホストが行う。音量が変わった拍では、Windows と同じく、混ぜる段ごとに、前の拍の音量から 1 ミリ秒の間に真っすぐ変える
//! (guest/xaudiomix.golden)。

use sake_num::Clamped;
use sake_raster::single::nearest_f32;

use crate::engine::Engine;
use crate::units::{Channels, Rate, Ratio};
use crate::voice::{Kind, SendFiltering, USE_FILTER, Voice, VoiceId};

/// 一つの声が一回の拍で鳴らす音。
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// 声。
    pub voice: VoiceId,
    /// 標本の周波数。
    pub rate: Rate,
    /// チャンネルの数。
    pub channels: Channels,
    /// 鳴らす速さ (周波数の何倍か)。
    pub ratio: Ratio,
    /// チャンネルの順に並んだ標本。
    pub samples: Vec<f32>,
}

/// 鳴らし方の分からない音。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Windows で測っていない既定の行列を使う声。
    DefaultMatrix,
    /// 音を変えるフィルタを通る、無音でない声。
    FilteredSound,
}

/// 声から主の声まで届く音量。
#[derive(Clone, Debug)]
struct Route {
    /// 主の声のチャンネルの数。
    channels: Channels,
    /// 主の声のチャンネルごとに声のチャンネルの順の音量。
    gains: Vec<f32>,
    /// 途中に音を変えるフィルタがあるか。
    filtered: bool,
    /// 途中に、前の拍の音量から変わりきっていない所があるか。
    moving: bool,
}

/// 拍の中の、声の標本の時。
#[derive(Clone, Copy, Debug)]
struct Moment {
    /// 拍の初めから数えた声の標本の番号。
    frame: u32,
    /// 一秒に進む声の標本の数 (周波数と比の積)。
    speed: f32,
}

impl Moment {
    /// 周波数 `rate` で混ぜる段の音量が、前の拍の値から今の値へどれだけ進んだか: 1 ミリ秒の標本の数 (8 の倍数へ切り捨て) の間に、
    /// 0 から 1 へ真っすぐ進む。
    fn part(self, rate: Rate) -> f32 {
        let length = (rate.hertz() / 1000) & !7;
        if length == 0 {
            return 1.0;
        }
        let out = nearest_f32(i64::from(self.frame)) * (nearest_f32(i64::from(rate.hertz())) / self.speed);
        (out / nearest_f32(i64::from(length))).min(1.0)
    }
}

/// 音の届いた声と、そこまでの音量。
struct Reached {
    /// 混ぜる順の段。
    stage: u64,
    /// 声。
    voice: VoiceId,
    /// 声のチャンネルごとの、元の声のチャンネルの順の音量。
    gains: Vec<f32>,
}

/// 経路の途中の声の送り方。
#[derive(Clone, Copy)]
enum Leg {
    /// ソース声そのもの。番号があれば、その送りだけを通る。
    Source(Option<usize>),
    /// ソース声より先の声。
    Further,
}

/// ソース声の標本の、送りの枝ごとの一組。
struct Branch {
    /// この枝だけを通る送りの番号。`None` なら全ての送り。
    only: Option<usize>,
    /// 声のフィルタと送りのフィルタを通した標本。
    samples: Vec<f32>,
}

/// `waiting` から声 `voice` を取り出す。
fn take(waiting: &mut Vec<Reached>, voice: VoiceId) -> Option<Reached> {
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
fn take_lowest(waiting: &mut Vec<Reached>) -> Option<Reached> {
    let mut lowest: Option<(u64, VoiceId)> = None;
    for reached in waiting.iter() {
        let key = (reached.stage, reached.voice);
        if lowest.is_none_or(|lowest| key < lowest) {
            lowest = Some(key);
        }
    }
    take(waiting, lowest?.1)
}

/// 声のチャンネルの数。
fn width(voice: &Voice) -> usize {
    usize::from(voice.channels().count())
}

/// `size` 行 `size` 列の単位行列。
fn identity(size: usize) -> Vec<f32> {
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
fn add_product(sum: &mut [f32], carried: &[f32], gains: &[f32], columns: usize, middle: usize) {
    for (to, gains) in sum.chunks_exact_mut(columns).zip(gains.chunks_exact(middle)) {
        for (from, gain) in carried.chunks_exact(columns).zip(gains) {
            for (cell, value) in to.iter_mut().zip(from) {
                *cell += value * gain;
            }
        }
    }
}

impl Engine {
    /// ソース声 `voice` の各チャンネルが、`moment` に主の声の各チャンネルへ届く音量。主の声へ届かなければ `None`。`only` があれば、
    /// ソース声の送りはその番号のものだけを通る。ソース声の自分のフィルタと送りのフィルタは、標本に先に掛けてある ([`Engine::filtered`])。
    fn route(&self, voice: VoiceId, only: Option<usize>, moment: Moment) -> Result<Option<Route>, Fault> {
        let Some(start) = self.voice(voice) else { return Ok(None) };
        let columns = width(start);
        let (mut filtered, mut moving) = (false, false);
        // 送り先は必ず上の段なので、低い段から順に広げれば、どの声も全ての送りを足し終えてから進む。主の声は一番上。
        let mut waiting = vec![Reached { stage: 0, voice, gains: identity(columns) }];
        while let Some(Reached { voice: at, gains: carried, .. }) = take_lowest(&mut waiting) {
            let Some(found) = self.voice(at) else { continue };
            let own = at == voice;
            filtered |= !own && found.filter().sounds();
            if matches!(found.kind(), Kind::Master) {
                return Ok(Some(Route { channels: found.channels(), gains: carried, filtered, moving }));
            }
            let (sounding, changing) = self.spread(found, if own { Leg::Source(only) } else { Leg::Further }, &carried, columns, moment, &mut waiting)?;
            filtered |= sounding;
            moving |= changing;
        }
        Ok(None)
    }

    /// 声 `found` まで届いた音量 `carried` を、送り先へ足す。送りに音を変えるフィルタがあるかと、音量が変わりきっていないかを返す。
    /// ソース声の送りのフィルタは数えない。
    fn spread(&self, found: &Voice, leg: Leg, carried: &[f32], columns: usize, moment: Moment, waiting: &mut Vec<Reached>) -> Result<(bool, bool), Fault> {
        let (mut filtered, mut moving) = (false, false);
        for (at, send) in found.sends().iter().enumerate() {
            if matches!(leg, Leg::Source(Some(only)) if only != at) {
                continue;
            }
            let Some(target) = self.voice(send.to()) else { continue };
            filtered |= matches!(leg, Leg::Further) && send.filter().sounds();
            let Some((gains, changing)) = send.blend.at(moment.part(target.rate())) else { return Err(Fault::DefaultMatrix) };
            moving |= changing;
            let stage = match target.kind() {
                Kind::Submix { stage } => u64::from(*stage).saturating_add(1),
                Kind::Source(_) | Kind::Master => u64::MAX,
            };
            let mut reached = take(waiting, send.to()).unwrap_or(Reached { stage, voice: send.to(), gains: Vec::new() });
            reached.gains.resize(width(target).saturating_mul(columns), 0.0);
            add_product(&mut reached.gains, carried, &gains, columns, width(found));
            waiting.push(reached);
        }
        Ok((filtered, moving))
    }

    /// ソース声 `voice` が使った標本 `taken` に、声のフィルタと送りのフィルタを掛け、送りの枝に分ける。
    ///
    /// フィルタは、周波数の変換の後の標本に掛かる。音を変えるフィルタを、変換の要る声に掛ける音は分からない。標本が拍の途中で
    /// 尽きたら、残りは 0 を通した出力が鳴る (guest/xaudiofmix.golden の ring)。
    fn filtered(&mut self, voice: VoiceId, mut taken: Vec<f32>) -> Result<Vec<Branch>, Fault> {
        let quantum = self.quantum;
        let Some(found) = self.voice(voice) else { return Ok(Vec::new()) };
        let Some(source) = found.source() else { return Ok(Vec::new()) };
        let rate = source.format().rate();
        let converted = source.ratio() != Ratio::ONE || found.sends().iter().filter_map(|send| self.voice(send.to())).any(|target| target.rate() != rate);
        let voiced = found.flags() & USE_FILTER != 0;
        let sounding = (voiced && found.filter().sounds()) || found.sends().iter().any(|send| send.filtering() == SendFiltering::With && send.filter().sounds());
        if converted {
            if sounding && self.loud {
                return Err(Fault::FilteredSound);
            }
            return Ok(vec![Branch { only: None, samples: taken }]);
        }
        let columns = usize::from(found.channels().count());
        if sounding {
            let whole = usize::clamped(quantum.frames(rate).0).saturating_mul(columns);
            if taken.len() < whole {
                taken.resize(whole, 0.0);
            }
        }
        let Some(found) = self.voices.get_mut(&voice) else { return Ok(Vec::new()) };
        if voiced {
            found.filter.run(&mut found.memory, columns, &mut taken);
        }
        let mut branches = Vec::new();
        for (at, send) in found.sends.iter_mut().enumerate() {
            let mut samples = taken.clone();
            if send.filtering == SendFiltering::With {
                send.filter.run(&mut send.memory, columns, &mut samples);
            }
            branches.push(Branch { only: Some(at), samples });
        }
        // 送りのフィルタが音を変えなければ、枝に分けずに一度に通す。
        if !found.sends.iter().any(|send| send.filtering == SendFiltering::With && send.filter.sounds()) {
            return Ok(vec![Branch { only: None, samples: taken }]);
        }
        Ok(branches)
    }

    /// 鳴らす標本が無くなった声のフィルタは、初めの状態に戻る (guest/xaudiofmix.golden の ring と sent.ring)。止めた声の状態は残る。
    fn starve(&mut self, voice: VoiceId) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if found.source().is_some_and(|source| source.running) {
            found.memory.clear();
            for send in &mut found.sends {
                send.memory.clear();
            }
        }
    }

    /// ソース声 `voice` の枝ごとの標本に、音量を掛けて足したもの。
    fn piece(&self, voice: VoiceId, branches: &[Branch]) -> Result<Option<Piece>, Fault> {
        let Some(found) = self.voice(voice) else { return Ok(None) };
        let Some(source) = found.source() else { return Ok(None) };
        let columns = usize::from(found.channels().count());
        let speed = nearest_f32(i64::from(source.format().rate().hertz())) * source.ratio().value();
        let mut samples = Vec::new();
        let mut channels = None;
        let mut filtered = false;
        for branch in branches {
            let mut route: Option<Route> = None;
            let mut at = 0;
            for (frame, values) in (0..=u32::MAX).zip(branch.samples.chunks_exact(columns)) {
                // 変わり終えた後の音量は、拍の残りで同じ。
                if route.as_ref().is_none_or(|route| route.moving) {
                    route = self.route(voice, branch.only, Moment { frame, speed })?;
                }
                let Some(route) = &route else { break };
                channels = Some(route.channels);
                filtered |= route.filtered;
                for row in route.gains.chunks_exact(columns) {
                    let value: f32 = values.iter().zip(row).map(|(value, gain)| value * gain).sum();
                    match samples.get_mut(at) {
                        Some(sum) => *sum += value,
                        None => samples.push(value),
                    }
                    at = at.saturating_add(1);
                }
            }
        }
        let Some(channels) = channels else { return Ok(None) };
        if filtered && self.loud {
            return Err(Fault::FilteredSound);
        }
        Ok(Some(Piece { voice, rate: source.format().rate(), channels, ratio: source.ratio(), samples }))
    }

    /// ソース声の番が全て終わった後で、混ぜる声の番を終えて、使った標本の音を作る。
    pub(crate) fn mix(&mut self) -> Result<Vec<Piece>, Fault> {
        for voice in self.voices.values_mut() {
            if voice.source().is_none() {
                voice.finish_turn();
            }
        }
        let mut pieces = Vec::new();
        for voice in self.made.clone() {
            let taken = self.voices.get_mut(&voice).and_then(Voice::source_mut).map_or_else(Vec::new, |source| std::mem::take(&mut source.taken));
            if taken.is_empty() {
                self.starve(voice);
            } else {
                let branches = self.filtered(voice, taken)?;
                pieces.extend(self.piece(voice, &branches)?);
            }
        }
        Ok(pieces)
    }
}
