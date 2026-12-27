//! 一つの頼みを模型と本物の両方に行う。

use crate::model::Op;
use crate::model::Pair;
use crate::model::Sounding;
use crate::model::lost;
use crate::model::one;
use crate::script::Action;
use crate::script::MASTER;
use crate::script::Simple;
use proptest::prelude::*;
use sake_xaudio2_core::engine::{Caller, Change, OperationSet};
use sake_xaudio2_core::levels::Matrix;
use sake_xaudio2_core::voice::{Listener, VoiceId};

impl Pair {
    pub(super) fn perform(&mut self, action: &Action, caller: Caller) -> Result<(), TestCaseError> {
        let between = caller == Caller::Other;
        match action {
            Action::MakeSource { targets, silent } if between => self.make(Some(Sounding { silent: *silent, ..Sounding::default() }), None, targets)?,
            Action::MakeSubmix { stage, targets } if between => self.make(None, Some(*stage), targets)?,
            Action::Destroy(voice) if between => {
                let voice = self.pick(*voice);
                let fed = !self.inward(voice).is_empty();
                prop_assert_eq!(self.engine.feeds(VoiceId(voice)), fed);
                if voice != MASTER && !fed {
                    prop_assert!(self.engine.remove(VoiceId(voice)).is_some());
                    prop_assert!(self.engine.remove(VoiceId(voice)).is_none());
                    self.voices.remove(&voice);
                    self.made.retain(|made| *made != voice);
                    self.orders.retain(|(of, _)| *of != voice);
                    self.deferred.retain(|(_, of, _)| *of != voice);
                }
            }
            Action::Halt if between => {
                self.engine.stop(self.now);
                self.halted = true;
            }
            Action::Resume if between => {
                self.engine.start(self.now);
                self.halted = false;
            }
            Action::Poke if between => {
                let wakes = self.asleep && !self.halted && !self.quiet();
                prop_assert_eq!(self.engine.poke(self.now), wakes);
                self.asleep &= !wakes;
            }
            Action::Sends(voice, targets) if between => {
                let voice = self.pick(*voice);
                let stage = self.voices.get(&voice).and_then(|found| found.stage);
                if voice != MASTER && let Some((sends, to)) = self.sends(stage, targets)? {
                    self.engine.set_sends(VoiceId(voice), sends, self.now);
                    let pending = self.orders.iter_mut().map(|(of, op)| (*of, op)).chain(self.deferred.iter_mut().map(|(_, of, op)| (*of, op)));
                    for (_, op) in pending.filter(|(of, op)| *of == voice && matches!(op, Op::Gain(..))) {
                        *op = Op::Nothing;
                    }
                    self.link(voice, &to);
                }
            }
            // 知らせの中では、声を作る頼み・送り先を替える頼み・エンジンを止める頼みは届かない (Windows は断る)。
            Action::MakeSource { .. } | Action::MakeSubmix { .. } | Action::Destroy(_) | Action::Sends(..) | Action::Halt | Action::Resume | Action::Poke => {}
            Action::Submit { voice, frames, loops, last, value } => self.submit(self.pick(*voice), (*frames, *loops), *last, *value, caller)?,
            Action::Flush(voice) => self.change(self.pick(*voice), Change::Flush, Op::Flush, None, caller)?,
            Action::Mark(voice) => self.change(self.pick(*voice), Change::Discontinuity, Op::Mark, None, caller)?,
            Action::Plain(voice, what, set) => {
                let (change, op) = match what {
                    Simple::Start => (Change::Start, Op::Start),
                    Simple::Stop => (Change::Stop, Op::Stop),
                    Simple::Exit => (Change::ExitLoop, Op::Exit),
                };
                self.change(self.pick(*voice), change, op, *set, caller)?;
            }
            Action::Volume(voice, value, set) => {
                let voice = self.pick(*voice);
                self.engine.set_volume(VoiceId(voice), *value, set.map(OperationSet), caller, self.now);
                let Some(found) = self.voices.get_mut(&voice) else { return Ok(()) };
                let old = std::mem::replace(&mut found.volume, *value);
                // 変わらない音量は頼まない。
                let links = match found.source {
                    Some(_) if found.level * old == found.level * value => Vec::new(),
                    Some(_) => self.outward(voice),
                    None if old == *value => Vec::new(),
                    None => self.inward(voice),
                };
                self.renew(links, *set, caller, true);
            }
            Action::Level(voice, value, set) => {
                let voice = self.pick(*voice);
                self.engine.set_levels(VoiceId(voice), vec![*value; 2], set.map(OperationSet), caller, self.now);
                self.engine.set_levels(VoiceId(voice), vec![*value], set.map(OperationSet), caller, self.now);
                let Some(found) = self.voices.get_mut(&voice) else { return Ok(()) };
                let own = if found.source.is_some() { found.volume } else { 1.0 };
                let old = std::mem::replace(&mut found.level, *value);
                let links = if old * own == value * own { Vec::new() } else { self.outward(voice) };
                self.renew(links, *set, caller, true);
            }
            Action::Matrix(voice, to, value, set) => {
                let (voice, to) = (self.pick(*voice), self.pick(*to));
                let Some(matrix) = one().and_then(|one| Matrix::new(one, one, vec![*value])) else { return Err(lost("行列")) };
                self.engine.set_matrix(VoiceId(voice), VoiceId(to), matrix, set.map(OperationSet), caller, self.now);
                let link = self.voices.get_mut(&voice).and_then(|found| found.links.iter_mut().find(|link| link.to == to));
                if let Some(link) = link.filter(|link| link.matrix != *value) {
                    link.matrix = *value;
                    self.renew(vec![(voice, to)], *set, caller, false);
                }
            }
            Action::Commit(set) => {
                self.engine.commit(set.map(OperationSet), caller, self.now);
                let (due, kept) = std::mem::take(&mut self.deferred).into_iter().partition(|(of, _, _)| set.is_none_or(|set| set == *of));
                self.deferred = kept;
                for (_, voice, op) in due {
                    self.ask(voice, op, None, caller, !matches!(op, Op::Exit));
                }
            }
            Action::Register(who) => {
                self.engine.register(Listener(*who));
                self.listeners.push(*who);
            }
            Action::Unregister(who) => {
                self.engine.unregister(Listener(*who));
                if let Some(at) = self.listeners.iter().position(|known| known == who) {
                    self.listeners.remove(at);
                }
            }
        }
        Ok(())
    }
}
