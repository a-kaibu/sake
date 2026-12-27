//! 模型への頼みごとと、組の確定を待つ扱い。

use crate::model::Op;
use crate::model::Pair;
use crate::model::Waiting;
use crate::model::lost;
use crate::script::VOICES;
use proptest::prelude::*;
use sake_xaudio2_core::engine::{Caller, Change, OperationSet};
use sake_xaudio2_core::pass::{Notice, Tell};
use sake_xaudio2_core::queue::{Asked, Buffer, Place, Region};
use sake_xaudio2_core::units::{Context, Frames, SampleData};
use sake_xaudio2_core::voice::{Listener, VoiceId};
use std::num::NonZeroU32;

impl Pair {
    /// 模型の変更 `op` を行う。掃き出しは一つずつで、外したバッファの番号を返す (`None` になるまで続ける)。
    pub(super) fn act(&mut self, voice: u32, op: Op) -> Option<u32> {
        if let Op::Gain(to, gain) = op {
            self.waiting(voice, to, Some(gain));
        }
        let source = self.sounding(voice)?;
        match op {
            Op::Start => source.running = true,
            Op::Stop => source.running = false,
            Op::Join => source.joined = source.joined.saturating_add(1).min(source.queue.len()),
            Op::Exit => {
                if let Some(front) = source.queue.first_mut().filter(|front| front.begun) {
                    front.loops = 0;
                }
            }
            Op::Mark => {
                if let Some(back) = source.queue.iter_mut().take(source.joined).next_back() {
                    back.last = true;
                }
            }
            Op::Flush => {
                let kept = usize::from(source.running && source.queue.first().is_some_and(|front| front.begun)).min(source.joined);
                if kept < source.joined {
                    source.joined = source.joined.saturating_sub(1);
                    return Some(source.queue.remove(kept).context);
                }
            }
            Op::Gain(..) | Op::Nothing => {}
        }
        None
    }

    /// 声 `voice` の、次に届くはずの掃き出しの知らせ。無ければ `None`。
    pub(super) fn told_by(&mut self, voice: u32, op: Op) -> Option<Tell> {
        while let Some(context) = self.act(voice, op) {
            if self.sounding(voice).is_some_and(|source| !source.silent) {
                return Some(Tell { listener: Listener(voice.saturating_add(VOICES)), notice: Notice::BufferEnd(Context(context)) });
            }
        }
        None
    }

    /// 頼み `op` を模型で受ける。`waits` は、鳴らすスレッドの頼みでも次の拍まで待つか。すぐの知らせを返す。
    pub(super) fn ask(&mut self, voice: u32, op: Op, set: Option<NonZeroU32>, caller: Caller, waits: bool) -> Vec<Tell> {
        if let Some(set) = set {
            self.deferred.push((set, voice, op));
        } else if self.halted || (caller == Caller::Sound && !waits) {
            return std::iter::from_fn(|| self.told_by(voice, op)).collect();
        } else {
            self.orders.push_back((voice, op));
        }
        Vec::new()
    }

    /// 本物に変更を頼み、すぐの知らせまで模型と比べる。
    pub(super) fn change(&mut self, voice: u32, change: Change, op: Op, set: Option<NonZeroU32>, caller: Caller) -> Result<(), TestCaseError> {
        let waits = !matches!(op, Op::Exit);
        let expected = self.ask(voice, op, set, caller, waits);
        let mut told: Vec<Tell> = self.engine.change(VoiceId(voice), set.map(OperationSet), change, caller, self.now).into_iter().collect();
        while !told.is_empty() && let Some(tell) = self.engine.flush(VoiceId(voice)) {
            told.push(tell);
        }
        prop_assert_eq!(told, expected);
        Ok(())
    }

    /// 送り `links` の音量を作り直して頼む (模型)。
    pub(super) fn renew(&mut self, links: Vec<(u32, u32)>, set: Option<NonZeroU32>, caller: Caller, waits: bool) {
        for (from, to) in links {
            if let Some(gain) = self.gain(from, to) {
                self.ask(from, Op::Gain(to, gain), set, caller, waits);
            }
        }
    }

    pub(super) fn outward(&self, voice: u32) -> Vec<(u32, u32)> {
        self.voices.get(&voice).into_iter().flat_map(|found| found.links.iter().map(|link| (voice, link.to))).collect()
    }

    pub(super) fn inward(&self, voice: u32) -> Vec<(u32, u32)> {
        self.made.iter().flat_map(|from| self.outward(*from)).filter(|(_, to)| *to == voice).collect()
    }

    pub(super) fn quiet(&self) -> bool {
        self.listeners.is_empty() && self.orders.is_empty() && self.voices.values().filter_map(|voice| voice.source.as_ref()).all(|source| !source.running || (source.silent && source.queue.is_empty()))
    }

    pub(super) fn submit(&mut self, voice: u32, (frames, loops): (u32, u32), last: bool, value: f32, caller: Caller) -> Result<(), TestCaseError> {
        let halted = self.halted;
        let Ok(context) = u32::try_from(self.values.len()) else { return Err(lost("番号")) };
        let Some(source) = self.sounding(voice) else { return Ok(()) };
        let buffer = Waiting { context, frames, loops, at: 0, begun: false, last, value };
        let Some(region) = Region::new(Frames(frames), Asked { loops, ..Asked::default() }) else { return Err(lost("範囲")) };
        let place = if last { Place::Last } else { Place::Middle };
        let room = source.queue.len() < 64;
        let now = caller == Caller::Sound || halted;
        if room {
            if now {
                source.queue.insert(source.joined, buffer);
                source.joined = source.joined.saturating_add(1);
            } else {
                source.queue.push(buffer);
                self.orders.push_back((voice, Op::Join));
            }
        }
        self.values.push(value);
        let answer = self.engine.submit(VoiceId(voice), Buffer::new(SampleData(context << 16), Context(context), place, region), caller, self.now);
        prop_assert_eq!(answer.is_ok(), room);
        Ok(())
    }
}
