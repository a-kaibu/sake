//! 実機の記録 (guest/flashw.golden) の並びと、どの並びでも成り立つ性質の試験。

use proptest::prelude::{any, prop_assert_eq, proptest};

use super::{Call, Phase, flash};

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

proptest! {
    #[test]
    fn three_calls_return_to_the_start(first in any::<bool>(), second in any::<bool>(), third in any::<bool>(), active in any::<bool>()) {
        let mut phase = Phase::Start;
        for invert in [first, second, third] {
            phase = flash(phase, Call { invert, active }).next;
        }
        prop_assert_eq!(phase, Phase::Start);
    }
}
