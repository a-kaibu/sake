//! 時系列・ブロック・import・数・引数の記録と、体感の指標の試験 (性質の試験を含む)。

use proptest::prelude::*;

use sake_num::{Absent, OrAbsent as _};
use crate::capture::{Capture, matches};
use crate::event::{Gauge, Gauges, InputKind, Mark, Missing, Returned, Timed};
use crate::experience::{Experience, Spread};
use crate::profile::{BlockRow, Profile};
use crate::recorder::{Clock, NoAllocs, Recorder};
use crate::{BlockExit, BlockRun, Event, Frame, Guest, Meter, Phase, Tier};

/// 読むたびに 10 ns 進む時計。
struct Ticks(u64);

impl Clock for Ticks {
    /// 篩型で絞らない: 試験の時計の読みは任意の値
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    fn now_ns(&mut self) -> u64 {
        self.0 = self.0.saturating_add(10);
        self.0
    }
}

fn recorder() -> Recorder<Ticks, NoAllocs> {
    Recorder::new(Ticks(0), NoAllocs, None)
}

#[test]
fn events_are_kept_in_order_with_both_clocks() {
    let mut recorder = recorder();
    recorder.module("game.exe", 0x40_0000..0x40_1000);
    recorder.event(5, Event::Input(InputKind::KeyDown));
    recorder.event(7, Event::Frame { window: 1, width: 640, height: 480 });
    recorder.event(9, Event::Stop { eip: 0x40_0010, reason: "止まった".to_owned(), stack: vec![Frame::Guest(Guest::Entry(0x40_0000)), Frame::Phase(Phase::Service)] });
    let profile = recorder.finish();
    let at: Vec<u64> = profile.timeline.iter().map(|timed| timed.at_ns).collect();
    assert_eq!(at, [5, 7, 9]);
    let wall: Vec<u64> = profile.timeline.iter().map(|timed| timed.wall_ns).collect();
    assert!(wall.windows(2).all(|pair| pair[0] < pair[1]), "{wall:?}");
    assert_eq!(profile.timeline[2].mark, Mark::Stop { eip: 0x40_0010, reason: "止まった".to_owned(), stack: vec!["[ゲスト] game.exe+0x0".to_owned(), "[段] サービス".to_owned()] });
    assert_eq!(profile.meta.dropped, 0);
}

#[test]
fn block_runs_are_summed_per_entry_and_tier() {
    let mut recorder = recorder();
    recorder.module("game.exe", 0x40_0000..0x41_0000);
    let run = |entry, tier, steps, exit| BlockRun { entry, tier, steps, exit };
    recorder.block(run(0x40_1000, Tier::Baseline, 10, BlockExit::Next));
    recorder.block(run(0x40_1000, Tier::Baseline, 5, BlockExit::Budget));
    recorder.block(run(0x40_1000, Tier::Optimized, 100, BlockExit::Short));
    recorder.block(run(0x40_2000, Tier::Optimized, 1, BlockExit::Fault));
    let profile = recorder.finish();
    // 命令の多い順。
    let entries: Vec<(u64, Tier, u64, u64)> = profile.blocks.iter().map(|block| (block.entry, block.tier, block.calls, block.steps)).collect();
    assert_eq!(entries, [(0x40_1000, Tier::Optimized, 1, 100), (0x40_1000, Tier::Baseline, 2, 15), (0x40_2000, Tier::Optimized, 1, 1)]);
    let baseline = &profile.blocks[1];
    assert_eq!((baseline.exits(BlockExit::Next), baseline.exits(BlockExit::Budget), baseline.exits(BlockExit::Short)), (1, 1, 0));
    assert_eq!(baseline.place, "game.exe+0x1000");
    assert_eq!(Profile::read(&profile.write()).unwrap(), profile);
}

