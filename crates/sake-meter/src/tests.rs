//! 記録器と書き出しの試験 (性質の試験を含む)。

use core::num::NonZeroU64;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use proptest::prelude::*;

use crate::profile::{Names, Profile, Row};
use crate::recorder::{Allocated, Allocs, Clock, NoAllocs, Recorder};
use crate::{BlockExit, Fallback, Frame, Gate, Gauge, Guest, InputKind, KomeOp, Meter, Phase, u64_from_usize};

/// 読むたびに 10 ns 進む時計。
struct Ticks(u64);

impl Clock for Ticks {
    fn now_ns(&mut self) -> u64 {
        self.0 = self.0.saturating_add(10);
        self.0
    }
}

/// 試験が増やす確保の数え。
#[derive(Clone, Default)]
struct Shared(Rc<Cell<Allocated>>);

impl Allocs for Shared {
    fn totals(&self) -> Allocated {
        self.0.get()
    }
}

fn row<'a>(profile: &'a Profile, stack: &[&str]) -> &'a Row {
    profile.rows.iter().find(|row| row.stack == stack).unwrap()
}

#[test]
fn nested_frames_add_up_to_their_parent() {
    let mut recorder = Recorder::new(Ticks(0), NoAllocs, None);
    let outer = recorder.enter(Frame::Phase(Phase::Execute));
    let inner = recorder.enter(Frame::Phase(Phase::Translate));
    recorder.leave(inner);
    let again = recorder.enter(Frame::Phase(Phase::Translate));
    recorder.leave(again);
    recorder.leave(outer);
    let profile = recorder.finish();
    assert_eq!(profile.meta.unbalanced, 0);
    // 時計は一度読むたびに 10 ns: 作るときの見積もりは 10 ns。
    assert_eq!(profile.meta.read_cost_ns, 10);
    let translate = row(&profile, &["[段] 実行", "[段] 翻訳(baseline)"]);
    assert_eq!((translate.calls, translate.self_ns), (2, 20));
    let execute = row(&profile, &["[段] 実行"]);
    // 実行の枠は開いてから閉じるまで 50 ns で、そのうち 20 ns が翻訳。
    assert_eq!((execute.calls, execute.self_ns), (1, 30));
    // 全ての行の自分だけの時間の和は、記録の全体の時間。
    assert_eq!(profile.total_ns(), 70);
}

#[test]
fn steps_land_on_the_innermost_frame() {
    let mut recorder = Recorder::new(Ticks(0), NoAllocs, NonZeroU64::new(1000));
    assert_eq!(recorder.sampling(), NonZeroU64::new(1000));
    recorder.steps(3);
    let outer = recorder.enter(Frame::Phase(Phase::Execute));
    recorder.steps(5);
    let guest = recorder.enter(Frame::Guest(Guest::Entry(0x401000)));
    recorder.steps(7);
    recorder.leave(guest);
    recorder.leave(outer);
    let profile = recorder.finish();
    assert_eq!(row(&profile, &[]).steps, 3);
    assert_eq!(row(&profile, &["[段] 実行"]).steps, 5);
    assert_eq!(row(&profile, &["[段] 実行", "[ゲスト] 0x00401000"]).steps, 7);
    assert_eq!(profile.total_steps(), 15);
    assert_eq!(profile.meta.sampling, NonZeroU64::new(1000));
}

#[test]
fn allocations_are_charged_to_the_open_frames() {
    let allocs = Shared::default();
    let bump = |bytes| allocs.0.set(allocs.0.get().plus(Allocated { count: 1, bytes }));
    let mut recorder = Recorder::new(Ticks(0), allocs.clone(), None);
    bump(1);
    let outer = recorder.enter(Frame::Phase(Phase::Start));
    bump(10);
    let inner = recorder.enter(Frame::Phase(Phase::Lift));
    bump(100);
    recorder.leave(inner);
    recorder.leave(outer);
    bump(1000);
    let profile = recorder.finish();
    let start = row(&profile, &["[段] 起動"]);
    assert_eq!((start.allocs, start.alloc_bytes), (1, 10));
    let lift = row(&profile, &["[段] 起動", "[段] 持ち上げ(SSA)"]);
    assert_eq!((lift.allocs, lift.alloc_bytes), (1, 100));
    let root = row(&profile, &[]);
    assert_eq!((root.allocs, root.alloc_bytes), (2, 1001));
    assert_eq!(Allocated { count: 1, bytes: 2 }.since(Allocated { count: 5, bytes: 1 }), Allocated { count: 0, bytes: 1 });
}

