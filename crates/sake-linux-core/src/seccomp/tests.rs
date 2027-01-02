use proptest::prelude::*;

use super::*;
use crate::signal::Signal;
use crate::signals::{Action as Disposition, Cause, Change, ProcessSignals, Signals};

const RETURN: u16 = 0x06;

const fn instruction(code: u16, value: u32) -> Instruction {
    Instruction { code, taken: 0, other: 0, value }
}

fn returning(value: u32) -> Program {
    Program::check(&[instruction(RETURN, value)]).expect("戻る命令だけの濾過")
}

const DATA: Data = Data { number: 39, architecture: 0xc000_003e, pointer: 0x1122_3344_5566_7788, arguments: [1, 0x2_0000_0003, 0, 0, 0, u64::MAX] };

#[test]
fn data_is_laid_out_like_the_structure() {
    let words = DATA.words();
    assert_eq!(words[..4], [39, 0xc000_003e, 0x5566_7788, 0x1122_3344]);
    assert_eq!(words[4..8], [1, 0, 3, 2]);
    assert_eq!(words[14..], [u32::MAX, u32::MAX]);
}

#[test]
fn actions_are_decoded() {
    let cases = [
        (0x8000_0000, Action::KillProcess),
        (0, Action::KillThread),
        (0x0003_0007, Action::Trap(7)),
        (0x0005_000d, Action::Errno(13)),
        (0x0005_ffff, Action::Errno(4095)),
        (0x7fc0_0000, Action::Notify),
        (0x7ff0_0001, Action::Trace(1)),
        (0x7ffc_0000, Action::Log),
        (0x7fff_0000, Action::Allow),
        (0x0001_0000, Action::KillProcess),
    ];
    for (value, action) in cases {
        assert_eq!(Verdict::new(value).action(), action, "{value:#x}");
    }
    assert!(Verdict::known(0x0005_0000));
    assert!(!Verdict::known(0x0005_0001));
}

#[test]
fn the_strictest_answer_wins() {
    let answers = [0x7fff_0000, 0x0005_0001, 0x0005_0002, 0x7ffc_0000].map(Verdict::new);
    assert_eq!(Verdict::strictest(answers.into_iter()), Verdict::new(0x0005_0001));
    let answers = [0, 0x8000_0000].map(Verdict::new);
    assert_eq!(Verdict::strictest(answers.into_iter()), Verdict::new(0x8000_0000));
    assert_eq!(Verdict::strictest(std::iter::empty()), Verdict::ALLOW);
}

#[test]
fn bad_programs_are_refused() {
    let end = instruction(RETURN, 0);
    for program in [
        vec![],
        vec![instruction(0x20, 2), end],
        vec![instruction(0x20, 64), end],
        vec![instruction(0x28, 0), end],
        vec![instruction(0x94, 2), end],
        vec![instruction(0x34, 0), end],
        vec![instruction(0x64, 32), end],
        vec![instruction(0x02, 16), end],
        vec![instruction(0x60, 0), end],
        vec![instruction(0x05, 1), end],
        vec![Instruction { code: 0x15, taken: 1, other: 0, value: 0 }, end],
        // 片方の道だけで書いた語を読む。
        vec![Instruction { code: 0x15, taken: 0, other: 1, value: 0 }, instruction(0x02, 0), instruction(0x60, 0), end],
        vec![instruction(0x00, 0)],
        vec![end; MOST_INSTRUCTIONS.saturating_add(1)],
    ] {
        assert_eq!(Program::check(&program), None, "{:?}", program.first());
    }
    assert!(Program::check(&[instruction(0x02, 0), instruction(0x60, 0), end]).is_some());
}

#[test]
fn programs_compute() {
    let cases: [(&[(u16, u32)], u32); 6] = [
        (&[(0x20, 0)], 39),
        (&[(0x80, 0), (0x14, 65)], u32::MAX),
        (&[(0x00, 7), (0x07, 0), (0x00, 100), (0x3c, 0)], 14),
        // X が 0 の割り算は 0 を返して終わる。
        (&[(0x00, 100), (0x3c, 0), (0x00, 5)], 0),
        (&[(0x01, 33), (0x00, 1), (0x6c, 0)], 2),
        (&[(0x05, 1), (0x00, 9), (0x04, 1)], 1),
    ];
    for (body, wanted) in cases {
        let mut all: Vec<Instruction> = body.iter().map(|&(code, value)| instruction(code, value)).collect();
        all.push(instruction(0x16, 0));
        assert_eq!(Program::check(&all).expect("確かめを通る").answer(&DATA), Verdict::new(wanted), "{body:?}");
    }
}

#[test]
fn modes_do_not_change_once_set() {
    let mut confinement = Confinement::default();
    assert_eq!(confinement.attach(returning(0x7fff_0000), None), Ok(()));
    assert_eq!((confinement.mode(), confinement.filters()), (2, 1));
    assert_eq!(confinement.restrict(), Err(Refused::Mode));
    let mut strict = Confinement::default();
    assert_eq!(strict.restrict(), Ok(()));
    assert_eq!(strict.attach(returning(0), None), Err(Refused::Mode));
    assert_eq!(strict.mode(), 1);
}

