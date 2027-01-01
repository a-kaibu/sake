//! 実測を広げない GetSystemMetrics の前置きと二つの準備。

use proptest::prelude::*;

use super::*;

#[test]
fn wide_evidence_does_not_admit_other_callers_or_unknown_history() {
    let mut observe = MetricsOnce::default();
    observe.saw(FirstUse::WideString);
    observe.saw(FirstUse::WideString);
    assert_eq!(observe.called(), Once::Unknown);
    assert_eq!(observe.sized(), Once::Unknown);
    assert!(observe.first().is_err());
    assert!(metric_preparation(observe, 0, role(0)).is_err());
    assert_eq!(metric_preparation(observe, CAPTION_INDEX, role(CAPTION_INDEX)), Ok((true, false)));
    observe.finish_metric(CAPTION_INDEX, true, false);
    assert_eq!(observe.called(), Once::Done);
    assert_eq!(observe.sized(), Once::Unknown);
    assert_eq!(metric_preparation(observe, SM_CXSIZE, role(SM_CXSIZE)), Ok((false, true)));
    let mut unknown = MetricsOnce::default();
    unknown.saw(FirstUse::WideString);
    unknown.saw(FirstUse::UNMEASURED);
    unknown.saw(FirstUse::WideString);
    assert_eq!(unknown.called, History::Unknown);
    assert_eq!(unknown.sized, History::Unknown);
    assert!(metric_preparation(unknown, CAPTION_INDEX, role(CAPTION_INDEX)).is_err());

    let mut ansi = MetricsOnce::default();
    ansi.saw(FirstUse::BOTH);
    assert_eq!(ansi.called(), Once::Pending);
    assert_eq!(ansi.sized(), Once::Pending);
    // 題名の高さは最初の呼び出しとして測った。動かすたびに値の変わる 0x5D は測っていない。
    assert_eq!(metric_preparation(ansi, CAPTION_INDEX, role(CAPTION_INDEX)), Ok((true, false)));
    assert!(metric_preparation(ansi, 0x5D, role(0x5D)).is_err());
    assert_eq!(ansi.first(), Ok(true));

    for names in [[FirstUse::BOTH, FirstUse::WideString], [FirstUse::WideString, FirstUse::BOTH]] {
        let mut mixed = MetricsOnce::default();
        for name in names {
            mixed.saw(name);
        }
        assert_eq!(mixed.called, History::Unknown);
        assert_eq!(mixed.sized, History::Unknown);
        assert!(metric_preparation(mixed, CAPTION_INDEX, role(CAPTION_INDEX)).is_err());
    }

    let mut warm = MetricsOnce::default();
    assert_eq!(metric_preparation(warm, SM_CXSCREEN, role(SM_CXSCREEN)), Ok((true, false)));
    warm.finish_metric(SM_CXSCREEN, true, false);
    warm.saw(FirstUse::WideString);
    assert_eq!(warm.called(), Once::Done);
    assert_eq!(warm.sized(), Once::Unknown);
    assert_eq!(metric_preparation(warm, CAPTION_INDEX, role(CAPTION_INDEX)), Ok((false, false)));
    warm.finish_metric(CAPTION_INDEX, true, false);
    let mut unobserved = warm;
    unobserved.saw(FirstUse::SharesMetrics);
    assert_eq!(unobserved.called(), Once::Done);
    assert_eq!(unobserved.sized, History::Unknown);
    assert!(metric_preparation(unobserved, SM_CXSIZE, role(SM_CXSIZE)).is_err());
    assert!(metric_preparation(warm, 0x34, Role::Trigger).is_err());
    assert_eq!(metric_preparation(warm, SM_CXSIZE, role(SM_CXSIZE)), Ok((false, true)));
    warm.finish_metric(SM_CXSIZE, false, true);
    assert_eq!(metric_preparation(warm, SM_CXSIZE, role(SM_CXSIZE)), Ok((false, false)));
}

proptest! {
    /// どんな順の観測でも、済んだ準備は済んだままで、不明になった準備は未処理に戻らない。
    #[test]
    fn observations_never_reopen_a_preparation(seen in proptest::collection::vec(0u8..7, 0..12)) {
        let mut once = MetricsOnce::default();
        for kind in seen {
            let before = once;
            once.saw(match kind {
                0 => FirstUse::Metrics,
                1 => FirstUse::SharesMetrics,
                2 => FirstUse::WideString,
                3 => FirstUse::UNMEASURED,
                4 => FirstUse::CALLED,
                5 => FirstUse::SIZED,
                _ => FirstUse::BOTH,
            });
            for (was, now) in [(before.called(), once.called()), (before.sized(), once.sized())] {
                prop_assert!(was != Once::Done || now == Once::Done);
                prop_assert!(was != Once::Unknown || now == Once::Unknown);
            }
        }
    }
}