#[test]
fn an_unclosed_frame_is_closed_by_its_parent_and_counted() {
    let mut recorder = Recorder::new(Ticks(0), NoAllocs, None);
    let outer = recorder.enter(Frame::Phase(Phase::Service));
    assert_eq!(outer.depth(), 1);
    let forgotten = recorder.enter(Frame::Kome(KomeOp::Grant));
    assert_eq!(recorder.depth(), 2);
    recorder.leave(outer);
    assert_eq!(recorder.depth(), 0);
    // 既に閉じた札も閉じ忘れに数える。
    recorder.leave(forgotten);
    let left_open = recorder.enter(Frame::Phase(Phase::Idle));
    drop(left_open);
    let profile = recorder.finish();
    assert_eq!(profile.meta.unbalanced, 3);
    assert_eq!(row(&profile, &["[段] サービス", "[kome] grant"]).calls, 1);
    assert_eq!(crate::Open::at(4).depth(), 4);
}

#[test]
fn frame_names_are_distinct_and_read_back() {
    let names = Names::default();
    let mut frames: Vec<Frame> = Phase::ALL.iter().map(|phase| Frame::Phase(*phase)).collect();
    frames.extend(Gate::ALL.iter().map(|gate| Frame::Gate(*gate)));
    frames.extend(KomeOp::ALL.iter().map(|op| Frame::Kome(*op)));
    frames.extend(Fallback::ALL.iter().map(|why| Frame::Fallback(*why)));
    frames.push(Frame::Api { module: "kernel32", name: "Sleep" });
    let labels: BTreeSet<String> = frames.iter().map(|frame| names.label(*frame)).collect();
    assert_eq!(labels.len(), frames.len(), "枠の名前が重なる");
    for label in &labels {
        assert!(!label.contains(';') && !label.contains('\t'), "{label}");
    }
    let exits: BTreeSet<&str> = BlockExit::ALL.iter().map(|exit| exit.name()).collect();
    assert_eq!(exits.len(), BlockExit::ALL.len());
    for (index, exit) in BlockExit::ALL.iter().enumerate() {
        assert_eq!(exit.index(), index);
    }
    let inputs: BTreeSet<&str> = InputKind::ALL.iter().map(|kind| kind.name()).collect();
    assert_eq!(inputs.len(), InputKind::ALL.len());
    let gauges: BTreeSet<&str> = Gauge::ALL.iter().map(|gauge| gauge.name()).collect();
    assert_eq!(gauges.len(), Gauge::ALL.len());
    for (index, gauge) in Gauge::ALL.iter().enumerate() {
        assert_eq!(gauge.index(), index);
        assert!(!gauge.name().contains([' ', '=']));
    }
}

#[test]
fn guest_frames_are_named_by_module_and_symbol() {
    let mut names = Names::default();
    names.module("game.exe", 0x40_0000, 0x1_0000);
    names.module("msvcrt.dll", 0x1000_0000, 0x2_0000);
    names.symbol(0x1000_1230, "memcpy");
    names.symbol(0x1000_1230, "memmove");
    assert_eq!(names.label(Frame::Guest(Guest::Entry(0x40_1a30))), "[ゲスト] game.exe+0x1a30");
    assert_eq!(names.label(Frame::Guest(Guest::Entry(0x1000_1230))), "[ゲスト] msvcrt.dll!memmove");
    assert_eq!(names.label(Frame::Guest(Guest::Called(0x40_2000))), "[ゲスト] ?(game.exe+0x2000 から間接)");
    assert_eq!(names.label(Frame::Guest(Guest::Page(0x50_0000))), "[ゲスト] 頁 0x00500000");
    assert_eq!(names.place(0x41_0000), "0x00410000");
    let mut recorder = Recorder::new(Ticks(0), NoAllocs, None);
    recorder.module("a;b.dll", 0x2000_0000, 0x1000);
    recorder.symbol(0x2000_0010, "f\tg");
    let open = recorder.enter(Frame::Guest(Guest::Entry(0x2000_0010)));
    recorder.leave(open);
    let profile = recorder.finish();
    assert!(profile.rows.iter().any(|row| row.stack == ["[ゲスト] a_b.dll!f_g"]));
}

