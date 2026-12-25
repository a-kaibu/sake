//! 拍で使った標本に、主の声まで届く音量を掛ける。
//!
//! 流れは主の声のチャンネルの数の単精度で、周波数は声のもの。比は流れの速さとして渡し、周波数の変換と、流れどうしの足し合わせは
//! ホストが行う。音量が変わった拍では、Windows と同じく、混ぜる段ごとに、前の拍の音量から 1 ミリ秒の間に真っすぐ変える
//! (guest/xaudiomix.golden)。
//!
//! フィルタを使える混ぜる声 ([`Bus`]) は、入力をここで足し合わせてからフィルタを掛け、その声の流れとして渡す
//! (guest/xaudiosub.golden)。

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

/// 声の音が行き着く声 (主の声か、[`Bus`]) と、そこまでの音量。
#[derive(Clone, Debug)]
struct Arrival {
    /// 行き着く声。
    sink: VoiceId,
    /// その声のチャンネルの数。
    channels: Channels,
    /// その声のチャンネルごとに、元の声のチャンネルの順の音量。
    gains: Vec<f32>,
}

/// 声から行き着く声まで届く音量。
#[derive(Clone, Debug)]
struct Route {
    /// 行き着く声ごとの音量。
    arrivals: Vec<Arrival>,
    /// 途中に音を変えるフィルタがあるか。
    filtered: bool,
    /// 途中に、前の拍の音量から変わりきっていない所があるか。
    moving: bool,
}

/// 入力を足し合わせてからフィルタを掛ける混ぜる声の、この拍の入力。
struct Bus {
    /// 声。
    voice: VoiceId,
    /// チャンネルの順に並んだ標本の和。
    input: Vec<f32>,
    /// この拍に入力があったか。
    fed: bool,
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
    /// 音を出す声そのもの。番号があれば、その送りだけを通る。
    Origin(Option<usize>),
    /// その先の声。
    Further,
}

/// 声の標本の、送りの枝ごとの一組。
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

/// `samples` の `at` 番目に `value` を足す。
fn add_at(samples: &mut Vec<f32>, at: usize, value: f32) {
    if at >= samples.len() {
        samples.resize(at, 0.0);
        samples.push(value);
    } else if let Some(sum) = samples.get_mut(at) {
        *sum += value;
    }
}

