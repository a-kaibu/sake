//! 隠れたポップアップを動かす形 (`hidden_move`) と WM_WINDOWPOSCHANGED の旗の性質。

/// 隠れたウィンドウを動かす SetWindowPos (旗 0) の形と、その WM_WINDOWPOSCHANGED の旗 (Windows 実機 guest/swpmenu.golden の
/// 0x8・0xc・0x80d・0x100e): 任意の様式・活性・長方形で、変わらない位置と大きさだけに印が付き、いつも SWP_NOREDRAW が付く。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_move() {
    use crate::win::user32::Rect;
    use crate::win::user32::place::hidden::{HiddenMove, Order, Stacking, Standing, hidden_move};
    let style: u32 = kani::any();
    let visible: bool = kani::any();
    let menu: bool = kani::any();
    let standing = match kani::any::<u8>() % 3 {
        0 => Standing::Active { unsorted: kani::any() },
        1 => Standing::Unclaimed,
        _ => Standing::Elsewhere,
    };
    let active = matches!(standing, Standing::Active { .. });
    let rect = || Rect { left: kani::any(), top: kani::any(), right: kani::any(), bottom: kani::any() };
    let (from, to) = (rect(), rect());
    let order = if kani::any() { Order::Topmost } else { Order::NoTopmost };
    let captioned = style & 0x00C0_0000 == 0x00C0_0000;
    let measured = !visible && menu && captioned == (order == Order::NoTopmost) && style & 0xC000_0000 == 0x8000_0000;
    match hidden_move(visible, style, menu, standing, order, from, to) {
        Err(_) => assert!(!measured || !active || order == Order::Topmost),
        Ok(form) => {
            assert!(measured && standing != Standing::Elsewhere);
            match (form, form.changed_flags()) {
                (HiddenMove::Same, flags) => assert!(flags.is_none() && from == to && active && order == Order::NoTopmost),
                (HiddenMove::Placed { moved, sized, stacking }, Some(flags)) => {
                    assert!(from != to && (moved || sized));
                    let expected = match (order, standing) {
                        (Order::Topmost, _) => Stacking::Topmost,
                        (Order::NoTopmost, Standing::Unclaimed) => Stacking::Activated,
                        (Order::NoTopmost, Standing::Active { unsorted: true }) => Stacking::Sorted,
                        (Order::NoTopmost, _) => Stacking::Kept,
                    };
                    assert!(stacking == expected && (order == Order::NoTopmost || active));
                    assert!(matches!(stacking, Stacking::Kept | Stacking::Sorted) || flags == 0x8);
                    assert!(flags & 0x1002 == if moved { 0 } else { 0x1002 });
                    assert!(flags & 0x0801 == if sized { 0 } else { 0x0801 });
                    assert!(flags & !0x1803 == if stacking == Stacking::Kept { 0xc } else { 0x8 });
                }
                (HiddenMove::Placed { .. }, None) => unreachable!(),
            }
        }
    }
}

/// 旗 0 の SetWindowPos の後ろの窓は、HWND_NOTOPMOST (-2) と HWND_TOPMOST (-1) だけを受ける。任意の語。
#[kani::proof]
#[kani::unwind(1)]
fn user_hidden_order() {
    use crate::win::user32::place::hidden::Order;
    let after: u32 = kani::any();
    let expected = match after.cast_signed() {
        -2 => Some(Order::NoTopmost),
        -1 => Some(Order::Topmost),
        _ => None,
    };
    assert_eq!(Order::of(after), expected);
}
