use proptest::prelude::*;

use super::*;
use crate::canvas::fake::Fake;
use crate::drawing::testing::{DC, canvas};

impl Listing for Fake {
    fn is_dc(&self, handle: Hgdi) -> bool {
        handle == Hgdi(DC)
    }

    fn is_live(&self, handle: Hgdi) -> bool {
        self.is_dc(handle)
    }

    fn lists(&self, _: bool) -> bool {
        false
    }
}

proptest! {
    /// ペンは 100 個の 16 バイト、ブラシは 140 個の 12 バイトで、同じものは二度来ない。
    #[test]
    fn every_record_is_different(first in 0..140_u32, second in 0..140_u32, pen in any::<bool>()) {
        let (kind, many, size) = if pen { (Kind::Pen, 100, 16) } else { (Kind::Brush, 140, 12) };
        prop_assert_eq!(record(kind, first).map(|bytes| bytes.len()), (first < many).then_some(size));
        prop_assert!(first == second || first >= many || record(kind, first) != record(kind, second));
    }

    /// 呼び戻しが 0 を返すまで渡す。
    #[test]
    fn a_zero_answer_stops(kind in 1..3_u32, stop in 1..150_u32, answer in 1..1000_u32) {
        let table = canvas();
        let mut step = EnumObjects::start(&table, (Hdc(DC), Number(kind), Va::new(1), Param(7))).expect("始まる");
        let mut calls = 0_u32;
        let done = loop {
            match step {
                Step::Ask(_, listed) => {
                    calls = calls.saturating_add(1);
                    let result = if calls == stop { 0 } else { answer };
                    step = EnumObjects::resume(&table, listed, result).expect("続く");
                }
                Step::Done(done) => break done,
            }
        };
        let many = if kind == 1 { 100 } else { 140 };
        prop_assert_eq!(calls, stop.min(many));
        prop_assert_eq!(done.value, if stop <= many { 0 } else { answer });
    }

    /// DC でないハンドルは 0。
    #[test]
    fn a_handle_that_is_no_dc_answers_zero(handle in any::<u32>().prop_filter("DC の他", |handle| *handle != DC)) {
        let table = canvas();
        let step = EnumObjects::start(&table, (Hdc(handle), Number(1), Va::new(1), Param(0))).expect("答える");
        prop_assert!(matches!(step, Step::Done(done) if done.value == 0));
    }

    /// 種類の違う引数は ERROR_INVALID_PARAMETER。
    #[test]
    fn other_kinds_are_refused(kind in any::<u32>().prop_filter("ペンとブラシの他", |kind| Kind::of(*kind).is_none())) {
        let table = canvas();
        let step = EnumObjects::start(&table, (Hdc(DC), Number(kind), Va::new(1), Param(0))).expect("答える");
        prop_assert!(matches!(step, Step::Done(done) if done.value == 0));
    }
}
