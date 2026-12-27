//! 実機の記録 (guest/flashw.golden) の並びと、どの並びでも成り立つ性質の試験。

use proptest::prelude::{any, prop_assert_eq, proptest};

use super::{Asked, Call, Info, NARROW_INFO, Phase, Seen, State, WIDE_INFO, Wants, asked, due_after, info, flash, plain, start, stop, tick};

/// 並び `calls` (T は TRUE、F は FALSE) の、呼び出しごとの戻り値 (R か 0) と描く枠。
fn ran(calls: &str, active: bool) -> String {
    let mut phase = Phase::Start;
    let mut said = String::new();
    for call in calls.chars() {
        let done = flash(phase, Call { invert: call == 'T', active });
        said.push(if done.returns { 'R' } else { '0' });
        said.push(match done.draws {
            Some(true) => '1',
            Some(false) => '0',
            None => '-',
        });
        phase = done.next;
    }
    said
}

/// 記録した並び・活性・呼び出しごとの結果。
const RECORDED: [(&str, bool, &str); 10] = [
    ("TTTTTT", true, "R00101R00101"),
    ("TTTTTT", false, "R00100R00100"),
    ("FFFF", true, "R-0-01R-"),
    ("FFFF", false, "0-R-000-"),
    ("TFFTTF", true, "R00-01R00101"),
    ("TFFTTF", false, "R00-00R00100"),
    ("TFTFTF", true, "R00-01R-0101"),
    ("TFTFTF", false, "R00-000-R000"),
    ("TTTFFFTTT", true, "R00101R-0-01R00101"),
    ("TTTFFFTTT", false, "R001000-R-00R00100"),
];

#[test]
fn the_recorded_sequences_match() {
    for (calls, active, said) in RECORDED {
        assert_eq!(ran(calls, active), said, "{calls} {active}");
    }
}

#[test]
fn a_flash_info_is_read_by_its_width() {
    for (size, fields) in [(NARROW_INFO, [4usize, 8, 12, 16]), (WIDE_INFO, [8, 16, 20, 24])] {
        let mut bytes = vec![0u8; size];
        let length = u32::try_from(size).unwrap_or(0).to_le_bytes();
        for (at, value) in core::iter::once((0, length)).chain(fields.into_iter().zip([5u32, 6, 7, 8].map(u32::to_le_bytes))) {
            if let Some(slot) = bytes.get_mut(at..).and_then(|rest| rest.first_chunk_mut::<4>()) {
                *slot = value;
            }
        }
        assert_eq!(info(&bytes), Some(Info { window: 5, flags: 6, count: 7, timeout: 8 }), "{size}");
        assert_eq!(info(bytes.get(..size.saturating_sub(1)).unwrap_or(&[])), None, "{size}");
    }
}

proptest! {
    #[test]
    fn a_flash_info_of_another_length_or_size_is_refused(bytes in proptest::collection::vec(any::<u8>(), 0..48)) {
        let read = info(&bytes);
        let sized = bytes.len() == NARROW_INFO || bytes.len() == WIDE_INFO;
        prop_assert_eq!(read.is_some() && !sized, false);
    }

    #[test]
    fn the_next_tick_is_one_interval_later(now in any::<u32>(), interval in any::<u32>()) {
        prop_assert_eq!(due_after(u64::from(now), interval).saturating_sub(u64::from(now)), u64::from(interval).saturating_mul(1_000_000));
    }

    #[test]
    fn a_counted_flash_always_ends_at_the_start(count in 1u32..20, active in any::<bool>(), foreground in any::<bool>()) {
        let mut state = start(State::default(), CAPTION, count, active).next;
        for _ in 0..count.saturating_mul(2) {
            state = tick(state, Seen { active, foreground }).next;
        }
        prop_assert_eq!(state, State::default());
    }

    #[test]
    fn three_calls_return_to_the_start(first in any::<bool>(), second in any::<bool>(), third in any::<bool>(), active in any::<bool>()) {
        let mut phase = Phase::Start;
        for invert in [first, second, third] {
            phase = flash(phase, Call { invert, active }).next;
        }
        prop_assert_eq!(phase, Phase::Start);
    }
}

