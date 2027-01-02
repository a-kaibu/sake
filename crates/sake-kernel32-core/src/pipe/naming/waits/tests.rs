//! 名前の空きの待ちを、偽のパイプの表で確かめる。

use kome::Instant;
use proptest::prelude::*;
use sake_winapi::args::{Ansi, Wide};

use super::*;
use crate::pipe::calls::tests::Desk;
use crate::pipe::naming::create_named_pipe_a;
use crate::pipe::naming::open::{PipeOpen, open};
use crate::pipe::naming::tests::{NAME, WIDE, asked, created, desk};

impl Awaiting<u8> for Desk {
    fn until(&mut self, millis: Millis) -> Deadline {
        Deadline::At(Instant::from_nanos(u64::from(millis.0)))
    }
}

type AnsiWait = WaitNamedPipe<u8, Ansi>;
type WideWait = WaitNamedPipe<u8, Wide>;

/// どちらかの版で始める。
fn begun(desk: &mut Desk, wide: bool, millis: u32) -> Result<Step<Wait, Vacated>, Halt> {
    if wide { WideWait::start(desk, (Va::new(WIDE), Millis(millis))) } else { AnsiWait::start(desk, (Va::new(NAME), Millis(millis))) }
}

fn failed(error: WinError) -> Result<Step<Wait, Vacated>, Halt> {
    Ok(Step::Done(Answer::fail(error, FALSE)))
}

proptest! {
    /// 空いたパイプはすぐ答え、塞がった名前は起こす合図で待つ。解ければ知らされた空きか時間切れを答え、待ちの覚えは残らない。
    #[test]
    fn a_wait_ends_with_the_vacancy(wide in any::<bool>(), millis in 0_u32..1000, freed in any::<bool>()) {
        let mut desk = desk(r"\\.\pipe\q");
        prop_assert_eq!(begun(&mut desk, wide, millis), failed(WinError::FILE_NOT_FOUND));
        create_named_pipe_a(&mut desk, created(NAME))?;
        prop_assert_eq!(begun(&mut desk, wide, millis), Ok(Step::Done(Answer::new(TRUE))));
        let taken: PipeOpen = asked(NAME, 3);
        open(&mut desk, Ansi::ENCODING, taken)?;
        let Step::Ask(wait, next) = begun(&mut desk, wide, millis)? else { return Err(TestCaseError::fail("待たない")) };
        let patience = if millis == 0 { crate::pipe::naming::DEFAULT_PATIENCE } else { millis };
        prop_assert_eq!(wait.deadline, desk.until(Millis(patience)));
        prop_assert!(!wait.alertable);
        let woken = if freed {
            create_named_pipe_a(&mut desk, created(NAME))?;
            Woken::Signaled(0)
        } else {
            Woken::TimedOut
        };
        let expected = if freed { Ok(Step::Done(Answer::new(TRUE))) } else { failed(SEM_TIMEOUT) };
        prop_assert_eq!(AnsiWait::resume(&mut desk, next, woken), expected);
        prop_assert!(desk.flow.pipes.waiters.is_empty());
    }

    /// パイプの下でない名前と空の名前は、待たずに断る。
    #[test]
    fn other_names_are_refused_at_once(wide in any::<bool>(), nameless in any::<bool>()) {
        let mut desk = desk(if nameless { r"\\.\pipe\" } else { r"C:\a" });
        prop_assert_eq!(begun(&mut desk, wide, 1), failed(if nameless { WinError::INVALID_PARAMETER } else { BAD_PATHNAME }));
    }
}