#[test]
fn argument_capture_follows_patterns_and_limits() {
    assert!(matches("kernel32!*", "kernel32!createfilea"));
    assert!(matches("*!createfilea", "kernel32!createfilea"));
    assert!(matches("*", ""));
    assert!(matches("k*l*a", "kernel32!createfilea"));
    assert!(!matches("a*a", "a"));
    assert!(!matches("user32!*", "kernel32!sleep"));
    assert!(!matches("kernel32!sleep", "kernel32!sleepex"));
    let mut capture = Capture::new(" Kernel32!Create* , user32!MessageBoxA,", 2);
    assert!(capture.take("kernel32", "CreateFileA"));
    assert!(capture.take("KERNEL32", "CreateFileA"));
    assert!(capture.take("kernel32", "CreateFileA"));
    assert!(!capture.take("kernel32", "CreateFileA"), "上限 2 を超えた");
    assert!(capture.take("user32", "MessageBoxA"));
    assert!(!capture.take("gdi32", "BitBlt"));
    assert!(!Capture::none().take("kernel32", "Sleep"));
    assert!(!Capture::new("*", 0).take("kernel32", "Sleep"));
    let mut recorder = recorder().with_capture(Capture::new("kernel32!Sleep", 1));
    assert!(recorder.wants_args("kernel32", "Sleep"));
    assert!(!recorder.wants_args("kernel32", "Sleep"));
    let mut off = crate::Off;
    assert!(!off.wants_args("kernel32", "Sleep"));
}

#[test]
fn missing_imports_are_kept_once() {
    let mut recorder = recorder();
    recorder.missing("user32.dll", "DrawStateA", false);
    recorder.missing("user32.dll", "DrawStateA", true);
    recorder.missing("user32.dll", "DrawStateA", false);
    recorder.missing("gdi32.dll", "#12", false);
    let profile = recorder.finish();
    assert_eq!(profile.missing, [Missing { module: "gdi32.dll".to_owned(), symbol: "#12".to_owned(), called: false }, Missing { module: "user32.dll".to_owned(), symbol: "DrawStateA".to_owned(), called: true }]);
}

/// 篩型で絞らない: 試験に与える時刻は任意の値
fn timed(at_ns: u64, wall_ns: u64, mark: Mark) -> Timed {
    Timed { wall_ns, at_ns, mark }
}

fn frame() -> Mark {
    Mark::Frame { window: 1, width: 2, height: 3 }
}

#[test]
fn input_latency_is_measured_to_the_next_frame() {
    let timeline = [
        timed(0, 0, frame()),
        timed(10, 100, Mark::Input(InputKind::ButtonDown)),
        timed(12, 120, Mark::Input(InputKind::Move)),
        timed(15, 150, Mark::Input(InputKind::KeyDown)),
        timed(30, 400, frame()),
        timed(50, 500, frame()),
        timed(60, 600, Mark::Input(InputKind::Wheel)),
        timed(70, 700, Mark::Input(InputKind::KeyUp)),
    ];
    let experience = Experience::of_timeline(&timeline);
    assert_eq!(experience.frames, 3);
    assert_eq!(experience.frame_gap, Spread { count: 2, p50: 20, p95: 30, max: 30 });
    assert_eq!(experience.frame_gap_wall, Spread { count: 2, p50: 100, p95: 400, max: 400 });
    assert_eq!(experience.input_to_frame, Spread { count: 2, p50: 15, p95: 20, max: 20 });
    assert_eq!(experience.input_to_frame_wall, Spread { count: 2, p50: 250, p95: 300, max: 300 });
    assert_eq!(experience.unanswered, 1);
    assert_eq!(InputKind::ALL.iter().filter(|kind| kind.answered()).count(), 4);
}

#[test]
fn the_experience_reports_peaks_and_gaps() {
    let gauges = |handles, bytes| Mark::Gauges(Gauges::default().with(Gauge::Handles, handles).with(Gauge::GuestBytes, bytes));
    let timeline = [
        timed(0, 0, gauges(5, 100)),
        timed(1, 1, Mark::Sound { stream: 1, bytes: 4 }),
        timed(2, 2, Mark::SoundStarved { stream: 1 }),
        timed(3, 3, Mark::SoundStarved { stream: 2 }),
        timed(7, 7, Mark::Sound { stream: 1, bytes: 4 }),
        timed(8, 8, gauges(9, 50)),
        timed(9, 9, gauges(7, 80)),
    ];
    let experience = Experience::of_timeline(&timeline);
    assert_eq!(experience.sound_starved, 2);
    assert_eq!(experience.sound_gap, Spread { count: 1, p50: 5, p95: 5, max: 5 });
    assert_eq!((experience.peak.get(Gauge::Handles), experience.peak.get(Gauge::GuestBytes)), (9, 100));
    assert_eq!((experience.growth.get(Gauge::Handles), experience.growth.get(Gauge::GuestBytes)), (2, 0));
    assert_eq!(Experience::of(&Profile::default()), Experience::default());
}

