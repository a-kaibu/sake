//! 本物の Windows の知らせの列 (guest/xaudiocross.c の行。読み方は guest/xaudiopass.h) を、同じ手順で再び作る。

mod run;
mod scenes;

use super::*;
use crate::pass::Notice;
use crate::pass::Step;
use crate::pass::Tell;
use crate::units::Frames;
use crate::units::Rate;
use crate::units::Ratio;
use crate::units::{Channels, Context};
use crate::voice::Send;
use crate::voice::SendFiltering;
use crate::voice::{Listener, Source};
use self::run::{Run, format, rate, set};
use self::scenes::{Steps, Seen, nothing, both, first, waiting, hungry, looping, now, closing, ratio, OTHER, flush_first, stop_first, mark_first, exit_first, submit_first, submit_flush_first, look_ratio, across, filter_seen};
use std::fmt::Write as _;

/// 測った行。
const WINDOWS: &str = include_str!("tests/cross.golden");
/// 一回の拍。
const HUNDREDTH: u64 = 10_000_000;
const ENGINE: Listener = Listener(100);
const MASTER: VoiceId = VoiceId(9);
/// 書く拍の数。
const PASSES: u32 = 7;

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

proptest::proptest! {
    /// 経った時間は、前の時刻に足すと今の時刻に戻る。後の時刻からは 0。
    #[test]
    fn time_passes_forward(earlier: u64, now: u64) {
        let passed = Time(now).since(Time(earlier));
        proptest::prop_assert_eq!(earlier.checked_add(passed), Some(earlier.max(now)));
    }
}
