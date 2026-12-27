//! 列と合図の表の性質。

use proptest::prelude::*;

use super::super::line::Wake;
use super::Parking;

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// 忘れたスレッドはどの列にも合図の表にも無く、他のスレッドの並びと合図は変わらない。
    #[test]
    fn a_forgotten_thread_is_nowhere(joined in prop::collection::btree_map(0..12_u8, (0..3_u32, any::<bool>(), any::<u64>()), 0..12), gone in 0..12_u8) {
        let mut parking = Parking::default();
        for (thread, (address, exclusive, signal)) in &joined {
            prop_assert_eq!(parking.signal(*thread), None);
            parking.remember(*thread, *signal);
            parking.lines.join(*address, *thread, *exclusive);
        }
        prop_assert_eq!(parking.forget(gone), joined.get(&gone).map(|(_, _, signal)| *signal));
        prop_assert_eq!(parking.forget(gone), None);
        for (thread, (_, _, signal)) in &joined {
            prop_assert_eq!(parking.signal(*thread), (*thread != gone).then_some(*signal));
        }
        for address in 0..3 {
            let left: Vec<u8> = joined.iter().filter(|(thread, (at, _, _))| *at == address && **thread != gone).map(|(thread, _)| *thread).collect();
            prop_assert_eq!(parking.lines.take(address, Wake::All), left);
        }
    }
}
