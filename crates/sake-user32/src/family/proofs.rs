//! 家族の規則の証明: 親と持ち主の語。

use super::super::Hwnd;

/// 親と番号の語: 子は親の番号と子の番号、親の無いウィンドウは 0 と 0。持ち主のあるウィンドウは GWL_HWNDPARENT が持ち主。列挙に現れるのは親の無いウィンドウだけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_family_long_words() {
    let parent = Hwnd(kani::any());
    let id: u32 = kani::any();
    let child = super::super::Family::Child { parent, id };
    assert_eq!(super::parent_word(child), parent.0);
    assert_eq!(super::id_word(child), id);
    assert!(!super::listed(child));
    let top = super::super::Family::Top;
    assert_eq!(super::parent_word(top), 0);
    assert_eq!(super::id_word(top), 0);
    assert!(super::listed(top));
    let owned = super::super::Family::Owned { owner: parent };
    assert_eq!(super::parent_word(owned), parent.0);
    assert_eq!(super::id_word(owned), 0);
    assert!(super::listed(owned));
}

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
    assert_eq!(parent_answer(owned, style), if style & 0x8000_0000 != 0 { other.0 } else { 0 });
    assert_eq!(owner(owned), Some(other));
}
