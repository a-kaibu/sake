//! GetSystemMetrics の性質。

use proptest::prelude::*;
use sake_geom::Size;
use sake_winapi::args::Index;

use super::{View, get_system_metrics, measured_metric};
use crate::sysmetrics::{FrameEra, MetricsOnce};

const SCREEN: Size<i32> = Size { width: 1024, height: 768 };

fn ask(once: &mut MetricsOnce, index: i32) -> Result<sake_winapi::step::Answer, sake_winapi::step::Halt> {
    get_system_metrics(View { once, screen: SCREEN, era: Ok(FrameEra::Padded) }, (Index(index.cast_unsigned()),))
}

proptest! {
    /// 二度目からの同じ番号は同じ値を返し、三度目は準備の状態を変えない (最初の SM_CXSCREEN は幅の準備の観測を残すので、
    /// 二度目がそれを進める)。
    #[test]
    fn the_first_call_is_consumed_once(index in 0i32..100) {
        let mut once = MetricsOnce::default();
        if let Ok(first) = ask(&mut once, index) {
            let second = ask(&mut once, index);
            let settled = once;
            let third = ask(&mut once, index);
            prop_assert_eq!(second.map(|answer| answer.value).ok(), Some(first.value));
            prop_assert_eq!(third.map(|answer| answer.value).ok(), Some(first.value));
            prop_assert_eq!(once, settled);
        }
    }

    /// 答える値は [`measured_metric`] の値。
    #[test]
    fn the_measured_value_is_the_answered_one(index in -0x100i32..0x2800) {
        let mut once = MetricsOnce::default();
        if let Ok(answer) = ask(&mut once, index) {
            prop_assert_eq!(measured_metric(SCREEN, FrameEra::Padded, index.cast_unsigned()).unwrap_or(answer.value), answer.value);
        }
    }
}
