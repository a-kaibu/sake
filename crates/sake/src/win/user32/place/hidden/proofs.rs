//! 隠れたポップアップを動かす形 (`hidden_move`) と WM_WINDOWPOSCHANGED の旗の性質。

/// 隠れたウィンドウを動かす SetWindowPos (旗 0) の形と、その WM_WINDOWPOSCHANGED の旗 (Windows 実機 guest/swpmenu.golden の
/// 0x8・0xc・0x80d・0x100e): 任意の様式・活性・長方形で、変わらない位置と大きさだけに印が付き、いつも SWP_NOREDRAW が付く。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_move() {
    use crate::win::user32::Rect;
    use crate::win::user32::place::hidden::{HiddenMove, Standing, hidden_move};
    let style: u32 = kani::any();
    let visible: bool = kani::any();
    let menu: bool = kani::any();
    let standing = match kani::any::<u8>() % 3 {
        0 => Standing::Active,
        1 => Standing::Unclaimed,
        _ => Standing::Elsewhere,
    };
    let rect = || Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let (from, to) = (rect(), rect());
    let measured = !visible && menu && style & 0x00C0_0000 == 0x00C0_0000 && style & 0xC000_0000 == 0x8000_0000;
    match hidden_move(visible, style, menu, standing, from, to) {
        Err(_) => assert!(!measured || standing != Standing::Active),
        Ok(form) => {
            assert!(measured && standing != Standing::Elsewhere);
            match (form, form.changed_flags()) {
                (HiddenMove::Same, flags) => assert!(flags.is_none() && from == to && standing == Standing::Active),
                (HiddenMove::Placed { moved, sized, activates }, Some(flags)) => {
                    assert!(from != to && (moved || sized));
                    assert!(activates == (standing == Standing::Unclaimed));
                    assert!(!activates || flags == 0x8);
                    assert!(flags & 0x1002 == if moved { 0 } else { 0x1002 });
                    assert!(flags & 0x0801 == if sized { 0 } else { 0x0801 });
                    assert!(flags & !0x1803 == if activates { 0x8 } else { 0xc });
                }
                (HiddenMove::Placed { .. }, None) => unreachable!(),
            }
        }
    }
}