fn mark() -> impl Strategy<Value = Mark> {
    let name = "[^;\t\n\r ]{1,8}";
    prop_oneof![
        any::<[u32; 3]>().prop_map(|[window, width, height]| Mark::Frame { window, width, height }),
        proptest::sample::select(InputKind::ALL.to_vec()).prop_map(Mark::Input),
        any::<[u32; 3]>().prop_map(|[stream, rate, bytes_per_second]| Mark::SoundOpen { stream, rate, bytes_per_second }),
        any::<[u32; 2]>().prop_map(|[stream, bytes]| Mark::Sound { stream, bytes }),
        any::<u32>().prop_map(|stream| Mark::SoundStarved { stream }),
        any::<[u64; 12]>().prop_map(|values| Mark::Gauges(Gauge::ALL.iter().zip(values).fold(Gauges::default(), |gauges, (gauge, value)| gauges.with(*gauge, value)))),
        (name, name, proptest::collection::vec(any::<u32>(), 0..12), proptest::option::of((any::<u32>(), proptest::option::of(any::<u32>())))).prop_map(|(api, caller, args, value)| {
            let returned = value.map(|(eax, last_error)| Returned::Value { eax, last_error }).absent(Absent::Unset, Returned::Later);
            Mark::Call { api, caller, args, returned }
        }),
        (any::<u32>(), "[^;\t\n\r]{1,12}", proptest::collection::vec("[^;\t\n\r]{1,8}", 0..5)).prop_map(|(eip, reason, stack)| Mark::Stop { eip, reason, stack }),
    ]
}

proptest! {
    /// どんなブロック・数・import・出来事の記録も、書いて読めば同じ記録になる。
    #[test]
    fn any_timeline_is_read_back_as_written(
        events in proptest::collection::vec((any::<u64>(), any::<u64>(), mark()), 0..30),
        blocks in proptest::collection::vec((any::<u64>(), any::<bool>(), any::<[u64; 8]>(), "[^;\t\n\r]{1,8}"), 0..8),
        stats in proptest::collection::vec(("[a-z.]{1,8}", any::<u64>()), 0..5),
        missing in proptest::collection::vec(("[^;\t\n\r]{1,8}", "[^;\t\n\r]{1,8}", any::<bool>()), 0..5),
    ) {
        let timeline = events.into_iter().map(|(wall_ns, at_ns, mark)| Timed { wall_ns, at_ns, mark }).collect();
        let blocks = blocks.into_iter().map(|(entry, optimized, [calls, steps, a, b, c, d, e, f], place)| BlockRow { entry, tier: if optimized { Tier::Optimized } else { Tier::Baseline }, calls, steps, exits: [a, b, c, d, e, f], place }).collect();
        let missing = missing.into_iter().map(|(module, symbol, called)| Missing { module, symbol, called }).collect();
        let profile = Profile { blocks, stats, missing, timeline, ..Profile::default() };
        prop_assert_eq!(Profile::read(&profile.write()).unwrap(), profile);
    }

    /// どんな値の並びでも、要約は p50 <= p95 <= max で、max は最大の値。
    #[test]
    fn any_values_give_an_ordered_spread(values in proptest::collection::vec(any::<u64>(), 0..64)) {
        let spread = Spread::of(&values);
        prop_assert!(spread.p50 <= spread.p95 && spread.p95 <= spread.max);
        prop_assert_eq!(spread.max, values.iter().copied().max().absent(Absent::Empty, 0));
        prop_assert_eq!(spread.count, u64::try_from(values.len()).unwrap());
        if !values.is_empty() {
            prop_assert!(values.contains(&spread.p50) && values.contains(&spread.p95));
        }
    }

    /// 上限までの出来事は起きた順に覚え、超えた分は捨てて数える。
    #[test]
    fn every_event_is_kept_or_counted(count in 0usize..64, limit in 0usize..32) {
        let mut recorder = recorder().with_max_events(limit);
        for at in 0..count {
            recorder.event(u64::try_from(at).unwrap(), Event::Input(InputKind::Move));
        }
        let profile = recorder.finish();
        prop_assert_eq!(profile.timeline.len(), count.min(limit));
        prop_assert_eq!(profile.meta.dropped, u64::try_from(count.saturating_sub(limit)).unwrap());
        let at: Vec<u64> = profile.timeline.iter().map(|timed| timed.at_ns).collect();
        prop_assert_eq!(at, (0..u64::try_from(count.min(limit)).unwrap()).collect::<Vec<u64>>());
    }
}