#[test]
fn a_broken_profile_names_its_line() {
    assert_eq!(Profile::read("pprof\n").unwrap_err().line, 1);
    assert_eq!(Profile::read("sake-prof 1\nmeta unbalanced=0 clock_reads=1 read_cost_ns=2 sampling=0\n").unwrap_err().line, 1);
    assert_eq!(Profile::read("sake-prof 2\n").unwrap_err().line, 2);
    assert_eq!(Profile::read("sake-prof 2\nmeta unbalanced=0\n").unwrap_err().line, 2);
    let good = "sake-prof 2\nmeta unbalanced=0 clock_reads=1 read_cost_ns=2 sampling=0 dropped=0\n";
    assert!(Profile::read(good).is_ok());
    assert_eq!(Profile::read(&format!("{good}meta unbalanced=0\n")).unwrap_err().line, 3);
    assert_eq!(Profile::read(&format!("{good}row 1 2 3 4\tA\n")).unwrap_err().line, 3);
    assert_eq!(Profile::read(&format!("{good}row 1 2 3 4 5 6\tA\n")).unwrap_err().line, 3);
    assert_eq!(Profile::read(&format!("{good}row 1 2 3 4 5\tA;;B\n")).unwrap_err().line, 3);
    assert_eq!(Profile::read(&format!("{good}row 1 2 3 4 5 A\n")).unwrap_err().line, 3);
    assert_eq!(Profile::read("sake-prof 2\nmeta unbalanced=0 unbalanced=0 clock_reads=1 read_cost_ns=2 sampling=0 dropped=0\n").unwrap_err().line, 2);
    assert_eq!(Profile::read("sake-prof 2\nmeta unbalanced=0 clock_reads=1 read_cost_ns=2 sampling=0 dropped=0 extra=1\n").unwrap_err().line, 2);
    let broken = [
        "row",
        "block 0x401000 x 1 2 0,0,0,0,0,0\tA",
        "block 0x401000 o 1 2 0,0,0,0,0\tA",
        "block 0x401000 o 1 2 0,0,0,0,0,0\t",
        "stat jit.translated",
        "stat a 1 2",
        "missing 2\tuser32.dll\tA",
        "missing 1\tuser32.dll",
        "event 1 2 frame 1 2",
        "event 1 2 input push",
        "event 1 2 gauges handles=1",
        "event 1 2 call a!b 0x1 - -\tgame.exe",
        "event 1 2 call a!b - 0 -\tgame.exe",
        "event 1 2 stop 12\treason\t",
        "event 1 2 teleport",
        "unknown 1",
    ];
    for line in broken {
        assert_eq!(Profile::read(&format!("{good}{line}\n")).unwrap_err().line, 3, "{line}");
    }
}

/// 計測点の操作。
#[derive(Clone, Debug)]
enum Op {
    Enter(u8),
    Leave,
    Steps(u16),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![(0u8..6).prop_map(Op::Enter), Just(Op::Leave), any::<u16>().prop_map(Op::Steps)]
}

fn frame(pick: u8) -> Frame {
    match pick {
        0 => Frame::Phase(Phase::Execute),
        1 => Frame::Fallback(Fallback::Cold),
        2 => Frame::Kome(KomeOp::Advance),
        3 => Frame::Api { module: "user32", name: "PeekMessageA" },
        4 => Frame::Guest(Guest::Entry(0x40_1000)),
        _ => Frame::Gate(Gate::Attach),
    }
}

proptest! {
    /// どんな入れ子でも、行の時間の和は全体の時間、命令の和は伝えた命令の和、入れ子が合っていれば閉じ忘れは無い。
    #[test]
    fn any_frame_sequence_keeps_time_and_steps(ops in proptest::collection::vec(op(), 0..200)) {
        let mut recorder = Recorder::new(Ticks(0), NoAllocs, None);
        let mut open = Vec::new();
        let mut steps = 0u64;
        for op in ops {
            match op {
                Op::Enter(pick) => open.push(recorder.enter(frame(pick))),
                Op::Leave => if let Some(top) = open.pop() { recorder.leave(top) },
                Op::Steps(n) => { recorder.steps(u64::from(n)); steps = steps.saturating_add(u64::from(n)); }
            }
        }
        while let Some(top) = open.pop() {
            recorder.leave(top);
        }
        let reads = recorder.finish();
        prop_assert_eq!(reads.meta.unbalanced, 0);
        prop_assert_eq!(reads.total_steps(), steps);
        // 時計は読みごとに 10 ns。記録の時間は、数え始めてから最後の読みまで。
        prop_assert_eq!(reads.total_ns(), reads.meta.clock_reads.saturating_mul(10));
        let text = reads.write();
        prop_assert_eq!(Profile::read(&text).unwrap(), reads);
    }

    /// どんな記録も、書いて読めば同じ記録になる。
    #[test]
    fn any_profile_is_read_back_as_written(
        rows in proptest::collection::vec((proptest::collection::vec("[^;\t\n\r]{1,8}", 0..4), any::<[u64; 5]>()), 0..20),
        meta in any::<[u64; 4]>(),
    ) {
        let rows = rows.into_iter().map(|(stack, [self_ns, calls, steps, alloc_bytes, allocs])| Row { stack, self_ns, calls, steps, alloc_bytes, allocs }).collect();
        let [unbalanced, clock_reads, read_cost_ns, sampling] = meta;
        let profile = Profile { meta: crate::profile::Meta { unbalanced, clock_reads, read_cost_ns, sampling: NonZeroU64::new(sampling), dropped: unbalanced ^ clock_reads }, rows, ..Profile::default() };
        prop_assert_eq!(Profile::read(&profile.write()).unwrap(), profile);
        prop_assert_eq!(crate::profile::clean("a;b\tc"), "a_b_c");
        prop_assert_eq!(crate::profile::clean(""), "_");
    }
}

#[test]
fn u64_from_usize_preserves_values() {
    assert_eq!(u64_from_usize(0x89AB_CDEF), 0x89AB_CDEF);
    let expected = if usize::BITS == u64::BITS { u64::MAX } else { u64::from(u32::MAX) };
    assert_eq!(u64_from_usize(usize::MAX), expected);
}
