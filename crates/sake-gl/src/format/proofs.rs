//! 画素の形式の Kani の証明。

use super::{COUNT, DEPTH_DONTCARE, Number, Wanted};

/// 番号は 1 から 36 だけが作れ、違う番号は違う形式。
#[kani::proof]
#[kani::unwind(1)]
fn gl_format_numbers() {
    let (a, b): (u32, u32) = kani::any();
    assert!(Number::new(a).is_some() == (1 <= a && a <= COUNT));
    if let (Some(a_number), Some(b_number)) = (Number::new(a), Number::new(b)) {
        assert!(a_number.get() == a);
        assert!((a_number.format() == b_number.format()) == (a == b));
    }
}

/// 離れ方は 17 を超えず、奥行きの足りない形式は、他の欄が同じ足りる形式より必ず遠い。
#[kani::proof]
#[kani::unwind(1)]
fn gl_format_choice() {
    let (flags, pixel_type, color, alpha, accum, depth) = kani::any();
    let wanted = Wanted { flags, pixel_type, color, alpha, accum, depth, stencil: kani::any() };
    let (deep, number): (u32, u32) = kani::any();
    if let Some(number) = Number::new(number) {
        assert!(wanted.distance(number.format()) <= 17);
    }
    // 奇数の番号は奥行き 32 ビット、次の番号は他の欄が同じ 16 ビット。
    if deep % 2 == 1 && deep < COUNT && let (Some(deep), Some(shallow)) = (Number::new(deep), Number::new(deep + 1)) {
        let (near, far) = (wanted.distance(deep.format()), wanted.distance(shallow.format()));
        assert!((flags & DEPTH_DONTCARE == 0 && 16 < depth && depth <= 32) == (far > near));
    }
}
