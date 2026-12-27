//! 本物の Windows の知らせの列 (guest/xaudiocross.c の行。読み方は guest/xaudiopass.h) を、同じ手順で再び作る。

use std::fmt::Write as _;

use sake_save::{read, write};

use super::*;
use crate::format::{Verdict, Wave};
use crate::pass::Step;
use crate::queue::{Asked, Place, Region};
use crate::units::{Channels, Context, SampleData};
use crate::voice::{Listener, Source};

/// 測った行。
const WINDOWS: &str = include_str!("tests/cross.golden");
/// 一回の拍。
const HUNDREDTH: u64 = 10_000_000;
const ENGINE: Listener = Listener(100);
const MASTER: VoiceId = VoiceId(9);
/// 書く拍の数。
const PASSES: u32 = 7;

/// 知らせの中の手順 (拍の番号) か、知らせを見た時の手順。
type Steps = fn(&mut Run, u32);
type Seen = fn(&mut Run, char, u32);

struct Run {
    engine: Engine,
    now: Time,
    out: String,
    steps: Steps,
    seen: Seen,
    step: u32,
    left: u32,
    opened: bool,
    /// 拍の間に他のスレッドが行う操作。
    asked: Option<fn(&mut Run)>,
}

fn format() -> crate::format::Format {
    let wave = Wave { tag: 1, channels: 2, rate: 48000, average: 192_000, align: 4, bits: 16, extra: 0, wide: None, adpcm: None };
    match wave.verdict() {
        Verdict::Accepted(format) => format,
        other @ (Verdict::Refused | Verdict::Compressed(_)) => panic!("{other:?}"),
    }
}

fn rate() -> Rate {
    Rate::new(48000).expect("48000")
}

fn set(number: u32) -> Option<OperationSet> {
    NonZeroU32::new(number).map(OperationSet)
}

impl Run {
    fn new(steps: Steps, seen: Seen) -> Run {
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        let stereo = Channels::new(2).expect("2");
        engine.add(MASTER, Voice::new(0, stereo, rate(), Vec::new(), Kind::Master), Time(0));
        engine.register(ENGINE);
        Run { engine, now: Time(0), out: String::new(), steps, seen, step: 0, left: PASSES, opened: false, asked: None }
    }

    fn make(&mut self, voice: u32, filtering: SendFiltering) {
        let format = format();
        let sender = Sender { stage: None, channels: format.channels(), speakers: format.speakers(), fixed: None };
        let targets = [Target { to: MASTER, filtering }];
        let sends = self.engine.sends(sender, Some(&targets)).expect("sends");
        let source = Source::new(format, Ratio::new(2.0).expect("2"), Some(Listener(voice)));
        let made = Voice::new(0, format.channels(), format.rate(), sends, Kind::Source(Box::new(source)));
        self.engine.add(VoiceId(voice), made, self.now);
    }

