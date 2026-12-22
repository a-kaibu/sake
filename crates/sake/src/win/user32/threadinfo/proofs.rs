//! 最後に活性だったウィンドウが無くなった後の答えの証明。

use super::{Hwnd, left};

/// 任意のハンドル: 他のウィンドウが無くなっても答えは変わらず、答えのウィンドウが無くなればその持ち主になり、一番上のウィンドウに戻れば忘れる。
#[kani::proof]
#[kani::unwind(1)]
fn user_popup_after_loss() {
    let [root, last, gone]: [u32; 3] = kani::any();
    let owner: Option<u32> = kani::any();
    kani::assume(root != last);
    let after = left(Hwnd(root), Hwnd(last), (Hwnd(gone), owner.map(Hwnd)));
    assert_ne!(after, Some(Hwnd(root)));
    if gone == root {
        assert_eq!(after, None);
    } else if gone != last {
        assert_eq!(after, Some(Hwnd(last)));
    } else {
        assert_eq!(after, owner.filter(|owner| *owner != root).map(Hwnd));
    }
}
