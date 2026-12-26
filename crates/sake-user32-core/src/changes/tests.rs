//! 番号の範囲と新しい入力の印の、任意の値と手の列で成り立つ性質の試験。

use kome::Instant;
use proptest::prelude::{ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Changes, MessageRange, QS_MOUSEMOVE, QS_TIMER, covered};

/// 境目の近くの番号に寄せた番号。
fn number() -> impl Strategy<Value = u32> {
    prop_oneof![0u32..0x400, any::<u32>()]
}

#[derive(Clone, Copy, Debug)]
enum Op {
    Mark(u32),
    Checked(Option<(u32, u32)>),
    Asked(u32),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0u32..0x800).prop_map(Op::Mark),
        prop::option::of((number(), number())).prop_map(Op::Checked),
        (0u32..0x800).prop_map(Op::Asked),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 上限 0 は下限以上、順方向は内側、逆順は両端を含まない外側。
    #[test]
    fn a_range_holds_what_windows_takes(first in number(), last in number(), message in number()) {
        let wanted = if last == 0 {
            message >= first
        } else if first <= last {
            (first..=last).contains(&message)
        } else {
            !(last..=first).contains(&message)
        };
        prop_assert_eq!(MessageRange { first, last }.holds(message), wanted);
    }

    /// 印の集まりは、立てる・取り出しで降ろす・尋ねて降ろすの手本と一致し、タイマの印は降ろした時刻より後のものだけが新しい。
    #[test]
    fn marks_agree_with_a_model(ops in prop::collection::vec(op(), 0..40)) {
        let mut changes = Changes::default();
        let (mut bits, mut arriving, mut asked_at) = (0u32, false, None::<u64>);
        for (step, op) in (1u64..).zip(ops) {
            let now = Instant::from_nanos(step);
            match op {
                Op::Mark(mark) => {
                    changes.mark(mark);
                    bits |= mark;
                    arriving |= mark & QS_MOUSEMOVE != 0;
                }
                Op::Checked(range) => {
                    let range = range.map(MessageRange::from);
                    let gone = covered(range);
                    changes.checked(range, now);
                    bits &= !gone;
                    if gone & QS_TIMER != 0 {
                        asked_at = Some(step);
                    }
                    if arriving && gone & QS_MOUSEMOVE != 0 {
                        arriving = false;
                        bits |= QS_MOUSEMOVE;
                    }
                }
                Op::Asked(mask) => {
                    changes.asked(mask, now);
                    bits &= !mask;
                    if mask & QS_TIMER != 0 {
                        asked_at = Some(step);
                    }
                }
            }
            prop_assert_eq!(changes.pending(u32::MAX), bits);
            for fired in [step.saturating_sub(1), step, step.saturating_add(1)] {
                prop_assert_eq!(changes.timer(Instant::from_nanos(fired)), asked_at.is_none_or(|asked| fired > asked));
            }
            prop_assert!(changes.timer(Instant::from_nanos(u64::MAX)));
        }
    }
}
