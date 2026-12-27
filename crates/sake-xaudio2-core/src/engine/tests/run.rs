//! 場面を動かして、起きたことを一行ずつ書き留める道具。

use crate::pass::Notice;
use crate::pass::Tell;
use crate::queue::Buffer;
use crate::units::Frames;
use crate::units::Rate;
use crate::units::Ratio;
use crate::voice::SendFiltering;
use std::fmt::Write as _;
use sake_save::{read, write};
use super::super::*;
use crate::format::{Verdict, Wave};
use crate::pass::Step;
use crate::queue::{Asked, Place, Region};
use crate::units::{Channels, Context, SampleData};
use crate::voice::{Listener, Source};
use super::*;

pub(super) struct Run {
    pub(super) engine: Engine,
    pub(super) now: Time,
    pub(super) out: String,
    pub(super) steps: Steps,
    pub(super) seen: Seen,
    pub(super) step: u32,
    pub(super) left: u32,
    pub(super) opened: bool,
    /// 拍の間に他のスレッドが行う操作。
    pub(super) asked: Option<fn(&mut Run)>,
}

pub(super) fn format() -> crate::format::Format {
    let wave = Wave { tag: 1, channels: 2, rate: 48000, average: 192_000, align: 4, bits: 16, extra: 0, wide: None, adpcm: None };
    match wave.verdict() {
        Verdict::Accepted(format) => format,
        other @ (Verdict::Refused | Verdict::Compressed(_)) => panic!("{other:?}"),
    }
}

pub(super) fn rate() -> Rate {
    Rate::new(48000).expect("48000")
}

pub(super) fn set(number: u32) -> Option<OperationSet> {
    NonZeroU32::new(number).map(OperationSet)
}

impl Run {
    pub(super) fn new(steps: Steps, seen: Seen) -> Run {
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        let stereo = Channels::new(2).expect("2");
        engine.add(MASTER, Voice::new(0, stereo, rate(), Vec::new(), Kind::Master), Time(0));
        engine.register(ENGINE);
        Run { engine, now: Time(0), out: String::new(), steps, seen, step: 0, left: PASSES, opened: false, asked: None }
    }

    pub(super) fn make(&mut self, voice: u32, filtering: SendFiltering) {
        let format = format();
        let sender = Sender { stage: None, channels: format.channels(), speakers: format.speakers(), fixed: None };
        let targets = [Target { to: MASTER, filtering }];
        let sends = self.engine.sends(sender, Some(&targets)).expect("sends");
        let source = Source::new(format, Ratio::new(2.0).expect("2"), Some(Listener(voice)));
        let made = Voice::new(0, format.channels(), format.rate(), sends, Kind::Source(Box::new(source)));
        self.engine.add(VoiceId(voice), made, self.now);
    }

    pub(super) fn note(&mut self, kind: char, voice: u32, value: Option<u32>, stated: bool) {
        if self.left == 0 {
            return;
        }
        self.out.push(kind);
        if !matches!(kind, 'E' | 'F') {
            write!(self.out, "{voice}").expect("write");
        }
        if let Some(value) = value {
            write!(self.out, ":{value}").expect("write");
        }
        if stated {
            let queue = self.engine.voice(VoiceId(voice)).and_then(Voice::source).expect("source").queue();
            write!(self.out, "({},{})", queue.queued(), queue.played()).expect("write");
        }
        self.out.push(if kind == 'F' { '\n' } else { ' ' });
        let seen = self.seen;
        seen(self, kind, voice);
    }

    pub(super) fn result(&mut self, value: u32) {
        self.note('r', 9, Some(value), false);
    }

    pub(super) fn look(&mut self, voice: u32) {
        self.note('s', voice, None, true);
    }

    pub(super) fn told(&mut self, tell: Tell) {
        let Tell { listener, notice } = tell;
        if listener == ENGINE {
            match notice {
                Notice::PassOpens if self.left != 0 => {
                    self.note('E', 0, None, false);
                    let steps = self.steps;
                    steps(self, self.step);
                    self.step = self.step.saturating_add(1);
                    self.opened = true;
                }
                Notice::PassCloses if self.left != 0 && self.opened => {
                    self.opened = false;
                    self.note('F', 0, None, false);
                    self.left = self.left.saturating_sub(1);
                }
                Notice::PassOpens
                | Notice::PassCloses
                | Notice::VoiceOpens(_)
                | Notice::VoiceCloses
                | Notice::StreamEnd
                | Notice::BufferStart(_)
                | Notice::BufferEnd(_)
                | Notice::LoopEnd(_) => {}
            }
            return;
        }
        let voice = listener.0;
        match notice {
            Notice::VoiceOpens(bytes) => self.note('P', voice, Some(bytes), true),
            Notice::VoiceCloses => self.note('Q', voice, None, false),
            Notice::StreamEnd => self.note('S', voice, None, true),
            Notice::BufferStart(context) => self.note('b', voice, Some(context.0), true),
            Notice::BufferEnd(context) => self.note('e', voice, Some(context.0), true),
            Notice::LoopEnd(context) => self.note('l', voice, Some(context.0), true),
            Notice::PassOpens | Notice::PassCloses => panic!("a voice has no engine callbacks"),
        }
    }

    pub(super) fn change(&mut self, voice: u32, set: Option<OperationSet>, change: Change, caller: Caller) {
        let told = self.engine.change(VoiceId(voice), set, change, caller, self.now);
        assert_eq!(told, None, "an engine that runs tells nothing at once");
    }

    pub(super) fn start(&mut self, voice: u32) {
        self.change(voice, None, Change::Start, Caller::Sound);
    }

    pub(super) fn submit(&mut self, voice: u32, frames: u32, loops: u32, context: u32, caller: Caller) {
        let region = Region::new(Frames(frames), Asked { begin: 0, length: 0, loop_begin: 0, loop_length: 0, loops }).expect("region");
        let buffer = Buffer::new(SampleData(0x1000), Context(context), Place::Middle, region);
        self.engine.submit(VoiceId(voice), buffer, caller, self.now).expect("room");
    }

    /// 拍を書き終えるまで進める。
    pub(super) fn pass_all(&mut self) {
        while self.left != 0 {
            match self.engine.idle(self.now) {
                Idle::Until(due) => {
                    assert_eq!(due.0 % HUNDREDTH, 0);
                    if let Some(asked) = self.asked.take() {
                        asked(self);
                    }
                    self.now = due;
                }
                Idle::Ready => {
                    while self.engine.passing() {
                        // 拍のどこで保存しても、読み戻して続けられる。
                        self.engine = read(&write(&self.engine)).expect("saved");
                        match self.engine.step().expect("sound") {
                            Step::Tell(tell) => self.told(tell),
                            Step::Read { voice, at: _, bytes } => {
                                let bytes = vec![0; usize::try_from(bytes).expect("size")];
                                self.engine.took(voice, &bytes).expect("pcm");
                            }
                            Step::Effect(job) => self.engine.processed(job.samples, job.silent),
                            Step::Play(_) | Step::Rest => {}
                        }
                    }
                }
                Idle::Sleep => panic!("an engine with a listener does not sleep"),
            }
        }
    }
}
