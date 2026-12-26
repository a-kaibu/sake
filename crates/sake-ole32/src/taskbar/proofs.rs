//! タスクバーの一覧が答える IID と状態の Kani の検証。

use sake::win::ole32::com::IID_IUNKNOWN;
use super::{IID_IGRAPHBUILDER, IID_ITASKBARLIST, IID_ITASKBARLIST2, IID_ITASKBARLIST3, IID_ITASKBARLIST4, measured_state, wanted};

/// どの IID でも、答えるのは五つだけで、断るのは一つだけ。他は拒む。
#[kani::proof]
#[kani::unwind(17)]
fn ole32_taskbar_wanted() {
    let iid: [u8; 16] = kani::any();
    let ours = iid == IID_IUNKNOWN || iid == IID_ITASKBARLIST || iid == IID_ITASKBARLIST2 || iid == IID_ITASKBARLIST3 || iid == IID_ITASKBARLIST4;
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

/// 方法に答えるのは作った一覧だけ: 任意の番地に作った一つの一覧の番地だけが在り、作る前はどの番地も無い。
#[kani::proof]
#[kani::unwind(3)]
fn ole32_taskbar_lives() {
    let (at, other): (u32, u32) = kani::any();
    let mut lists = sake::win::ole32::com::Counted::<()>::default();
    assert!(lists.counted_value(other).is_none());
    lists.counted_insert(at, ());
    assert_eq!(lists.counted_value(other).is_some(), other == at);
}
