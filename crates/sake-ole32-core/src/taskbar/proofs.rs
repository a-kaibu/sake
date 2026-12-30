//! タスクバーの一覧が答える IID と状態の Kani の検証。

use super::{IID_IGRAPHBUILDER, IID_ITASKBARLIST, IID_ITASKBARLIST2, IID_ITASKBARLIST3, IID_ITASKBARLIST4, IID_UNKNOWN, measured_state, wanted};

/// どの IID でも、答えるのは五つだけで、断るのは一つだけ。他は拒む。
#[kani::proof]
#[kani::unwind(17)]
fn ole32_taskbar_wanted() {
    let iid: [u8; 16] = kani::any();
    let ours = iid == IID_UNKNOWN || iid == IID_ITASKBARLIST || iid == IID_ITASKBARLIST2 || iid == IID_ITASKBARLIST3 || iid == IID_ITASKBARLIST4;
    match wanted(iid) {
        Ok(true) => assert!(ours),
        Ok(false) => assert!(iid == IID_IGRAPHBUILDER),
        Err(_) => assert!(!ours && iid != IID_IGRAPHBUILDER),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn ole32_taskbar_states() {
    let flags: u32 = kani::any();
    assert_eq!(measured_state(flags), flags < 5);
}
