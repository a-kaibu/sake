//! 準備を共にする DPI の寸法の関数の性質。

use proptest::prelude::*;
use sake_host::screen::Screen;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Flags, Index, Number};
use sake_winapi::guest::Va;
use sake_winapi::error::WinError;

use super::{View, get_system_metrics_for_dpi, system_parameters_info_for_dpi};
use crate::accesskeys::AccessKeys;
use crate::dpi::prepared::OtherDpi;
use crate::sysmetrics::{FrameEra, MetricsOnce};
use crate::testing::guest_of;

proptest! {
    /// 最初の呼び出しだけが GetSystemMetrics と共にする準備の最後のエラー 0 を書き、二度目は準備の分の指定をしない。
    #[test]
    fn the_plain_preparation_is_done_once_by_either_function(index in 0u32..60, dpi in prop_oneof![Just(96u32), Just(144u32)]) {
        let mut once = MetricsOnce::default();
        let (mut other, mut access) = (OtherDpi::default(), AccessKeys::default());
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        let mut ask = |once: &mut MetricsOnce| {
            let view = View { once, other: &mut other, access: &mut access, screen: Screen::Xga, era: Ok(FrameEra::Padded), subsystem_major: 6, guest: guest_of(&mut memory) };
            get_system_metrics_for_dpi(view, (Index(index), Number(dpi)))
        };
        if let Ok(first) = ask(&mut once) {
            prop_assert_eq!(first.error, Some(WinError::SUCCESS));
            prop_assert!(once.first() == Ok(false));
        }
    }

    /// 操作も DPI も、画面と違う DPI の知らない操作は ERROR_INVALID_PARAMETER で、SPI_GETNONCLIENTMETRICS の準備を残す。
    #[test]
    fn unknown_actions_leave_the_nonclient_preparation(action in 0x1000u32..0x2000) {
        let mut once = MetricsOnce::default();
        let (mut other, mut access) = (OtherDpi::default(), AccessKeys::default());
        let mut memory: BTreeMap<u32, u8> = BTreeMap::new();
        let view = View { once: &mut once, other: &mut other, access: &mut access, screen: Screen::Xga, era: Ok(FrameEra::Padded), subsystem_major: 6, guest: guest_of(&mut memory) };
        let answer = system_parameters_info_for_dpi(view, (Flags(action), Number(0), Va::new(0), Flags(0), Number(144)));
        prop_assert_eq!(answer.map(|answer| (answer.value, answer.error)).ok(), Some((0, Some(WinError::INVALID_PARAMETER))));
        prop_assert!(other.prepare());
    }
}
