//! 拍で使った標本を効果に通し、主の声まで届く音量を掛ける。
//!
//! 掛かる順は、ソース声が 周波数の変換、フィルタ、効果、音量と行列、混ぜる声が 入力の音量、フィルタ、効果、行列 (guest/xaudiofx.golden の
//! 前の測定)。
//!
//! 流れは主の声のチャンネルの数の単精度で、周波数は声のもの。比は流れの速さとして渡し、周波数の変換と、流れどうしの足し合わせは
//! ホストが行う。音量が変わった拍では、Windows と同じく、混ぜる段ごとに、前の拍の音量から 1 ミリ秒の間に真っすぐ変える
//! (guest/xaudiomix.golden)。
//!
//! フィルタを使える混ぜる声 ([`Bus`]) は、入力をここで足し合わせてからフィルタを掛け、その声の流れとして渡す
//! (guest/xaudiosub.golden)。

use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_raster::single::nearest_f32;
use sake_save::Save;

use crate::engine::Engine;
use crate::rack::Job;
use crate::units::{Channels, Rate, Ratio};
use crate::voice::{Kind, SendFiltering, USE_FILTER, Voice, VoiceId};

/// 一つの声が一回の拍で鳴らす音。
#[derive(Clone, Debug, PartialEq, Save)]
pub struct Piece {
    /// 声。
    #[save(1)]
    pub voice: VoiceId,
    /// 標本の周波数。
    #[save(2)]
    pub rate: Rate,
    /// チャンネルの数。
    #[save(3)]
    pub channels: Channels,
    /// 鳴らす速さ (周波数の何倍か)。
    #[save(4)]
    pub ratio: Ratio,
    /// チャンネルの順に並んだ標本。
    #[save(5)]
    pub samples: Vec<f32>,
}

/// 鳴らし方の分からない音。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Windows で測っていない既定の行列を使う声。
    DefaultMatrix,
    /// 音を変えるフィルタを通る、無音でない声。
    FilteredSound,
    /// 周波数の変換を受ける声の効果。
    ConvertedEffect,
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

/// 入力を足し合わせてからフィルタと効果を掛ける混ぜる声の、この拍の入力。
#[derive(Clone, Debug, PartialEq, Save)]
struct Bus {
    /// 声。
    #[save(1)]
    voice: VoiceId,
    /// チャンネルの順に並んだ標本の和。
    #[save(2)]
    input: Vec<f32>,
    /// この拍に入力があったか。
    #[save(3)]
    fed: bool,
}

/// 効果に通している声。
#[derive(Clone, Debug, PartialEq, Save)]
struct Work {
    /// 今の頼み。標本は、結果を受けたら結果になる。
    #[save(1)]
    job: Job,
    /// 結果を受けたか。
    #[save(2)]
    done: bool,
    /// 混ぜる声の効果か。
    #[save(3)]
    bus: bool,
}

