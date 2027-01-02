use proptest::prelude::*;
use sake_host::HostPath;
use sake_winapi::args::{Ansi, Flags, Handle, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::advancing::{Verdict, verdict};
use super::{CopyFileEx, Copying};
use crate::files::Opening;
use crate::volume::Kind;
use crate::volume::tests::{NAME, World};

impl Copying for World {
    fn open_overlapped(&mut self, _: &HostPath, _: Opening) -> Result<Handle, Halt> {
        Ok(Handle(0x40))
    }

    fn close_file_handle(&mut self, _: Handle) -> Result<(), Halt> {
        Ok(())
    }
}

proptest! {
    /// 測った値を超える手続きの答えは、最初の呼び出しの後だけ続ける。
    #[test]
    fn verdicts_past_the_measured_values_continue_only_after_the_first_call(value in 0_u32..64) {
        let expected = match value {
            1 => Verdict::Cancel,
            2 => Verdict::Stop,
            3 => Verdict::Quiet,
            _ => Verdict::Continue,
        };
        prop_assert_eq!(verdict(value, false), Some(expected));
        prop_assert_eq!(verdict(value, true), (value <= 4).then_some(expected));
    }

    /// 元と写し先が同じ名前なら写さず、断る旗は名前を読む前に断る。
    #[test]
    fn refuses_before_copying(wide in any::<bool>(), fail in any::<bool>()) {
        let names = (Va::new(NAME), Va::new(NAME));
        let args = |flags| (names.0, names.1, Va::new(0), Va::new(0), Va::new(0), Flags(flags));
        let mut world = World::new("name", Ok(Kind::File));
        let start = if wide { CopyFileEx::<Wide>::start } else { CopyFileEx::<Ansi>::start };
        let error = if fail { WinError::FILE_EXISTS } else { WinError::SHARING_VIOLATION };
        prop_assert_eq!(start(&mut world, args(u32::from(fail))), Ok(Step::Done(Answer::fail(error, 0))));
        let refused = Answer::fail(WinError::INVALID_PARAMETER, 0);
        prop_assert_eq!(start(&mut world, args(0x10)), Ok(Step::Done(refused)));
    }

    /// 取り消しの答えは写し先を消して断る。
    #[test]
    fn cancelling_aborts(total in 0_u64..64, wide in any::<bool>()) {
        let mut world = World::new("name", Ok(Kind::File));
        let job = super::Job {
            from: crate::volume::tests::path(&["a"]),
            to: crate::volume::tests::path(&["b"]),
            total,
            done: 0,
            written: false,
            progress: None,
            cancel: 0,
            over: false,
            before: None,
            source: None,
            target: None,
        };
        let resume = if wide { CopyFileEx::<Wide>::resume } else { CopyFileEx::<Ansi>::resume };
        let aborted = Answer::fail(WinError::REQUEST_ABORTED, 0);
        prop_assert_eq!(resume(&mut world, job, Returned { value: 1, blocks: Vec::new() }), Ok(Step::Done(aborted)));
    }
}
