//! LoadStringW 後の観測を GetSystemMetrics に限る遷移と、ダイアログとその子の一度だけの準備。

use super::{Rect, History, MetricsOnce, Once, Role, SM_CXSIZE, CAPTION_INDEX, metric_preparation};
use super::dialog::Prepares;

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
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let after = MetricsOnce { called: initial.called.after_wide(), sized: initial.sized.after_wide(), dialog: initial.dialog };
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

/// 子の準備は済ませるものだけを済みにし、他の準備を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_metrics_control_created() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let (prepares, sized, dialog) = match kani::any::<u8>() % 3 {
        0 => (Prepares::Nothing, false, false),
        1 => (Prepares::Size, true, false),
        _ => (Prepares::SizeAndDialog, true, true),
    };
    let mut after = initial;
    after.control_created(prepares);
    assert_eq!(after.called, initial.called);
    assert_eq!(after.sized, if sized { History::Done } else { initial.sized });
    assert_eq!(after.dialog, initial.dialog || dialog);
}

/// 最初のダイアログの準備は一度だけで、GetSystemMetrics の準備を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_metrics_first_dialog() {
    let initial = MetricsOnce { called: history(kani::any()), sized: history(kani::any()), dialog: kani::any() };
    let rich: bool = kani::any();
    let mut after = initial;
    assert_eq!(after.first_dialog(rich), !initial.dialog && !rich);
    assert_eq!(after, MetricsOnce { dialog: true, ..initial });
    assert!(!after.first_dialog(kani::any()));
}

/// スクロールバーを除いたクライアントは、任意の様式と長方形で、左上を変えず、WS_VSCROLL (0x200000) と WS_HSCROLL (0x100000) の
/// ある側だけを 17 縮め、縮めた後も幅と高さが残る。
#[kani::proof]
#[kani::unwind(1)]
fn user_frame_without_bars() {
    let client = Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let style: u32 = kani::any();
    let (vertical, horizontal) = (style & 0x0020_0000 != 0, style & 0x0010_0000 != 0);
    let wide = i64::from(client.right) - 17 > i64::from(client.left) && client.right.checked_sub(17).is_some();
    let tall = i64::from(client.bottom) - 17 > i64::from(client.top) && client.bottom.checked_sub(17).is_some();
    let fits = (!vertical || wide) && (!horizontal || tall);
    match super::bars::without_bars(client, style) {
        Some(inner) => {
            assert!(fits && (inner.left, inner.top) == (client.left, client.top));
            assert!(client.right.checked_sub(inner.right) == Some(if vertical { 17 } else { 0 }));
            assert!(client.bottom.checked_sub(inner.bottom) == Some(if horizontal { 17 } else { 0 }));
        }
        None => assert!(!fits),
    }
}