#[test]
fn stacked_programs_are_bounded() {
    let long = Program::check(&vec![instruction(RETURN, 0); MOST_INSTRUCTIONS]).expect("上限の長さの濾過");
    let mut confinement = Confinement::default();
    // 4096 + 7 * 4100 = 32796 > 32768。
    for _ in 0..7 {
        assert_eq!(confinement.attach(long.clone(), None), Ok(()));
    }
    assert_eq!(confinement.attach(long, None), Err(Refused::TooLong));
    assert_eq!(confinement.filters(), 7);
}

#[test]
fn only_ancestors_synchronize() {
    let mut parent = Confinement::default();
    parent.attach(returning(0x7fff_0000), None).expect("重ねる");
    let mut child = parent.clone();
    child.attach(returning(0x7fff_0000), None).expect("重ねる");
    let mut other = Confinement::default();
    other.attach(returning(0x7fff_0000), None).expect("重ねる");
    assert!(child.covers(&parent) && child.covers(&Confinement::Open) && child.covers(&child));
    assert!(!parent.covers(&child) && !child.covers(&other) && !child.covers(&Confinement::Strict));
    assert!(!Confinement::Open.covers(&parent));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn checked_programs_always_return(body in proptest::collection::vec((proptest::sample::select(vec![0x20u16, 0x80, 0x00, 0x01, 0x60, 0x02, 0x03, 0x04, 0x3c, 0x6c, 0x84, 0x07, 0x87, 0x05, 0x15, 0x2d, 0x45]), 0u8..4, 0u8..4, 0u32..8), 0..24)) {
        let mut all: Vec<Instruction> = body.into_iter().map(|(code, taken, other, value)| Instruction { code, taken, other, value }).collect();
        all.extend([instruction(RETURN, 0x7fff_0000); 5]);
        if let Some(program) = Program::check(&all) {
            prop_assert_ne!(program.answer(&DATA), Verdict::new(0x8000_0000));
        }
    }

    #[test]
    fn the_first_of_the_strictest_answers_is_kept(answers in proptest::collection::vec(prop_oneof![Just(0x8000_0000u32), Just(0), Just(0x0003_0000), Just(0x0005_0000), Just(0x7fc0_0000), Just(0x7ff0_0000), Just(0x7ffc_0000), Just(0x7fff_0000)].prop_flat_map(|action| (0u32..4).prop_map(move |data| action | data)), 0..8)) {
        let best = Verdict::strictest(answers.iter().copied().map(Verdict::new));
        // (扱いの値を符号付きで比べた一番小さいもの。同じなら先)
        let wanted = std::iter::once(0x7fff_0000).chain(answers.iter().copied()).reduce(|kept, next| if (next & 0xffff_0000).cast_signed() < (kept & 0xffff_0000).cast_signed() { next } else { kept });
        prop_assert_eq!(Some(best), wanted.map(Verdict::new));
    }

    #[test]
    fn confinement_only_grows(steps in proptest::collection::vec(any::<bool>(), 0..12)) {
        let mut confinement = Confinement::default();
        for restrict in steps {
            let (mode, filters) = (confinement.mode(), confinement.filters());
            let changed = if restrict { confinement.restrict() } else { confinement.attach(returning(0x7fff_0000), None) };
            match (mode, restrict) {
                (0, _) | (1, true) | (2, false) => prop_assert_eq!(changed, Ok(())),
                _ => prop_assert_eq!(changed, Err(Refused::Mode)),
            }
            prop_assert!(confinement.filters() >= filters);
            prop_assert!(mode == 0 || confinement.mode() == mode);
        }
    }

    #[test]
    fn listeners_are_found_in_the_layers(listeners in proptest::collection::vec(proptest::option::of(0u64..4), 1..6), probe in 0u64..5) {
        let mut confinement = Confinement::default();
        for listener in &listeners {
            prop_assert_eq!(confinement.attach(returning(0x7fc0_0000), *listener), Ok(()));
        }
        let Confinement::Filtered(filters) = confinement else { return Err(TestCaseError::fail("濾過が無い")) };
        prop_assert_eq!(filters.listens(), listeners.iter().any(Option::is_some));
        prop_assert_eq!(filters.holds(probe), listeners.contains(&Some(probe)));
        // 同じ扱いの答えは、一番新しい濾過のもの。
        let newest = listeners.last().copied().flatten();
        prop_assert_eq!(filters.answer(&DATA), (Verdict::new(0x7fc0_0000), newest));
    }

    #[test]
    fn forced_signals_are_always_due(blocked in any::<bool>(), ignored in any::<bool>(), data in any::<u16>()) {
        let (mut signals, mut process) = (Signals::default(), ProcessSignals::default());
        if ignored {
            let replaced = process.action(31, Some(Disposition { handler: 1, flags: 0, restorer: 0, mask: 0 }));
            prop_assert!(replaced.is_ok());
        }
        if blocked {
            signals.block(Change::Block, Signal::SYSTEM_CALL.bit());
        }
        let cause = Cause::Syscall { data, address: 0, number: 0, architecture: 0 };
        signals.force(&mut process, Signal::SYSTEM_CALL, cause);
        prop_assert_eq!(cause.errno(), data);
        prop_assert!(signals.due(&mut process).is_some());
    }
}
