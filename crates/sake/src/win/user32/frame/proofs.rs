//! LoadStringW 後の観測を GetSystemMetrics に限る遷移。

use super::{History, MetricsOnce, Once, Role, SM_CXSIZE, CAPTION_INDEX, metric_preparation};

fn history(number: u8) -> History {
    match number % 5 {
        0 => History::Pending,
        1 => History::SharedPending,
        2 => History::WidePending,
        3 => History::Done,
        _ => History::Unknown,
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn user_metric_wide_history_scope() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), cued: kani::any() };
    let after = MetricsOnce { called: initial.called.after_wide(), sized: initial.sized.after_wide(), cued: initial.cued };
    assert_eq!(after.called.after_wide(), after.called);
    assert_eq!(after.sized.after_wide(), after.sized);
    assert_eq!(after.called() == Once::Done, initial.called() == Once::Done);
    assert_eq!(after.sized() == Once::Done, initial.sized() == Once::Done);
    assert_ne!(after.called(), Once::Pending);
    assert_ne!(after.sized(), Once::Pending);
    if matches!(initial.called, History::SharedPending | History::Unknown) {
        assert_eq!(after.called, History::Unknown);
        assert!(metric_preparation(after, CAPTION_INDEX, Role::Clean).is_err());
    }
    if matches!(initial.sized, History::SharedPending | History::Unknown) {
        assert_eq!(after.sized, History::Unknown);
        assert!(metric_preparation(after, SM_CXSIZE, Role::Trigger).is_err());
    }
    assert_eq!(History::Pending.after_shared_prefix().after_wide(), History::Unknown);
    assert_eq!(History::Pending.after_wide().after_shared_prefix(), History::Unknown);
    if initial.called == History::Pending {
        assert_eq!(metric_preparation(after, CAPTION_INDEX, Role::Clean), Ok((true, false)));
        assert!(metric_preparation(after, 0, Role::Clean).is_err());
    }
    if initial.sized == History::Pending && initial.called == History::Done {
        assert_eq!(metric_preparation(after, SM_CXSIZE, Role::Trigger), Ok((false, true)));
        let other: i32 = kani::any();
        kani::assume(other != SM_CXSIZE);
        assert!(metric_preparation(after, other, Role::Trigger).is_err());
    }
}
