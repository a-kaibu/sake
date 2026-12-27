//! 声の出力を整え、送り先ごとの枝にして足す。

use sake_num::{Absent, Clamped, OrAbsent as _};
use sake_raster::single::nearest_f32;
use crate::engine::Engine;
use crate::units::{Rate, Ratio};
use crate::voice::{Kind, SendFiltering, USE_FILTER, Voice, VoiceId};
use super::*;

impl Engine {
    /// 声 `voice` の各チャンネルが、`moment` に主の声と `buses` の各チャンネルへ届く音量。`only` があれば、声の送りはその番号の
    /// ものだけを通る。声の自分のフィルタと送りのフィルタは、標本に先に掛けてある ([`Engine::shaped`])。
    pub(super) fn route(&self, voice: VoiceId, only: Option<usize>, buses: &[Bus], moment: Moment) -> Result<Option<Route>, Fault> {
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
    pub(super) fn spread(&self, found: &Voice, leg: Leg, carried: &[f32], columns: usize, moment: Moment, waiting: &mut Vec<Reached>) -> Result<(bool, bool), Fault> {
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

    /// ソース声 `voice` の出す標本 `taken` (周波数 `rate`) を、送りの枝に分ける。
    ///
    /// フィルタは、周波数の変換の後の標本に掛かる。標本が拍の途中で尽きたら、残りは 0 を通した出力が鳴る
    /// (guest/xaudiofmix.golden の ring)。
    pub(super) fn taken(&mut self, voice: VoiceId, mut taken: Vec<f32>, rate: Rate) -> Vec<Branch> {
        let Some(found) = self.voice(voice) else { return Vec::new() };
        let sounding = (found.flags() & USE_FILTER != 0 && found.filter().sounds()) || found.sends().iter().any(|send| send.filtering() == SendFiltering::With && send.filter().sounds());
        if sounding {
            self.fill(voice, rate, &mut taken);
        }
        self.shaped(voice, taken)
    }

    /// ソース声の出す標本の周波数: 送り先の周波数。送り先が無ければ声の周波数。
    pub(super) fn heard_rate(&self, voice: VoiceId) -> Option<Rate> {
        let found = self.voice(voice)?;
        let target = found.sends().first().and_then(|send| self.voice(send.to())).map(Voice::rate);
        target.or_else(|| found.source().map(|source| source.format().rate()))
    }

    /// `samples` を、声 `voice` の周波数 `rate` の一拍の長さまで 0 で埋める。
    pub(super) fn fill(&self, voice: VoiceId, rate: Rate, samples: &mut Vec<f32>) {
        let Some(found) = self.voice(voice) else { return };
        let whole = usize::clamped(self.quantum.frames(rate).0).saturating_mul(width(found));
        if samples.len() < whole {
            samples.resize(whole, 0.0);
        }
    }

    /// 声 `found` の周波数 `rate` の標本が、送り先で周波数の変換を受けるか。
    pub(super) fn converts(&self, found: &Voice, rate: Rate) -> bool {
        found.sends().iter().filter_map(|send| self.voice(send.to())).any(|target| target.rate() != rate)
    }

    /// 声 `voice` の標本に声のフィルタと送りのフィルタを掛け、送りの枝に分ける。
    pub(super) fn shaped(&mut self, voice: VoiceId, mut samples: Vec<f32>) -> Vec<Branch> {
        self.filtered(voice, &mut samples);
        self.branched(voice, samples)
    }

    /// 声 `voice` の標本に声のフィルタを掛ける。
    pub(super) fn filtered(&mut self, voice: VoiceId, samples: &mut [f32]) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        let columns = width(found);
        if found.flags & USE_FILTER != 0 {
            found.filter.run(&mut found.memory, columns, samples);
        }
    }

    /// 声 `voice` の標本に送りのフィルタを掛け、送りの枝に分ける。
    pub(super) fn branched(&mut self, voice: VoiceId, samples: Vec<f32>) -> Vec<Branch> {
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
    pub(super) fn starve(&mut self, voice: VoiceId) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if found.source().is_none_or(|source| source.running) {
            found.memory.clear();
            for send in &mut found.sends {
                send.memory.clear();
            }
        }
    }

    /// 声 `voice` の枝ごとの標本に音量を掛けて、`buses` の入力へ足し、主の声へ届く分を返す。
    pub(super) fn emit(&self, voice: VoiceId, branches: &[Branch], rate: Rate, ratio: Ratio, buses: &mut [Bus]) -> Result<Option<Piece>, Fault> {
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
    pub(super) fn unaddable(&self, route: &Route, (rate, ratio): (Rate, Ratio), buses: &[Bus]) -> bool {
        for arrival in &route.arrivals {
            let Some(found) = self.voice(arrival.sink) else { continue };
            if !found.rack().is_empty() && (found.rate() != rate || ratio != Ratio::ONE || !buses.iter().any(|bus| bus.voice == arrival.sink)) {
                return true;
            }
        }
        false
    }

    /// 入力を足し合わせる混ぜる声 (効果があるか、フィルタを使えて周波数の変換を受けないもの) と、効果のある主の声を、段の順に並べる。
    pub(super) fn buses(&self) -> Result<Vec<Bus>, Fault> {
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
}