    fn note(&mut self, kind: char, voice: u32, value: Option<u32>, stated: bool) {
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

    fn result(&mut self, value: u32) {
        self.note('r', 9, Some(value), false);
    }

    fn look(&mut self, voice: u32) {
        self.note('s', voice, None, true);
    }

    fn told(&mut self, tell: Tell) {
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

    fn change(&mut self, voice: u32, set: Option<OperationSet>, change: Change, caller: Caller) {
        let told = self.engine.change(VoiceId(voice), set, change, caller, self.now);
        assert_eq!(told, None, "an engine that runs tells nothing at once");
    }

    fn start(&mut self, voice: u32) {
        self.change(voice, None, Change::Start, Caller::Sound);
    }

    fn submit(&mut self, voice: u32, frames: u32, loops: u32, context: u32, caller: Caller) {
        let region = Region::new(Frames(frames), Asked { begin: 0, length: 0, loop_begin: 0, loop_length: 0, loops }).expect("region");
        let buffer = Buffer::new(SampleData(0x1000), Context(context), Place::Middle, region);
        self.engine.submit(VoiceId(voice), buffer, caller, self.now).expect("room");
    }

    /// 拍を書き終えるまで進める。
    fn pass_all(&mut self) {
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

fn nothing(_: &mut Run, _: char, _: u32) {}

fn both(run: &mut Run, at: u32) {
    if at == 1 {
        for voice in 0..2 {
            for context in 1..=3 {
                run.submit(voice, 5000, 0, context, Caller::Sound);
            }
            run.start(voice);
        }
    }
    if at == 3 {
        for voice in 0..2 {
            run.change(voice, None, Change::Flush, Caller::Sound);
        }
    }
}

fn first(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.submit(0, 5000, 0, 1, Caller::Sound);
        run.submit(0, 5000, 0, 2, Caller::Sound);
        run.start(0);
    }
}

fn waiting(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.submit(0, 5000, 0, 1, Caller::Sound);
    }
}

fn hungry(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.start(0);
    }
}

fn looping(run: &mut Run, at: u32) {
    if at == 1 {
        run.submit(1, 5000, 0, 1, Caller::Sound);
        run.start(1);
        run.submit(0, 600, 255, 1, Caller::Sound);
        run.start(0);
    }
}

/// 声 1 の四つ目の拍の始めの知らせか。
fn now(run: &Run, kind: char, voice: u32) -> bool {
    kind == 'P' && voice == 1 && run.step == 4
}

/// 四つ目の拍の終わりの知らせか。
fn closing(run: &Run, kind: char) -> bool {
    kind == 'F' && run.step == 4
}

fn ratio(run: &mut Run, caller: Caller) {
    run.change(0, None, Change::Ratio(Ratio::new(2.0).expect("2")), caller);
}

fn ratio_bits(run: &Run) -> u32 {
    run.engine.voice(VoiceId(0)).and_then(Voice::source).expect("source").ratio().value().to_bits() >> 16
}

fn filter_bits(run: &Run) -> u32 {
    run.engine.voice(VoiceId(0)).expect("voice").filter().words()[1] >> 16
}

const OTHER: Caller = Caller::Other;

fn flush_first(run: &mut Run) {
    run.change(0, None, Change::Flush, OTHER);
    run.look(0);
}
fn stop_first(run: &mut Run) {
    run.change(0, None, Change::Stop, OTHER);
    run.look(0);
}
fn mark_first(run: &mut Run) {
    run.change(0, None, Change::Discontinuity, OTHER);
}
fn exit_first(run: &mut Run) {
    run.change(0, None, Change::ExitLoop, OTHER);
}
fn submit_first(run: &mut Run) {
    run.submit(0, 5000, 0, 7, OTHER);
    run.look(0);
}
fn submit_flush_first(run: &mut Run) {
    run.submit(0, 5000, 0, 7, OTHER);
    run.change(0, None, Change::Flush, OTHER);
    run.submit(0, 5000, 0, 8, OTHER);
    run.look(0);
}
fn look_ratio(run: &mut Run) {
    ratio(run, OTHER);
    let bits = ratio_bits(run);
    run.result(bits);
}
fn filter_first(run: &mut Run) {
    let low = Filter::new(0, 0.5, 1.0).expect("filter");
    run.change(0, None, Change::Filter(low), OTHER);
    run.result(0);
    let bits = filter_bits(run);
    run.result(bits);
}

/// 他のスレッドが操作を終えるまで、知らせの中で待つ。
fn across(run: &mut Run, what: fn(&mut Run)) {
    what(run);
    run.result(1);
}

macro_rules! seen {
    ($name:ident, $run:ident, $when:ident, $body:block) => {
        fn $name($run: &mut Run, kind: char, voice: u32) {
            let _ = voice;
            if seen!(@$when, $run, kind, voice) $body
        }
    };
    (@now, $run:ident, $kind:ident, $voice:ident) => { now($run, $kind, $voice) };
    (@closing, $run:ident, $kind:ident, $voice:ident) => { closing($run, $kind) };
}

seen!(stop_seen, run, now, { run.change(0, None, Change::Stop, Caller::Sound) });
seen!(start_seen, run, now, { run.start(0) });
seen!(flush_seen, run, now, { run.change(0, None, Change::Flush, Caller::Sound) });
seen!(both_seen, run, now, {
    run.change(0, None, Change::Stop, Caller::Sound);
    run.change(0, None, Change::Flush, Caller::Sound);
});
seen!(ratio_seen, run, now, { ratio(run, Caller::Sound) });
seen!(submit_seen, run, now, { run.submit(0, 5000, 0, 7, Caller::Sound) });
seen!(mark_seen, run, now, { run.change(0, None, Change::Discontinuity, Caller::Sound) });
seen!(exit_seen, run, now, { run.change(0, None, Change::ExitLoop, Caller::Sound) });
seen!(set_seen, run, now, {
    run.change(0, set(5), Change::Stop, Caller::Sound);
    run.engine.commit(set(5), Caller::Sound, run.now);
});
seen!(ratio_set_seen, run, now, {
    run.change(0, set(5), Change::Ratio(Ratio::new(2.0).expect("2")), Caller::Sound);
    run.engine.commit(set(5), Caller::Sound, run.now);
});
seen!(late_seen, run, closing, {
    run.change(0, None, Change::Stop, Caller::Sound);
    run.change(1, None, Change::Flush, Caller::Sound);
});
seen!(ratio_across, run, now, { across(run, |run| ratio(run, OTHER)) });
seen!(flush_across, run, now, { across(run, flush_first) });
seen!(stop_across, run, now, { across(run, stop_first) });
seen!(mark_across, run, now, { across(run, mark_first) });
seen!(exit_across, run, now, { across(run, exit_first) });
seen!(submit_across, run, now, { across(run, submit_first) });
seen!(submit_flush_across, run, now, { across(run, submit_flush_first) });
seen!(submit_twice, run, now, {
    across(run, submit_first);
    run.submit(0, 600, 0, 9, Caller::Sound);
    run.look(0);
});
seen!(flush_later, run, closing, { run.asked = Some(flush_first) });
seen!(stop_later, run, closing, { run.asked = Some(stop_first) });
seen!(ratio_later, run, closing, { run.asked = Some(look_ratio) });
seen!(exit_later, run, closing, { run.asked = Some(exit_first) });

fn filter_seen(run: &mut Run, kind: char, voice: u32) {
    let opening = kind == 'P' && voice == 1 && run.step > 3;
    let closed = kind == 'Q' && voice == 0 && run.step > 3;
    if opening || closed {
        let bits = filter_bits(run);
        run.result(bits);
    }
    if opening && run.step == 4 {
        across(run, filter_first);
    }
}

#[test]
fn operations_take_effect_in_the_same_pass_as_on_windows() {
    let scenes: [(&str, Steps, Seen); 25] = [
        ("both", both, nothing),
        ("stop", first, stop_seen),
        ("start", waiting, start_seen),
        ("flush", first, flush_seen),
        ("stop.flush", first, both_seen),
        ("ratio", first, ratio_seen),
        ("submit", hungry, submit_seen),
        ("mark", first, mark_seen),
        ("exit", looping, exit_seen),
        ("ratio.deferred", first, ratio_set_seen),
        ("deferred", first, set_seen),
        ("late", first, late_seen),
        ("across.ratio", first, ratio_across),
        ("across.flush", first, flush_across),
        ("across.stop", first, stop_across),
        ("across.mark", first, mark_across),
        ("later.flush", first, flush_later),
        ("later.stop", first, stop_later),
        ("later.ratio", first, ratio_later),
        ("across.exit", looping, exit_across),
        ("later.exit", looping, exit_later),
        ("across.submit", hungry, submit_across),
        ("across.submit.flush", hungry, submit_flush_across),
        ("across.submit.twice", hungry, submit_twice),
        ("across.filter", first, filter_seen),
    ];
    let mut ours = String::new();
    for (name, steps, seen) in scenes {
        let mut run = Run::new(steps, seen);
        run.make(0, if name == "across.filter" { SendFiltering::With } else { SendFiltering::Without });
        run.make(1, SendFiltering::Without);
        run.pass_all();
        writeln!(ours, "== {name}").expect("write");
        ours.push_str(&run.out);
    }
    let windows: Vec<&str> = WINDOWS.lines().map(str::trim_end).collect();
    let ours: Vec<&str> = ours.lines().map(str::trim_end).collect();
    for (at, (ours, windows)) in ours.iter().zip(&windows).enumerate() {
        assert_eq!(ours, windows, "line {at}");
    }
    assert_eq!(ours.len(), windows.len());
}

#[test]
fn sends_must_climb_and_share_a_rate() {
    let mut run = Run::new(|_, _| {}, nothing);
    let stereo = Channels::new(2).expect("2");
    let slow = Rate::new(44100).expect("rate");
    for (name, stage, rate) in [(20, 3, rate()), (21, 5, rate()), (22, 7, slow)] {
        run.engine.add(VoiceId(name), Voice::new(0, stereo, rate, Vec::new(), Kind::Submix { stage }), Time(0));
    }
    let to = |voice| Target { to: VoiceId(voice), filtering: SendFiltering::Without };
    let sender = |stage, fixed| Sender { stage, channels: stereo, speakers: crate::format::Speakers::Usual, fixed };
    let asked = |stage, fixed, targets: &[Target]| run.engine.sends(sender(stage, fixed), Some(targets)).map(|sends| sends.len());
    assert_eq!(asked(None, None, &[to(20), to(21), to(MASTER.0)]), Ok(3));
    assert_eq!(asked(Some(3), None, &[to(21)]), Ok(1));
    assert_eq!(asked(Some(5), None, &[to(20)]), Err(SendsError::Refused));
    assert_eq!(asked(Some(5), None, &[to(21)]), Err(SendsError::Refused));
    assert_eq!(asked(None, None, &[]), Err(SendsError::Refused));
    assert_eq!(asked(None, None, &[to(20), to(20)]), Err(SendsError::Refused));
    assert_eq!(asked(None, None, &[to(20), to(22)]), Err(SendsError::Refused));
    assert_eq!(asked(None, Some(slow), &[to(20)]), Err(SendsError::Refused));
    assert_eq!(asked(None, Some(slow), &[to(22)]), Ok(1));
    assert_eq!(asked(None, None, &[to(404)]), Err(SendsError::NotVoice));
    assert_eq!(run.engine.sends(sender(None, None), None).map(|sends| sends.first().map(Send::to)), Ok(Some(MASTER)));
}

#[test]
fn a_halted_engine_changes_voices_at_once_and_tells_flushed_buffers() {
    let mut run = Run::new(|_, _| {}, nothing);
    run.make(0, SendFiltering::Without);
    run.engine.stop(Time(0));
    run.submit(0, 480, 0, 1, Caller::Other);
    run.submit(0, 480, 0, 2, Caller::Other);
    run.change(0, None, Change::Ratio(Ratio::new(2.0).expect("2")), OTHER);
    let source = |run: &Run| run.engine.voice(VoiceId(0)).and_then(Voice::source).expect("source").clone();
    assert_eq!(source(&run).ratio(), Ratio::new(2.0).expect("2"));
    let told = |context| Some(Tell { listener: Listener(0), notice: Notice::BufferEnd(Context(context)) });
    assert_eq!(run.engine.change(VoiceId(0), None, Change::Flush, OTHER, Time(0)), told(1));
    assert_eq!(run.engine.flush(VoiceId(0)), told(2));
    assert_eq!(run.engine.flush(VoiceId(0)), None);
    assert_eq!(source(&run).queue().queued(), 0);
    assert_eq!(run.engine.idle(Time(0)), Idle::Sleep);
}

#[test]
fn an_idle_engine_sleeps_and_wakes_on_the_pass_grid() {
    let mut run = Run::new(|_, _| {}, nothing);
    run.engine.unregister(ENGINE);
    run.make(0, SendFiltering::Without);
    assert!(run.engine.quiet());
    assert_eq!(run.engine.idle(Time(0)), Idle::Sleep);
    assert!(!run.engine.poke(Time(5)));
    run.submit(0, 480, 0, 1, Caller::Other);
    assert!(run.engine.poke(Time(3 * HUNDREDTH + 1)));
    assert_eq!(run.engine.idle(Time(3 * HUNDREDTH + 1)), Idle::Until(Time(4 * HUNDREDTH)));
    assert_eq!(run.engine.idle(Time(4 * HUNDREDTH)), Idle::Ready);
    assert!(run.engine.passing());
}

#[test]
fn performance_data_counts_the_submixes_a_playing_voice_reaches() {
    let mut run = Run::new(|_, _| {}, nothing);
    let stereo = Channels::new(2).expect("2");
    let empty = |run: &Run| run.engine.census();
    run.make(0, SendFiltering::Without);
    assert_eq!(empty(&run), Census { active: 0, sources: 1, submixes: 0, matrices: 0, latency: Frames(480) });
    run.engine.add(VoiceId(20), Voice::new(0, stereo, rate(), Vec::new(), Kind::Submix { stage: 0 }), Time(0));
    let sender = Sender { stage: Some(0), channels: stereo, speakers: crate::format::Speakers::Usual, fixed: None };
    let onward = run.engine.sends(sender, None).expect("master");
    run.engine.set_sends(VoiceId(20), onward, Time(0));
    let from = Sender { stage: None, ..sender };
    let into = run.engine.sends(from, Some(&[Target { to: VoiceId(20), filtering: SendFiltering::Without }])).expect("submix");
    run.engine.set_sends(VoiceId(0), into, Time(0));
    run.submit(0, 480, 0, 1, Caller::Sound);
    run.start(0);
    run.engine.start(Time(0));
    // 鳴らすスレッドの知らせの中の Start は、次の拍の始めに効く。
    while run.engine.census().active == 0 {
        match run.engine.idle(run.now) {
            Idle::Until(due) => run.now = due,
            Idle::Ready => while !matches!(run.engine.step(), Ok(Step::Rest | Step::Read { .. })) {},
            Idle::Sleep => panic!("a started voice keeps the engine awake"),
        }
    }
    assert_eq!(empty(&run), Census { active: 1, sources: 1, submixes: 1, matrices: 2, latency: Frames(480) });
    assert!(run.engine.feeds(VoiceId(20)));
    assert!(run.engine.remove(VoiceId(0)).is_some());
    assert!(!run.engine.feeds(VoiceId(20)));
}

/// 効果 `number` を一つ持つ列。
fn rack_of(number: u32) -> crate::rack::Rack {
    let xapo = crate::effects::Object(NonZeroU32::new(number).expect("0 でない"));
    crate::rack::Rack::new([(crate::effects::Opened { xapo, parameters: None }, true)])
}

proptest::proptest! {
    #[test]
    fn effects_leave_in_the_measured_order(kinds in proptest::collection::vec(proptest::option::of(0_u32..4), 0..8)) {
        let stereo = Channels::new(2).expect("2");
        let mut engine = Engine::new(Quantum::Hundredth, Idling::Ticks);
        engine.add(MASTER, Voice::new(0, stereo, rate(), Vec::new(), Kind::Master), Time(0));
        engine.seat(MASTER, rack_of(1));
        // `None` はソース声、他は段を持つ混ぜる声。番号は作った順に 2 から。
        for (number, kind) in (2_u32..).zip(&kinds) {
            let kind = match kind {
                Some(stage) => Kind::Submix { stage: *stage },
                None => Kind::Source(Box::new(Source::new(format(), Ratio::new(2.0).expect("2"), None))),
            };
            engine.add(VoiceId(number), Voice::new(0, stereo, rate(), Vec::new(), kind), Time(0));
            engine.seat(VoiceId(number), rack_of(number));
        }
        let numbered: Vec<(u32, Option<u32>)> = (2_u32..).zip(kinds.iter().copied()).collect();
        let order = |newest_first: bool| {
            let mut voices = numbered.clone();
            if newest_first {
                voices.reverse();
            }
            let sources = voices.iter().filter(|(_, stage)| stage.is_none()).map(|(number, _)| *number);
            let submixes = (0..4).flat_map(|stage| voices.iter().filter(move |(_, found)| *found == Some(stage)).map(|(number, _)| *number));
            sources.chain(submixes).chain([1]).collect::<Vec<u32>>()
        };
        let numbers = |list: &[crate::effects::Opened]| list.iter().map(|one| one.xapo.0.get()).collect::<Vec<u32>>();
        let departing = engine.leaving();
        proptest::prop_assert_eq!(numbers(&departing.resets), order(true));
        proptest::prop_assert_eq!(numbers(&departing.unlocks), order(false));
        engine.unseat();
        proptest::prop_assert_eq!(engine.leaving(), Departing::default());
    }
}
