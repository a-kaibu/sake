//! 名前の欄の性質の試験。

use super::{FACE_LEN, Field, kept_face};
use proptest::prelude::*;

proptest! {
    /// 欄は NUL の前の頭を多くても 31 バイト持ち、残りは 0 であること。
    #[test]
    fn a_face_name_keeps_its_head(name in proptest::collection::vec(any::<u8>(), 0..48)) {
        let kept = kept_face(&name);
        let len = name.iter().take(FACE_LEN - 1).position(|byte| *byte == 0).unwrap_or_else(|| name.len().min(FACE_LEN - 1));
        prop_assert_eq!(kept.get(..len), name.get(..len));
        prop_assert!(kept.iter().skip(len).all(|byte| *byte == 0));
    }

    /// 番地はアドレス空間の終わりで先頭へ回ること。
    #[test]
    fn a_field_address_wraps(base in any::<u32>(), offset in any::<u32>()) {
        let wanted = u64::from(base).wrapping_add(u64::from(offset)).wrapping_rem(1 << 32);
        prop_assert_eq!(u64::from(Field { base, offset }.address()), wanted);
    }
}
