//! 構造体の命令の行き先。

use core::num::NonZeroU32;

use kome::{InstanceId, ThreadId};
use proptest::prelude::*;

use super::*;
use crate::mci::DeviceNames;
use crate::route::OpenDevices;

/// 番号 `number` のスレッド。
fn thread(number: u32) -> ThreadId {
    ThreadId::saved(number, NonZeroU32::MIN, InstanceId::new(1))
}

/// 番号 1 の WAVE の装置だけを持つ表。開いたスレッドは番号 `0` のもの。
struct Wave(u32);

impl DeviceNames for Wave {
    fn device_named(&self, _: &str) -> Option<(u32, ThreadId)> {
        None
    }
}

impl OpenDevices for Wave {
    fn opened_itself(&self, _: u32) -> bool {
        false
    }

    fn owned(&self) -> Vec<(u32, Option<ThreadId>)> {
        vec![(1, Some(thread(self.0)))]
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_commands_reach_their_device(owner in 1u32..3, id in prop_oneof![0u32..4, Just(ALL_DEVICES)], closed in proptest::option::of(2u32..4), message in 0x803u32..0x80A, wide: bool) {
        let waves = Wave(owner);
        let movies = Movies { closed, ..Movies::default() };
        let chars = if wide { Encoding::Wide } else { Encoding::Ansi };
        let reached = route(&Devices { waves: &waves, movie_open: false, thread: thread(1) }, &movies, Call { id, message, chars });
        let no = |case: MciCase| Err(Halt::Refused(case.into()));
        let expected = if message == MCI_OPEN {
            Ok(Route::Open)
        } else if id == ALL_DEVICES {
            no(MciCase::UnmeasuredMciDevice)
        } else if id == 1 {
            if owner == 1 { Ok(Route::Wave) } else { no(MciCase::MciOfOtherThread) }
        } else if closed != Some(id) {
            Ok(Route::Answer(Code::InvalidDeviceId.word()))
        } else if wide {
            no(MciCase::WideMovieCommand)
        } else if message == MCI_STOP {
            Ok(Route::Answer(CLOSED_DEVICE))
        } else if message == MCI_CLOSE {
            Ok(Route::Answer(Code::InvalidDeviceId.word()))
        } else {
            no(MciCase::UnmeasuredMciDevice)
        };
        prop_assert_eq!(reached, expected);
    }
}