/// 一打ちずつ進め、終えるまでに描いた枠 (`lit` は 1、他は 0)。
fn ticks(mut state: State, active: bool, limit: usize) -> String {
    let mut drawn = String::new();
    for _ in 0..limit {
        if state.run.is_none() {
            break;
        }
        let step = tick(state, Seen { active, foreground: true });
        if let Some(lit) = step.draws {
            drawn.push(if lit { '1' } else { '0' });
        }
        state = step.next;
    }
    drawn
}

const FRONT: Seen = Seen { active: true, foreground: true };

const CAPTION: Wants = Wants { caption: true, tray: false, endless: false, until_foreground: false };

#[test]
fn flags_are_read_bit_by_bit() {
    let cases = [(0, Some(Asked::Stop)), (1, Some(Asked::Flash(CAPTION))), (8, Some(Asked::Flash(Wants { caption: false, until_foreground: true, ..CAPTION }))), (12, Some(Asked::Flash(Wants { caption: false, tray: false, endless: true, until_foreground: true }))), (16, None), (0x8000_0001, None)];
    for (flags, said) in cases {
        assert_eq!(asked(flags), said, "{flags:#x}");
    }
}

#[test]
fn a_counted_flash_ends_on_the_activation() {
    // guest/flashex.golden の flags 1、回数 3。
    for (active, drawn) in [(true, "101011"), (false, "101010")] {
        let step = start(State::default(), CAPTION, 3, active);
        assert_eq!((step.returns, step.draws), (true, Some(false)), "{active}");
        assert_eq!(ticks(step.next, active, 100), drawn, "{active}");
    }
}

#[test]
fn an_asked_flash_toggles_and_runs() {
    let tray = Wants { caption: false, tray: true, ..CAPTION };
    let first = start(State::default(), tray, 0, false);
    let second = start(first.next, tray, 0, false);
    assert_eq!((first.returns, first.draws, first.next.run), (false, None, None));
    assert_eq!((second.returns, second.next.phase), (true, Phase::Lit));
}

#[test]
fn an_endless_flash_never_ends_by_itself() {
    let endless = Wants { endless: true, ..CAPTION };
    let step = start(State::default(), endless, 0, true);
    assert_eq!(ticks(step.next, true, 6), "101010");
}

#[test]
fn stopping_returns_to_the_activation() {
    for (phase, flag, active, returns) in [(Phase::Start, false, true, true), (Phase::Start, true, false, false), (Phase::Lit, false, true, false), (Phase::Last, true, false, true)] {
        let step = stop(State { phase, run: None, flag }, active);
        assert_eq!((step.returns, step.draws, step.next), (returns, Some(active), State::default()), "{phase:?} {active}");
    }
}

#[test]
fn the_recorded_mixes_match() {
    // guest/flashoff.golden の doused と off.after (前面の活性のウィンドウ)。
    let off = Call { invert: false, active: true };
    let doused = start(plain(State::default(), off).next, CAPTION, 0, true);
    assert_eq!((doused.returns, doused.draws), (false, Some(true)));
    assert!(!stop(doused.next, true).returns);
    let after = plain(start(State::default(), CAPTION, 0, true).next, off);
    assert_eq!((after.returns, after.draws), (false, None));
    assert!(!stop(after.next, true).returns);
}

#[test]
fn a_plain_flash_leaves_one_cycle() {
    let endless = Wants { endless: true, ..CAPTION };
    let off = tick(tick(start(State::default(), endless, 0, true).next, FRONT).next, FRONT);
    for (invert, draws) in [(true, Some(true)), (false, None)] {
        let step = plain(off.next, Call { invert, active: true });
        assert_eq!((step.returns, step.draws), (false, draws), "{invert}");
        assert_eq!(ticks(step.next, true, 100), "1", "{invert}");
    }
}
