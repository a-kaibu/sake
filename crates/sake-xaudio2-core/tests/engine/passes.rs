//! 一回の拍を模型と本物で進めて、見えるものを比べる。

use crate::model::Pair;
use crate::model::Sounding;
use crate::model::Waiting;
use crate::model::lost;
use crate::script::ENDLESS;
use crate::script::MASTER;
use crate::script::NEED;
use crate::script::PASS;
use crate::script::SETTLED;
use crate::script::VOICES;
use proptest::prelude::*;
use sake_xaudio2_core::engine::{Caller, Census, Idle, Time};
use sake_xaudio2_core::pass::{Notice, Step, Tell};
use sake_xaudio2_core::queue::SourceQueue;
use sake_xaudio2_core::units::{Context, Frames};
use sake_xaudio2_core::voice::{Listener, Source, Voice, VoiceId};

impl Pair {
    /// 知らせか音か終わりまで進める。標本は頼まれた通りに渡す。
    pub(super) fn step(&mut self) -> Result<Step, TestCaseError> {
        loop {
            match self.engine.step() {
                Ok(Step::Read { voice, at, bytes }) => {
                    let value = usize::try_from(at.0 >> 16).ok().and_then(|context| self.values.get(context)).copied();
                    let (Some(value), Ok(count)) = (value, usize::try_from(bytes / 4)) else { return Err(lost("無いバッファ")) };
                    prop_assert!(self.engine.took(voice, &value.to_le_bytes().repeat(count)).is_ok());
                }
                Ok(step) => return Ok(step),
                Err(fault) => return Err(lost(&format!("{fault:?}"))),
            }
        }
    }

    pub(super) fn told(&mut self, listener: u32, notice: Notice) -> Result<(), TestCaseError> {
        let step = self.step()?;
        prop_assert_eq!(step, Step::Tell(Tell { listener: Listener(listener), notice }));
        Ok(())
    }

    /// 知らせの中で頼むことを一つ行う。
    pub(super) fn hook(&mut self) -> Result<(), TestCaseError> {
        match self.inside.pop_front() {
            Some(action) => self.perform(&action, Caller::Sound),
            None => Ok(()),
        }
    }

    /// 模型の声が一回の番で出す知らせと、使った標本の値。
    pub(super) fn turn(source: &mut Sounding) -> (Vec<Notice>, Vec<f32>) {
        let (mut notices, mut samples, mut left) = (Vec::new(), Vec::new(), NEED);
        while source.joined != 0 && let Some(front) = source.queue.first_mut() {
            let context = Context(front.context);
            if front.begun && front.at >= front.frames {
                if front.loops != 0 {
                    front.loops = if front.loops == ENDLESS { ENDLESS } else { front.loops.saturating_sub(1) };
                    front.at = 0;
                    notices.push(Notice::LoopEnd(context));
                    continue;
                }
                notices.push(Notice::BufferEnd(context));
                if front.last {
                    notices.push(Notice::StreamEnd);
                }
                source.queue.remove(0);
                source.joined = source.joined.saturating_sub(1);
                continue;
            }
            if left == 0 {
                break;
            }
            if !front.begun {
                front.begun = true;
                notices.push(Notice::BufferStart(context));
            }
            let frames = left.min(front.frames.saturating_sub(front.at));
            front.at = front.at.saturating_add(frames);
            left = left.saturating_sub(frames);
            samples.extend((0..frames).map(|_| front.value));
        }
        notices.push(Notice::VoiceCloses);
        (notices, samples)
    }

    /// 声から主の声まで届く音量。
    pub(super) fn reach(&self, voice: u32) -> f32 {
        if voice == MASTER { 1.0 } else { self.voices.get(&voice).into_iter().flat_map(|found| &found.links).map(|link| link.used * self.reach(link.to)).sum() }
    }

