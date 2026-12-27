//! エンジンの時計: 始める、止める、眠る、起きる。

use sake_num::{Absent, OrAbsent as _};
use crate::pass::Pass;
use crate::quantum::{Elapsed, PassNumber};
use crate::units::Frames;
use crate::voice::{Kind, Voice, VoiceId};
use super::*;

impl Engine {
    /// 次の拍で、アプリに見えることも、値を変えることも、鳴らすこともないか。
    #[must_use]
    pub fn quiet(&self) -> bool {
        self.listeners.is_empty() && self.orders.is_empty() && self.voices.values().all(Voice::quiet)
    }

    /// 眠っているスレッドを起こすことができたか (起こすなら真。呼ぶ側が起こす)。
    pub fn poke(&mut self, now: Time) -> bool {
        if !self.asleep || self.halted || self.clock.is_none() || self.quiet() {
            return false;
        }
        self.realign(now);
        self.asleep = false;
        true
    }

    /// 次の拍を、`now` より後の初めの拍にする。番号は戻らない。
    pub(super) fn resume(&mut self, now: Time) {
        let quantum = self.quantum;
        if let Some(clock) = &mut self.clock {
            let reached = quantum.reached(Elapsed(now.0.saturating_sub(clock.start.0)));
            clock.next = clock.next.max(PassNumber(reached.0.saturating_add(1)));
        }
    }

    /// 眠っていれば、眠っていた間の、見えることも鳴らすことも無い拍を済ませる。
    pub(super) fn realign(&mut self, now: Time) {
        if self.asleep && !self.halted {
            let before = self.clock;
            self.resume(now);
            if self.clock != before {
                for voice in self.voices.values_mut() {
                    voice.finish_turn();
                }
            }
        }
    }

    /// 声を変える前に、眠っていた間の拍を済ませる。
    pub(super) fn catch_up(&mut self, now: Time) {
        self.realign(now);
    }

    /// エンジンを始める (StartEngine)。
    pub fn start(&mut self, now: Time) {
        if std::mem::replace(&mut self.halted, false) {
            self.resume(now);
        }
    }

    /// エンジンを止める (StopEngine)。拍の途中では呼ばない。
    pub fn stop(&mut self, now: Time) {
        if !self.halted {
            self.realign(now);
            self.halted = true;
        }
    }

    /// 拍の間にすること。時刻の来た拍は始める。
    pub fn idle(&mut self, now: Time) -> Idle {
        let due = self.clock.filter(|_| !self.halted && !self.quiet()).map(|clock| Time(clock.start.0.saturating_add(self.quantum.starts(clock.next).0)));
        match due {
            Some(_) if self.asleep => {
                // 起こされた: 眠っていた間の拍は飛ばす。
                self.realign(now);
                self.asleep = false;
                Idle::Ready
            }
            Some(due) if due <= now => {
                if let Some(clock) = &mut self.clock {
                    clock.next = PassNumber(clock.next.0.saturating_add(1));
                }
                self.pass = Some(Pass::new(self.listeners.clone()));
                Idle::Ready
            }
            Some(due) => Idle::Until(due),
            None => {
                self.asleep = true;
                Idle::Sleep
            }
        }
    }

    /// GetPerformanceData の数える声の数。
    #[must_use]
    pub fn census(&self) -> Census {
        let mut census = Census::default();
        let mut fed: Vec<VoiceId> = Vec::new();
        for voice in self.voices.values() {
            let Some(source) = voice.source() else { continue };
            census.sources = census.sources.saturating_add(1);
            if source.running && source.queue.queued() != 0 {
                census.active = census.active.saturating_add(1);
                census.matrices = census.matrices.saturating_add(voice.sends.len());
                fed.extend(voice.sends.iter().map(|send| send.to));
            }
        }
        let mut at = 0;
        while let Some(next) = fed.get(at).copied() {
            for to in self.voices.get(&next).into_iter().flat_map(|voice| voice.sends.iter().map(|send| send.to)) {
                if !fed.contains(&to) {
                    fed.push(to);
                }
            }
            at = at.saturating_add(1);
        }
        fed.sort_unstable();
        fed.dedup();
        for voice in fed.iter().filter_map(|voice| self.voices.get(voice)) {
            if matches!(voice.kind, Kind::Submix { .. }) {
                census.submixes = census.submixes.saturating_add(1);
                census.matrices = census.matrices.saturating_add(voice.sends.len());
            }
        }
        let rate = self.master.and_then(|master| self.voices.get(&master)).map(Voice::rate);
        census.latency = rate.map(|rate| self.quantum.frames(rate)).absent(Absent::Unset, Frames(0));
        census
    }
}
