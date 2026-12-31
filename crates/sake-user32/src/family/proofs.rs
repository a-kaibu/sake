//! 家族の規則の証明: 親と持ち主の語。

use super::super::Hwnd;

/// GetParent と GW_OWNER: 子は親だけ、持ち主のあるポップアップは持ち主を両方で、重なるウィンドウは GW_OWNER だけで答える。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_get_parent() {
    use super::super::Family;
    use sake_user32_core::ancestry::parent_answer;
    use sake_user32_core::inquiry::owner;
    let (other, style) = (Hwnd(kani::any()), kani::any::<u32>());
    let child = Family::Child { parent: other, id: kani::any() };
    assert_eq!(parent_answer(child, style), other.0);
    assert_eq!(owner(child), None);
    assert_eq!(parent_answer(Family::Top, style), 0);
    assert_eq!(owner(Family::Top), None);
    let owned = Family::Owned { owner: other };
    let expected = if style & 0x4000_0000 != 0 { sake_user32_core::window::DESKTOP } else if style & 0x8000_0000 != 0 { other.0 } else { 0 };
    assert_eq!(parent_answer(owned, style), expected);
    assert_eq!(owner(owned), Some(other));
}
