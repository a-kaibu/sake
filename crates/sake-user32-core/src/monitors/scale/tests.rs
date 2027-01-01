use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Hmonitor, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{ShcoreCase, get_dpi_for_monitor, get_scale_factor_for_monitor};
use crate::monitors::PRIMARY;

proptest! {
    /// 種類、画面の順に確かめ、画面の時だけ両方の受け取り先に同じ値を書く。
    #[test]
    fn only_the_monitor_has_a_scale(monitor in prop_oneof![Just(PRIMARY), any::<u32>()], kind in 0_u32..3) {
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1004).chain(0x2000..0x2004).map(|at| (at, 0xAA)).collect();
        let answer = get_dpi_for_monitor(Guest::sole(&mut memory), (Hmonitor(monitor), ValueType(kind), Va::new(0x1000), Va::new(0x2000)));
        let expected = match (kind, monitor) {
            (0, PRIMARY) => Ok(Answer::new(0)),
            (0, _) => Ok(Answer::fail(WinError::INVALID_HANDLE, 0x8007_0006)),
            _ => Err(Halt::Refused(ShcoreCase::OtherDpiType.into())),
        };
        let shown = expected == Ok(Answer::new(0));
        prop_assert_eq!(answer, expected);
        let written: Vec<u8> = memory.into_values().collect();
        prop_assert_eq!(written, if shown { vec![96, 0, 0, 0, 96, 0, 0, 0] } else { vec![0xAA; 8] });
    }

    /// どの値にも 100 を書き、画面かどうかは最後のエラーだけに出る。
    #[test]
    fn every_monitor_has_a_factor(monitor in prop_oneof![Just(PRIMARY), any::<u32>()]) {
        let mut memory: BTreeMap<u32, u8> = (0x1000..0x1004).map(|at| (at, 0xAA)).collect();
        let answer = get_scale_factor_for_monitor(Guest::sole(&mut memory), (Hmonitor(monitor), Va::new(0x1000)));
        let error = if monitor == PRIMARY { WinError::FILE_NOT_FOUND } else { WinError::INVALID_HANDLE };
        prop_assert_eq!(answer, Ok(Answer::fail(error, 0)));
        let written: Vec<u8> = memory.into_values().collect();
        prop_assert_eq!(written, vec![100, 0, 0, 0]);
    }
}