/// `buses` のうち、声 `voice` のもの。
fn bus_of(buses: &mut [Bus], voice: VoiceId) -> Option<&mut Bus> {
    buses.iter_mut().find(|bus| bus.voice == voice)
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
    /// 声 `voice` の各チャンネルが、`moment` に主の声と `buses` の各チャンネルへ届く音量。`only` があれば、声の送りはその番号の
    /// ものだけを通る。声の自分のフィルタと送りのフィルタは、標本に先に掛けてある ([`Engine::shaped`])。
    fn route(&self, voice: VoiceId, only: Option<usize>, buses: &[Bus], moment: Moment) -> Result<Option<Route>, Fault> {
        let Some(start) = self.voice(voice) else { return Ok(None) };
        let columns = width(start);
        let mut route = Route { arrivals: Vec::new(), filtered: false, moving: false };
        // 送り先は必ず上の段なので、低い段から順に広げれば、どの声も全ての送りを足し終えてから進む。主の声は一番上。
        let mut waiting = vec![Reached { stage: 0, voice, gains: identity(columns) }];
        while let Some(Reached { voice: at, gains: carried, .. }) = take_lowest(&mut waiting) {
            let Some(found) = self.voice(at) else { continue };
            let own = at == voice;
            if matches!(found.kind(), Kind::Master) || (!own && buses.iter().any(|bus| bus.voice == at)) {
                route.arrivals.push(Arrival { sink: at, channels: found.channels(), gains: carried });
                continue;
            }
            route.filtered |= !own && found.filter().sounds();
            let (sounding, changing) = self.spread(found, if own { Leg::Origin(only) } else { Leg::Further }, &carried, columns, moment, &mut waiting)?;
            route.filtered |= sounding;
            route.moving |= changing;
        }
        Ok(Some(route))
    }

    /// 声 `found` まで届いた音量 `carried` を、送り先へ足す。送りに音を変えるフィルタがあるかと、音量が変わりきっていないかを返す。
    /// 音を出す声の送りのフィルタは数えない。
    fn spread(&self, found: &Voice, leg: Leg, carried: &[f32], columns: usize, moment: Moment, waiting: &mut Vec<Reached>) -> Result<(bool, bool), Fault> {
        let (mut filtered, mut moving) = (false, false);
        for (at, send) in found.sends().iter().enumerate() {
            if matches!(leg, Leg::Origin(Some(only)) if only != at) {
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

    /// ソース声 `voice` が使った標本 `taken` を、送りの枝に分ける。周波数の変換が要るかも返す。
    ///
    /// フィルタは、周波数の変換の後の標本に掛かる。音を変えるフィルタを、変換の要る声に掛ける音は分からない。標本が拍の途中で
    /// 尽きたら、残りは 0 を通した出力が鳴る (guest/xaudiofmix.golden の ring)。
    fn taken(&mut self, voice: VoiceId, mut taken: Vec<f32>) -> Result<(Vec<Branch>, bool), Fault> {
        let quantum = self.quantum;
        let Some(found) = self.voice(voice) else { return Ok((Vec::new(), false)) };
        let Some(source) = found.source() else { return Ok((Vec::new(), false)) };
        let rate = source.format().rate();
        let converted = source.ratio() != Ratio::ONE || self.converts(found, rate);
        let sounding = (found.flags() & USE_FILTER != 0 && found.filter().sounds()) || found.sends().iter().any(|send| send.filtering() == SendFiltering::With && send.filter().sounds());
        if converted {
            if sounding && self.loud {
                return Err(Fault::FilteredSound);
            }
            return Ok((vec![Branch { only: None, samples: taken }], true));
        }
        if sounding {
            let whole = usize::clamped(quantum.frames(rate).0).saturating_mul(width(found));
            if taken.len() < whole {
                taken.resize(whole, 0.0);
            }
        }
        Ok((self.shaped(voice, taken), false))
    }

    /// 声 `found` の周波数 `rate` の標本が、送り先で周波数の変換を受けるか。
    fn converts(&self, found: &Voice, rate: Rate) -> bool {
        found.sends().iter().filter_map(|send| self.voice(send.to())).any(|target| target.rate() != rate)
    }

    /// 声 `voice` の標本に声のフィルタと送りのフィルタを掛け、送りの枝に分ける。
    fn shaped(&mut self, voice: VoiceId, mut samples: Vec<f32>) -> Vec<Branch> {
        let Some(found) = self.voices.get_mut(&voice) else { return Vec::new() };
        let columns = width(found);
        if found.flags & USE_FILTER != 0 {
            found.filter.run(&mut found.memory, columns, &mut samples);
        }
        let mut branches = Vec::new();
        for (at, send) in found.sends.iter_mut().enumerate() {
            let mut shaped = samples.clone();
            if send.filtering == SendFiltering::With {
                send.filter.run(&mut send.memory, columns, &mut shaped);
            }
            branches.push(Branch { only: Some(at), samples: shaped });
        }
        // 送りのフィルタが音を変えなければ、枝に分けずに一度に通す。
        if !found.sends.iter().any(|send| send.filtering == SendFiltering::With && send.filter.sounds()) {
            return vec![Branch { only: None, samples }];
        }
        branches
    }

    /// 鳴らす標本が無くなった声のフィルタは、初めの状態に戻る (guest/xaudiofmix.golden の ring と sent.ring、guest/xaudiosub.golden の
    /// tail)。止めたソース声の状態は残る。
    fn starve(&mut self, voice: VoiceId) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if found.source().is_none_or(|source| source.running) {
            found.memory.clear();
            for send in &mut found.sends {
                send.memory.clear();
            }
        }
    }

    /// 声 `voice` の枝ごとの標本に音量を掛けて、`buses` の入力へ足し、主の声へ届く分を返す。
    fn emit(&self, voice: VoiceId, branches: &[Branch], rate: Rate, ratio: Ratio, buses: &mut [Bus]) -> Result<Option<Piece>, Fault> {
        let Some(found) = self.voice(voice) else { return Ok(None) };
        let columns = width(found);
        let speed = nearest_f32(i64::from(rate.hertz())) * ratio.value();
        let mut samples = Vec::new();
        let mut channels = None;
        let mut filtered = false;
        for branch in branches {
            let mut route: Option<Route> = None;
            for (frame, values) in (0..=u32::MAX).zip(branch.samples.chunks_exact(columns)) {
                // 変わり終えた後の音量は、拍の残りで同じ。
                if route.as_ref().is_none_or(|route| route.moving) {
                    route = self.route(voice, branch.only, buses, Moment { frame, speed })?;
                }
                let Some(route) = &route else { break };
                filtered |= route.filtered;
                for arrival in &route.arrivals {
                    let mut at = usize::clamped(frame).saturating_mul(usize::from(arrival.channels.count()));
                    let mut bus = bus_of(buses, arrival.sink);
                    if bus.is_none() {
                        channels = Some(arrival.channels);
                    }
                    for row in arrival.gains.chunks_exact(columns) {
                        let value: f32 = values.iter().zip(row).map(|(value, gain)| value * gain).sum();
                        match &mut bus {
                            Some(bus) => {
                                add_at(&mut bus.input, at, value);
                                bus.fed = true;
                            }
                            None => add_at(&mut samples, at, value),
                        }
                        at = at.saturating_add(1);
                    }
                }
            }
        }
        if filtered && self.loud {
            return Err(Fault::FilteredSound);
        }
        Ok(channels.map(|channels| Piece { voice, rate, channels, ratio, samples }))
    }

    /// 入力を足し合わせる混ぜる声 (フィルタを使えて、周波数の変換を受けないもの) を、段の順に並べる。
    fn buses(&self) -> Vec<Bus> {
        let mut staged = Vec::new();
        for voice in self.made.iter().rev() {
            let Some(found) = self.voice(*voice) else { continue };
            let Kind::Submix { stage } = found.kind() else { continue };
            let usable = found.flags() & USE_FILTER != 0 || found.sends().iter().any(|send| send.filtering() == SendFiltering::With);
            if usable && !self.converts(found, found.rate()) {
                let whole = usize::clamped(self.quantum.frames(found.rate()).0).saturating_mul(width(found));
                staged.push((*stage, Bus { voice: *voice, input: vec![0.0; whole], fed: false }));
            }
        }
        staged.sort_by_key(|(stage, _)| *stage);
        staged.into_iter().map(|(_, bus)| bus).collect()
    }

    /// ソース声の番が全て終わった後で、混ぜる声の番を終えて、使った標本の音を作る。
    ///
    /// 足し合わせる順は、後に作ったソース声から順、その後に段の順の混ぜる声 (同じ段は後に作った声から)。単精度の和は順で変わる
    /// (guest/xaudiosub.golden の late と paired)。
    pub(crate) fn mix(&mut self) -> Result<Vec<Piece>, Fault> {
        for voice in self.voices.values_mut() {
            if voice.source().is_none() {
                voice.finish_turn();
            }
        }
        let mut buses = self.buses();
        let mut pieces = Vec::new();
        for voice in self.made.clone().into_iter().rev() {
            let Some(source) = self.voices.get_mut(&voice).and_then(Voice::source_mut) else {
                if !buses.iter().any(|bus| bus.voice == voice) {
                    self.starve(voice);
                }
                continue;
            };
            let taken = std::mem::take(&mut source.taken);
            let (rate, ratio) = (source.format().rate(), source.ratio());
            if taken.is_empty() {
                self.starve(voice);
                continue;
            }
            let (branches, converted) = self.taken(voice, taken)?;
            // 周波数の変換を受ける標本は足し合わせられないので、混ぜる声を通り抜ける。音を変えるフィルタがあれば `emit` が拒む。
            let into: &mut [Bus] = if converted { &mut [] } else { &mut buses };
            pieces.extend(self.emit(voice, &branches, rate, ratio, into)?);
        }
        let mut waiting = buses.as_mut_slice();
        while let Some((bus, higher)) = std::mem::take(&mut waiting).split_first_mut() {
            match self.voice(bus.voice).map(Voice::rate) {
                Some(rate) if bus.fed => {
                    let branches = self.shaped(bus.voice, std::mem::take(&mut bus.input));
                    pieces.extend(self.emit(bus.voice, &branches, rate, Ratio::ONE, higher)?);
                }
                Some(_) | None => self.starve(bus.voice),
            }
            waiting = higher;
        }
        Ok(pieces)
    }
}
