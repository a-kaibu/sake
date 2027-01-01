//! 画素の形式の性質の試験。

use super::{BGRX, Format, IGNORED};
use proptest::prelude::*;

proptest! {
    /// 透けを見ない BGRX だけが、描く先にできないのに読める。
    #[test]
    fn only_opaque_bgrx_is_read_but_not_painted(code in prop::sample::select(vec![0_u32, 2, 28, 65, 87, 88, 91]), alpha in 0_u32..4) {
        let format = Format { code, alpha };
        let read_only = format.read_order().is_some() && format.order().is_none();
        prop_assert_eq!(read_only, code == BGRX && alpha == IGNORED);
    }
}