    /// 一回の拍を、初めから終わりまで突き合わせる。
    pub(super) fn pass(&mut self) -> Result<(), TestCaseError> {
        let listeners = self.listeners.clone();
        for listener in &listeners {
            self.told(*listener, Notice::PassOpens)?;
            self.hook()?;
        }
        for _ in 0..self.orders.len() {
            let Some((voice, op)) = self.orders.front().copied() else { break };
            // 掃き出しの知らせの中で頼んだことも、続きの掃き出しに効く。
            while let Some(tell) = self.told_by(voice, op) {
                self.told(tell.listener.0, tell.notice)?;
                self.hook()?;
            }
            self.orders.pop_front();
        }
        let mut sounds = Vec::new();
        for voice in self.made.clone().into_iter().rev() {
            let Some(source) = self.sounding(voice).filter(|source| source.running) else { continue };
            let silent = source.silent;
            if !silent {
                let ready = source.queue.iter().take(source.joined).map(Waiting::rest).fold(0, u32::saturating_add);
                self.told(voice.saturating_add(VOICES), Notice::VoiceOpens(NEED.saturating_sub(ready).saturating_mul(4)))?;
                self.hook()?;
            }
            let Some(source) = self.sounding(voice) else { return Err(lost("消えた声")) };
            let (notices, samples) = Pair::turn(source);
            for notice in notices.into_iter().filter(|_| !silent) {
                self.told(voice.saturating_add(VOICES), notice)?;
            }
            if let Some(found) = self.voices.get_mut(&voice) {
                found.settle();
            }
            if !samples.is_empty() {
                sounds.push((voice, samples));
            }
        }
        for found in self.voices.values_mut().filter(|found| found.source.is_none()) {
            found.settle();
        }
        if !sounds.is_empty() {
            let Step::Play(pieces) = self.step()? else { return Err(lost("鳴らない拍")) };
            prop_assert_eq!(pieces.iter().map(|piece| piece.voice.0).collect::<Vec<_>>(), sounds.iter().map(|(voice, _)| *voice).collect::<Vec<_>>());
            for (piece, (voice, samples)) in pieces.iter().zip(&sounds) {
                prop_assert_eq!(piece.samples.len(), samples.len());
                let gain = self.reach(*voice);
                for (got, value) in piece.samples.iter().zip(samples).skip(SETTLED) {
                    prop_assert!((got - value * gain).abs() < 1e-4 * (1.0 + gain), "声 {} の {} は {}", voice, got, value * gain);
                }
            }
        }
        for listener in &listeners {
            self.told(*listener, Notice::PassCloses)?;
        }
        prop_assert_eq!(self.step()?, Step::Rest);
        prop_assert!(!self.engine.passing());
        Ok(())
    }

    /// 時を `wait` 進めてから、一回拍を回すか眠る。
    pub(super) fn drive(&mut self, wait: u64) -> Result<(), TestCaseError> {
        self.now = Time(self.now.0.saturating_add(wait));
        // 起こされて Ready、次の時刻で Until、その時刻で Ready の、多くても三回で拍になる。
        for _ in 0..3 {
            let sleeps = self.halted || self.quiet();
            match self.engine.idle(self.now) {
                Idle::Sleep => {
                    prop_assert!(sleeps);
                    self.asleep = true;
                    return Ok(());
                }
                Idle::Until(due) => {
                    prop_assert!(!sleeps);
                    // 次の拍は、今より後の一番早い拍の時刻。
                    prop_assert_eq!(due.0, (self.now.0 / PASS).saturating_add(1).saturating_mul(PASS));
                    self.now = due;
                }
                Idle::Ready => {
                    prop_assert!(!sleeps);
                    prop_assert_eq!(self.engine.passing(), !self.asleep);
                    if self.asleep {
                        self.asleep = false;
                        continue;
                    }
                    self.passes = self.passes.saturating_add(1);
                    prop_assert!(self.passes <= self.now.0 / PASS, "拍は時刻より先に進まない");
                    return self.pass();
                }
            }
        }
        Err(lost("回らない拍"))
    }

    /// 今の様子を数えた数と、待っているバッファを比べる。
    pub(super) fn look(&self) -> Result<(), TestCaseError> {
        let mut fed: Vec<u32> = Vec::new();
        let mut census = Census { latency: Frames(NEED), ..Census::default() };
        for (voice, found) in &self.voices {
            let Some(source) = &found.source else { continue };
            census.sources = census.sources.saturating_add(1);
            if source.running && !source.queue.is_empty() {
                census.active = census.active.saturating_add(1);
                fed.push(*voice);
            }
            let real = self.engine.voice(VoiceId(*voice)).and_then(Voice::source).map(Source::queue);
            let front = source.queue.first().map_or(0, |front| front.context);
            prop_assert_eq!(real.map(|queue| (usize::try_from(queue.queued()).ok(), queue.current())), Some((Some(source.queue.len()), Context(front))));
            prop_assert_eq!(real.map(SourceQueue::starved), Some(source.queue.is_empty()));
        }
        // 鳴っている声から、送りをたどって届く声の全て。
        for _ in 0..self.made.len() {
            let next: Vec<u32> = fed.iter().flat_map(|voice| self.outward(*voice)).map(|(_, to)| to).filter(|to| !fed.contains(to)).collect();
            fed.extend(next);
            fed.sort_unstable();
            fed.dedup();
        }
        census.submixes = fed.iter().filter(|voice| self.voices.get(voice).is_some_and(|found| found.stage.is_some())).count();
        census.matrices = fed.iter().map(|voice| self.outward(*voice).len()).sum();
        prop_assert_eq!(self.engine.census(), census);
        prop_assert_eq!(self.engine.quiet(), self.quiet());
        Ok(())
    }
}
