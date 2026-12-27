//! 拍で使った標本を効果に通し、主の声まで届く音量を掛ける。
//!
//! 掛かる順は、ソース声が 周波数の変換、フィルタ、効果、音量と行列、混ぜる声が 入力の音量、フィルタ、効果、行列 (guest/xaudiofx.golden の
//! 前の測定)。
//!
//! 流れは主の声のチャンネルの数の単精度。ソース声の周波数と比の変換はここで行い ([`crate::resample`])、流れの周波数は出力先のもの。
//! 周波数の違う混ぜる声の変換と、流れどうしの足し合わせはホストが行う。音量が変わった拍では、Windows と同じく、混ぜる段ごとに、前の拍の音量から 1 ミリ秒の間に真っすぐ変える
//! (guest/xaudiomix.golden)。
//!
//! フィルタを使える混ぜる声 ([`Bus`]) は、入力をここで足し合わせてからフィルタを掛け、その声の流れとして渡す
//! (guest/xaudiosub.golden)。

mod branches;
mod bus;
use self::bus::{Arrival, Route, Bus, Work, Moment, Reached, Leg, Branch, take, take_lowest, add_at, bus_of, width, identity, add_product};
pub(super) use self::bus::{Mixing};
use sake_num::Clamped;
use sake_save::Save;

use crate::engine::Engine;
use crate::rack::Job;
use crate::units::{Channels, Rate, Ratio};
use crate::voice::{Kind, Voice, VoiceId};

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
    /// 周波数の変換を受ける混ぜる声の効果と、効果のある声へ変換の要る音を送る形。
    ConvertedEffect,
}

impl Engine {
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
        let running = source.running;
        let Some(rate) = self.heard_rate(voice) else { return Ok(()) };
        let racked = self.voice(voice).is_some_and(|found| !found.rack().is_empty());
        if racked && running {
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
        let branches = self.taken(voice, taken, rate);
        self.deliver(mixing, voice, &branches, rate)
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
        self.deliver(mixing, voice, &branches, rate)
    }

    /// 声 `voice` の枝を、混ぜる声の入力と流れに分けて送る。
    fn deliver(&self, mixing: &mut Mixing, voice: VoiceId, branches: &[Branch], rate: Rate) -> Result<(), Fault> {
        let mut buses = std::mem::take(&mut mixing.buses);
        let piece = self.emit(voice, branches, rate, Ratio::ONE, &mut buses)?;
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
        let Some(rate) = self.heard_rate(voice).filter(|_| self.voice(voice).is_some_and(|found| found.source().is_some())) else { return Ok(()) };
        let branches = self.branched(voice, samples);
        self.deliver(mixing, voice, &branches, rate)
    }
}
