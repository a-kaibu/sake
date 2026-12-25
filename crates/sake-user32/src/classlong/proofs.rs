//! クラスの値の番号の性質。

use super::{Field, field};

/// 任意の番号: 名前のある値は偶数の 11 個の番号だけ、0 以上は追加のバイトの位置そのもの、-35 以下はどれも無く、残りの -34 から -1 は
/// 内部の値の 3 つと名前の無い番号だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_class_fields() {
    let index: i32 = kani::any();
    let named = match field(index.cast_unsigned()) {
        Field::MenuName => -8,
        Field::Background => -10,
        Field::Cursor => -12,
        Field::Icon => -14,
        Field::Module => -16,
        Field::WindowExtra => -18,
        Field::ClassExtra => -20,
        Field::Proc => -24,
        Field::Style => -26,
        Field::Atom => -32,
        Field::SmallIcon => -34,
        Field::Extra(offset) => {
            assert!(index >= 0 && offset == index.unsigned_abs());
            index
        }
        Field::Outside => {
            assert!(index < -34);
            index
        }
        Field::Internal => {
            assert!(index == -2 || index == -6 || index == -27);
            index
        }
        Field::Unnamed => {
            assert!(-34 < index && index < 0);
            assert!(index % 2 != 0 || matches!(index, -4 | -22 | -28 | -30));
            index
        }
    };
    assert_eq!(named, index);
}
