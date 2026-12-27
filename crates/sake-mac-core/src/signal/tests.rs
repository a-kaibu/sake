use proptest::prelude::*;

use super::{Sent, Signal, sent};

proptest! {
    /// 1 から 31 はどれも、無視か停止か終了のどれかで、終了ならその番号のシグナル。他の番号は無い。
    #[test]
    fn every_number_has_one_action(number in any::<i32>(), known in 0..32_i32) {
        match sent(known) {
            Sent::Ends(signal) => prop_assert_eq!(i32::from(signal.number()), known),
            Sent::Dropped | Sent::Stops => prop_assert!(Signal::ALL.iter().all(|signal| i32::from(signal.number()) != known)),
            Sent::Invalid => prop_assert!(false, "{} が無いことになっている", known),
        }
        if !(0..32).contains(&number) {
            prop_assert_eq!(sent(number), Sent::Invalid);
        }
    }
}
