//! 模型の声と送り先を作る。

use crate::model::Link;
use crate::model::Modeled;
use crate::model::Pair;
use crate::model::Sounding;
use crate::model::lost;
use crate::model::mono;
use crate::model::one;
use crate::script::MASTER;
use crate::script::VOICES;
use proptest::prelude::*;
use sake_xaudio2_core::engine::{Engine, Idling, Sender, SendsError, Target, Time};
use sake_xaudio2_core::quantum::Quantum;
use sake_xaudio2_core::units::{Rate, Ratio};
use sake_xaudio2_core::voice::{Kind, Listener, Send, SendFiltering, Source, Voice, VoiceId};
use std::collections::{BTreeMap, VecDeque};

impl Pair {
    pub(super) fn new() -> Option<Pair> {
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Stops);
        engine.add(VoiceId(MASTER), Voice::new(0, one()?, Rate::DEFAULT, Vec::new(), Kind::Master), Time(0));
        let master = Modeled { source: None, stage: None, links: Vec::new(), volume: 1.0, level: 1.0 };
        Some(Pair { engine, now: Time(0), voices: BTreeMap::from([(MASTER, master)]), made: vec![MASTER], orders: VecDeque::new(), deferred: Vec::new(), listeners: Vec::new(), halted: false, asleep: false, inside: VecDeque::new(), values: Vec::new(), passes: 0 })
    }

    /// 今ある声の、`at` 番目 (一周して数える)。
    pub(super) fn pick(&self, at: usize) -> u32 {
        at.checked_rem(self.made.len()).and_then(|at| self.made.get(at)).copied().unwrap_or(MASTER)
    }

    pub(super) fn sounding(&mut self, voice: u32) -> Option<&mut Sounding> {
        self.voices.get_mut(&voice)?.source.as_mut()
    }

    /// 送り先 `targets` (空なら既定) を頼み、模型の答えと比べる。7 番目の送り先は無い声。
    pub(super) fn sends(&self, stage: Option<u32>, targets: &[usize]) -> Result<Option<(Vec<Send>, Vec<u32>)>, TestCaseError> {
        let Some(channels) = one() else { return Err(lost("1 チャンネル")) };
        let asked: Vec<u32> = targets.iter().map(|at| if *at == 7 { u32::MAX } else { self.pick(*at) }).collect();
        let sender = Sender { stage, channels, speakers: sake_xaudio2_core::format::Speakers::Usual, fixed: None };
        let list: Vec<Target> = asked.iter().map(|to| Target { to: VoiceId(*to), filtering: SendFiltering::Without }).collect();
        let answer = self.engine.sends(sender, if asked.is_empty() { None } else { Some(&list) });
        // 断る理由は、初めに合わない送り先のもの。
        let wrong = asked.iter().enumerate().find_map(|(at, to)| {
            let Some(target) = self.voices.get(to) else { return Some(SendsError::NotVoice) };
            let climbs = target.source.is_none() && (*to == MASTER || stage.is_none_or(|from| target.stage.is_some_and(|to| from < to)));
            let twice = asked.iter().take(at).any(|other| other == to);
            (!climbs || twice).then_some(SendsError::Refused)
        });
        prop_assert_eq!(answer.as_ref().err().copied(), wrong);
        prop_assert_eq!(self.engine.sends(sender, Some(&[])).err(), Some(SendsError::Refused));
        Ok(answer.ok().map(|sends| (sends, if asked.is_empty() { vec![MASTER] } else { asked })))
    }

    /// `from` から `to` への、今の音量。
    pub(super) fn gain(&self, from: u32, to: u32) -> Option<f32> {
        let (sender, target) = (self.voices.get(&from)?, self.voices.get(&to)?);
        let own = if sender.source.is_some() { sender.volume } else { 1.0 };
        let link = sender.links.iter().find(|link| link.to == to)?;
        Some(sender.level * own * link.matrix * target.volume)
    }

    pub(super) fn link(&mut self, voice: u32, targets: &[u32]) {
        let links: Vec<Link> = targets.iter().map(|to| Link { to: *to, matrix: 1.0, waiting: None, used: 0.0 }).collect();
        if let Some(found) = self.voices.get_mut(&voice) {
            found.links = links;
        }
        for to in targets {
            let gain = self.gain(voice, *to);
            self.waiting(voice, *to, gain);
        }
    }

    pub(super) fn waiting(&mut self, voice: u32, to: u32, gain: Option<f32>) {
        if let Some(link) = self.voices.get_mut(&voice).and_then(|found| found.links.iter_mut().find(|link| link.to == to)) {
            link.waiting = gain;
        }
    }

    pub(super) fn make(&mut self, source: Option<Sounding>, stage: Option<u32>, targets: &[usize]) -> Result<(), TestCaseError> {
        let Some((sends, to)) = self.sends(stage, targets)? else { return Ok(()) };
        let (Some(format), Some(channels)) = (mono(), one()) else { return Err(lost("形式")) };
        let id = self.made.iter().max().copied().unwrap_or(MASTER).saturating_add(1);
        let kind = match (&source, stage) {
            (Some(source), _) => Kind::Source(Box::new(Source::new(format, Ratio::ONE, (!source.silent).then_some(Listener(id.saturating_add(VOICES)))))),
            (None, stage) => Kind::Submix { stage: stage.unwrap_or(0) },
        };
        self.engine.add(VoiceId(id), Voice::new(0, channels, Rate::DEFAULT, sends, kind), self.now);
        self.voices.insert(id, Modeled { source, stage, links: Vec::new(), volume: 1.0, level: 1.0 });
        self.made.push(id);
        self.link(id, &to);
        Ok(())
    }
}
