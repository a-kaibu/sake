//! 声の追加、削除と、送り先の組み替え。

use sake_num::{Absent, OrAbsent as _};
use crate::blend::Blend;
use crate::levels::Matrix;
use crate::quantum::PassNumber;
use crate::rack::Rack;
use crate::units::Rate;
use crate::voice::{Filter, Kind, Send, SendFiltering, Voice, VoiceId};
use super::*;

impl Engine {
    /// 送り先の列を確かめて、送り始めの送りを作る。`asked` が `None` なら主の声だけ。
    ///
    /// # Errors
    /// 主の声が無い、空の列、低い段かソース声への送り、同じ声への二つの送り、周波数の違う声への送り、周波数を変えられない声と違う周波数は
    /// [`SendsError::Refused`]。このエンジンに無い声は [`SendsError::NotVoice`]。
    pub fn sends(&self, sender: Sender, asked: Option<&[Target]>) -> Result<Vec<Send>, SendsError> {
        let master = self.master.ok_or(SendsError::Refused)?;
        let only = [Target { to: master, filtering: SendFiltering::Without }];
        let asked = asked.absent(Absent::Omitted, &only);
        if asked.is_empty() {
            return Err(SendsError::Refused);
        }
        let mut sends: Vec<Send> = Vec::new();
        let mut rate = sender.fixed;
        for target in asked {
            let found = self.voices.get(&target.to).ok_or(SendsError::NotVoice)?;
            let stage = match found.kind {
                Kind::Source(_) => return Err(SendsError::Refused),
                Kind::Submix { stage } => Some(stage),
                Kind::Master => None,
            };
            if !climbs(sender.stage, stage) || rate.is_some_and(|rate| rate != found.rate) || sends.iter().any(|send| send.to == target.to) {
                return Err(SendsError::Refused);
            }
            rate = Some(found.rate);
            let matrix = match sender.speakers {
                crate::format::Speakers::Usual => Matrix::default_for(sender.channels, found.channels),
                crate::format::Speakers::Chosen => None,
            };
            sends.push(Send { to: target.to, filtering: target.filtering, matrix, filter: Filter::FIRST, next_filter: None, blend: Blend::default(), memory: Vec::new() });
        }
        Ok(sends)
    }

    /// 声 `voice` の全ての送りに、今の音量で作った初めの音量を置く。
    pub(super) fn prepare(&mut self, voice: VoiceId) {
        let Some(found) = self.voices.get(&voice) else { return };
        let made: Vec<Option<Vec<f32>>> = found.sends.iter().map(|send| found.blended(send, self.voices.get(&send.to)?)).collect();
        if let Some(found) = self.voices.get_mut(&voice) {
            for (send, gains) in found.sends.iter_mut().zip(made) {
                send.blend = Blend::first(gains);
            }
        }
    }

    /// 作った声を足す。主の声を足すと、時刻 `now` から拍を数え始める。
    pub fn add(&mut self, voice: VoiceId, made: Voice, now: Time) {
        self.catch_up(now);
        if matches!(made.kind, Kind::Master) {
            self.master = Some(voice);
            self.clock = Some(Clock { start: now, next: PassNumber(1) });
        }
        self.voices.insert(voice, made);
        self.made.push(voice);
        self.prepare(voice);
    }

    /// 声の効果の列を入れ替える。拍の途中では呼ばない。
    pub fn seat(&mut self, voice: VoiceId, rack: Rack) {
        if let Some(found) = self.voices.get_mut(&voice) {
            found.rack = rack;
        }
    }

    /// 全ての声から効果の列を外す。
    pub fn unseat(&mut self) {
        for voice in self.voices.values_mut() {
            voice.rack = Rack::default();
        }
    }

    /// 声を片付ける (DestroyVoice)。
    pub fn remove(&mut self, voice: VoiceId) -> Option<Voice> {
        let gone = self.voices.remove(&voice)?;
        self.made.retain(|made| *made != voice);
        self.deferred.retain(|entry| entry.voice != voice);
        self.orders.retain(|order| order.voice != voice);
        if self.master == Some(voice) {
            self.master = None;
            self.clock = None;
        }
        Some(gone)
    }

    /// 声の送りを替える (SetOutputVoices)。行列とフィルタは初めに戻り、前の送りへの変更は行わない。
    pub fn set_sends(&mut self, voice: VoiceId, sends: Vec<Send>, now: Time) {
        self.catch_up(now);
        let Some(found) = self.voices.get_mut(&voice) else { return };
        found.sends = sends;
        for entry in &mut self.deferred {
            if entry.voice == voice {
                entry.change.unlink();
            }
        }
        for order in &mut self.orders {
            if order.voice == voice {
                order.change.unlink();
            }
        }
        self.prepare(voice);
    }

    /// ソース声の周波数を替える (SetSourceSampleRate)。
    pub fn set_source_rate(&mut self, voice: VoiceId, rate: Rate) {
        let Some(found) = self.voices.get_mut(&voice) else { return };
        if let Some(source) = found.source_mut() {
            source.format = source.format.at_rate(rate);
            found.rate = rate;
        }
    }
}
