//! 文字種の違うクラスの境界と、クラスの登録のアイコン。

use super::{Encoding, require_encoding};
use sake_user32_core::classes::{ClassIcons, Registration};

/// 関数と同じ文字種のクラスだけを通す。
#[kani::proof]
#[kani::unwind(1)]
fn user_ansi_class_gate() {
    let pick = |wide: bool| if wide { Encoding::Wide } else { Encoding::Ansi };
    let (api, class): (bool, bool) = kani::any();
    assert_eq!(require_encoding("CreateWindowEx", pick(api), pick(class)).is_ok(), api == class);
}

/// クラスの登録のアイコン: 0 の小さいアイコンは渡されなかったもの、他は渡されたハンドルのまま。任意のハンドル。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_icons_registered() {
    use sake_user32_core::classes::Small;
    let (big, small): (u32, u32) = (kani::any(), kani::any());
    let icons = ClassIcons::registered(Registration { big, small });
    assert!(icons.big == big && !icons.replaced);
    assert_eq!(icons.small, if small == 0 { Small::Missing } else { Small::Given(small) });
}
