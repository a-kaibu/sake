//! コントロールの絵の証明。

use super::{Align, BOX, Look, Shape, check_text};

/// 受ける見え方の文字は (押した 1 画素のずれを除いて) コントロールの中に収まり、チェックボックスの文字は箱の右にある。測っていない幅の
/// フォントの文字のあるチェックボックスは拒む。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_face() {
    let side = || i32::from(kani::any::<u8>());
    let shape = match kani::any::<u8>() % 5 {
        0 => Shape::Text(Align::Left),
        1 => Shape::Text(Align::Center),
        2 => Shape::Text(Align::Right),
        3 => Shape::Push { default: kani::any() },
        _ => Shape::Check { checked: kani::any() },
    };
    let look = Look { shape, width: side(), height: side(), text: (side(), side()), digit: side(), pressed: kani::any(), focus: kani::any() };
    kani::assume(look.text.0 > 0);
    let measured = look.measured().is_ok();
    if let Shape::Check { .. } = shape {
        assert!(!measured || (look.digit == 6 || look.digit == 8) && look.height >= BOX);
        assert_eq!(check_text(look.digit).is_some(), look.digit == 6 || look.digit == 8);
    }
    if measured {
        let (x, y) = look.text_at();
        let moved = i32::from(look.pressed && matches!(shape, Shape::Push { .. }));
        assert!(x >= 0 && y >= 0);
        assert!(x + look.text.0 <= look.width + moved);
        assert!(y + look.text.1 <= look.height);
        assert!(!matches!(shape, Shape::Check { .. }) || x > BOX);
    }
}