/// 拍の音を作る途中。
#[derive(Clone, Debug, PartialEq, Save)]
pub(crate) struct Mixing {
    /// 番の残っている声 (後ろから進める)。
    #[save(1)]
    sources: Vec<VoiceId>,
    /// 入力を足し合わせる混ぜる声 (段の順)。
    #[save(2)]
    buses: Vec<Bus>,
    /// 次に進める混ぜる声。
    #[save(3)]
    next: u32,
    /// 出来た音。
    #[save(4)]
    pieces: Vec<Piece>,
    /// 効果に通している声。
    #[save(5)]
    work: Option<Work>,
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
            let mut reached = take(waiting, send.to()).absent(Absent::NotFound, Reached { stage, voice: send.to(), gains: Vec::new() });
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
        let Some(found) = self.voice(voice) else { return Ok((Vec::new(), false)) };
        let Some(source) = found.source() else { return Ok((Vec::new(), false)) };
        let rate = source.format().rate();
        let converted = source.ratio() != Ratio::ONE || self.converts(found, rate);
        let sounding = (found.flags() & USE_FILTER != 0 && found.filter().sounds()) || found.sends().iter().any(|send| send.filtering() == SendFiltering::With && send.filter().sounds());
        if converted {
            if sounding && self.loud {
                return Err(Fault::FilteredSound);
            }
            // 効果のある混ぜる声は、変換の要る標本を足し合わせられない。
            if found.sends().iter().filter_map(|send| self.voice(send.to())).any(|target| !target.rack().is_empty()) {
                return Err(Fault::ConvertedEffect);
            }
            return Ok((vec![Branch { only: None, samples: taken }], true));
        }
        if sounding {
            self.fill(voice, rate, &mut taken);
        }
        Ok((self.shaped(voice, taken), false))
    }

    /// `samples` を、声 `voice` の周波数 `rate` の一拍の長さまで 0 で埋める。
    fn fill(&self, voice: VoiceId, rate: Rate, samples: &mut Vec<f32>) {
        let Some(found) = self.voice(voice) else { return };
        let whole = usize::clamped(self.quantum.frames(rate).0).saturating_mul(width(found));
        if samples.len() < whole {
            samples.resize(whole, 0.0);
        }
    }

    /// 声 `found` の周波数 `rate` の標本が、送り先で周波数の変換を受けるか。
    fn converts(&self, found: &Voice, rate: Rate) -> bool {
        found.sends().iter().filter_map(|send| self.voice(send.to())).any(|target| target.rate() != rate)
    }

    /// 声 `voice` の標本に声のフィルタと送りのフィルタを掛け、送りの枝に分ける。
    fn shaped(&mut self, voice: VoiceId, mut samples: Vec<f32>) -> Vec<Branch> {
        self.filtered(voice, &mut samples);
        self.branched(voice, samples)
    }

    /// 声 `voice` の標本に声のフィルタを掛ける。
    fn filtered(&mut self, voice: VoiceId, samples: &mut [f32]) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        let columns = width(found);
        if found.flags & USE_FILTER != 0 {
            found.filter.run(&mut found.memory, columns, samples);
        }
    }

    /// 声 `voice` の標本に送りのフィルタを掛け、送りの枝に分ける。
    fn branched(&mut self, voice: VoiceId, samples: Vec<f32>) -> Vec<Branch> {
        let Some(found) = self.voices.get_mut(&voice) else { return Vec::new() };
        let columns = width(found);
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
                if self.unaddable(route, (rate, ratio), buses) {
                    return Err(Fault::ConvertedEffect);
                }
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

    /// 周波数 `rate` と速さ `ratio` の音が、`route` で行き着く声へ送れないか。効果のある声の入力は、その声の周波数の標本を足し合わせて
    /// 作るので、変換の要る音と、足し合わせる所 (`buses`) の無い音は送れない。
    fn unaddable(&self, route: &Route, (rate, ratio): (Rate, Ratio), buses: &[Bus]) -> bool {
        for arrival in &route.arrivals {
            let Some(found) = self.voice(arrival.sink) else { continue };
            if !found.rack().is_empty() && (found.rate() != rate || ratio != Ratio::ONE || !buses.iter().any(|bus| bus.voice == arrival.sink)) {
                return true;
            }
        }
        false
    }

    /// 入力を足し合わせる混ぜる声 (効果があるか、フィルタを使えて周波数の変換を受けないもの) と、効果のある主の声を、段の順に並べる。
    fn buses(&self) -> Result<Vec<Bus>, Fault> {
        let mut staged = Vec::new();
        for voice in self.made.iter().rev() {
            let Some(found) = self.voice(*voice) else { continue };
            let Kind::Submix { stage } = found.kind() else { continue };
            let usable = found.flags() & USE_FILTER != 0 || found.sends().iter().any(|send| send.filtering() == SendFiltering::With);
            let racked = !found.rack().is_empty();
            if racked && self.converts(found, found.rate()) {
                return Err(Fault::ConvertedEffect);
            }
            if racked || (usable && !self.converts(found, found.rate())) {
                let whole = usize::clamped(self.quantum.frames(found.rate()).0).saturating_mul(width(found));
                staged.push((*stage, Bus { voice: *voice, input: vec![0.0; whole], fed: false }));
            }
        }
        staged.sort_by_key(|(stage, _)| *stage);
        if let Some((master, found)) = self.master().and_then(|master| Some((master, self.voice(master)?))).filter(|(_, found)| !found.rack().is_empty()) {
            let whole = usize::clamped(self.quantum.frames(found.rate()).0).saturating_mul(width(found));
            staged.push((u32::MAX, Bus { voice: master, input: vec![0.0; whole], fed: false }));
        }
        Ok(staged.into_iter().map(|(_, bus)| bus).collect())
    }

    /// ソース声の番が全て終わった後で、混ぜる声の番を終えて、使った標本の音を作り始める。
    ///
    /// 足し合わせる順は、後に作ったソース声から順、その後に段の順の混ぜる声 (同じ段は後に作った声から)。単精度の和は順で変わる
    /// (guest/xaudiosub.golden の late と paired)。
    pub(crate) fn mixing(&mut self) -> Result<Mixing, Fault> {
        for voice in self.voices.values_mut() {
            if voice.source().is_none() {
                voice.finish_turn();
            }
        }
        Ok(Mixing { sources: self.made.clone(), buses: self.buses()?, next: 0, pieces: Vec::new(), work: None })
    }

    /// 音を作る。効果に音を通す所まで来たら、その頼みを返す。全て作り終えたら `None`。
    pub(crate) fn mix(&mut self, mixing: &mut Mixing) -> Result<Option<Job>, Fault> {
        loop {
            if let Some(work) = mixing.work.take() {
                if !work.done {
                    let job = work.job.clone();
                    mixing.work = Some(work);
                    return Ok(Some(job));
                }
                self.proceed(mixing, work)?;
                continue;
            }
            if let Some(voice) = mixing.sources.pop() {
                self.source_turn(mixing, voice)?;
                continue;
            }
            let at = usize::clamped(mixing.next);
            let Some(bus) = mixing.buses.get_mut(at) else { return Ok(None) };
            let (voice, fed) = (bus.voice, bus.fed);
            let samples = std::mem::take(&mut bus.input);
            mixing.next = mixing.next.saturating_add(1);
            self.bus_turn(mixing, voice, (samples, fed))?;
        }
    }

    /// 声 `voice` の番: ソース声なら、使った標本を効果に通し始めるか、送る。
    fn source_turn(&mut self, mixing: &mut Mixing, voice: VoiceId) -> Result<(), Fault> {
        let Some(source) = self.voices.get_mut(&voice).and_then(Voice::source_mut) else {
            if !mixing.buses.iter().any(|bus| bus.voice == voice) {
                self.starve(voice);
            }
            return Ok(());
        };
        let taken = std::mem::take(&mut source.taken);
        let (rate, ratio, running) = (source.format().rate(), source.ratio(), source.running);
        let racked = self.voice(voice).is_some_and(|found| !found.rack().is_empty());
        if racked && running {
            let converted = ratio != Ratio::ONE || self.voice(voice).is_some_and(|found| self.converts(found, rate));
            if converted {
                return Err(Fault::ConvertedEffect);
            }
            let silent = taken.is_empty();
            let mut samples = taken;
            self.fill(voice, rate, &mut samples);
            self.filtered(voice, &mut samples);
            self.begin(mixing, (voice, samples, silent), false);
            return Ok(());
        }
        if taken.is_empty() {
            self.starve(voice);
            return Ok(());
        }
        let (branches, converted) = self.taken(voice, taken)?;
        // 周波数の変換を受ける標本は足し合わせられないので、混ぜる声を通り抜ける。音を変えるフィルタがあれば `emit` が拒む。
        let mut buses = std::mem::take(&mut mixing.buses);
        let into: &mut [Bus] = if converted { &mut [] } else { &mut buses };
        let piece = self.emit(voice, &branches, rate, ratio, into)?;
        mixing.buses = buses;
        mixing.pieces.extend(piece);
        Ok(())
    }

    /// 混ぜる声 `voice` の番。効果があれば、入力が無くても通す。
    fn bus_turn(&mut self, mixing: &mut Mixing, voice: VoiceId, (mut samples, fed): (Vec<f32>, bool)) -> Result<(), Fault> {
        let Some(found) = self.voice(voice) else { return Ok(()) };
        let racked = !found.rack().is_empty();
        if !fed && !racked {
            self.starve(voice);
            return Ok(());
        }
        self.filtered(voice, &mut samples);
        if racked {
            self.begin(mixing, (voice, samples, !fed), true);
            return Ok(());
        }
        self.send_bus(mixing, voice, samples)
    }

    /// 混ぜる声 `voice` の標本を送る。
    fn send_bus(&mut self, mixing: &mut Mixing, voice: VoiceId, samples: Vec<f32>) -> Result<(), Fault> {
        let Some(found) = self.voice(voice) else { return Ok(()) };
        let (rate, channels) = (found.rate(), found.channels());
        // 主の声には送り先が無い。効果を通した標本が、そのまま出る音になる。
        if matches!(found.kind(), Kind::Master) {
            mixing.pieces.push(Piece { voice, rate, channels, ratio: Ratio::ONE, samples });
            return Ok(());
        }
        let branches = self.branched(voice, samples);
        // 送り先は必ず上の段なので、下の段の混ぜる声には足されない。
        let mut buses = std::mem::take(&mut mixing.buses);
        let piece = self.emit(voice, &branches, rate, Ratio::ONE, &mut buses)?;
        mixing.buses = buses;
        mixing.pieces.extend(piece);
        Ok(())
    }

    /// 声の効果の列の初めの効果に、標本を通す頼みを置く。
    fn begin(&mut self, mixing: &mut Mixing, (voice, samples, silent): (VoiceId, Vec<f32>, bool), bus: bool) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        mixing.work = found.rack.job(voice, 0, samples, silent).map(|job| Work { job, done: false, bus });
    }

    /// 結果を受けた効果の次の効果へ進むか、列を通した標本を送る。
    fn proceed(&mut self, mixing: &mut Mixing, work: Work) -> Result<(), Fault> {
        let Work { job, bus, .. } = work;
        let Job { voice, at, samples, silent, .. } = job;
        let next = self.voices.get_mut(&voice).and_then(|found| {
            let next = at.saturating_add(1);
            found.rack.effect(next).map(|_| found.rack.job(voice, next, samples.clone(), silent))
        });
        if let Some(job) = next.flatten() {
            mixing.work = Some(Work { job, done: false, bus });
            return Ok(());
        }
        // 無音の印の付いた出力は、送り先の入力にならない。送り先の効果も無音の印を受ける (guest/xaudiofx.golden の both と forced)。
        if silent {
            return Ok(());
        }
        self.loud |= samples.iter().any(|sample| *sample != 0.0);
        if bus {
            return self.send_bus(mixing, voice, samples);
        }
        let Some(source) = self.voice(voice).and_then(Voice::source) else { return Ok(()) };
        let (rate, ratio) = (source.format().rate(), source.ratio());
        let branches = self.branched(voice, samples);
        let mut buses = std::mem::take(&mut mixing.buses);
        let piece = self.emit(voice, &branches, rate, ratio, &mut buses)?;
        mixing.buses = buses;
        mixing.pieces.extend(piece);
        Ok(())
    }
}
