//! 借りた面の行の写しを、絵の画素の並びとして読むための位置。

/// 幅 `width` の面の、上の行 `top` から先の行の 32 ビットの画素を、隙間なく並べた写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copy32 {
    /// 面の幅 (画素)。
    pub width: u32,
    /// 写しの始まる行。
    pub top: u32,
}

impl Copy32 {
    /// 一行のバイト数。
    #[must_use]
    pub const fn stride(self) -> u32 {
        self.width.wrapping_mul(4)
    }

    /// 面の行 0 の番地 (写しの先頭を 0 番地とする)。行 `top` が写しの先頭に来る。
    #[must_use]
    pub const fn origin(self) -> u32 {
        0_u32.wrapping_sub(self.top.wrapping_mul(self.stride()))
    }
}

#[cfg(test)]
mod tests {
    use super::Copy32;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn a_row_of_the_picture_lies_as_far_into_the_copy_as_it_is_below_the_top(width in 0u32..4096, top in 0u32..4096, below in 0u32..64) {
            let copy = Copy32 { width, top };
            let row = top.wrapping_add(below);
            prop_assert_eq!(copy.origin().wrapping_add(row.wrapping_mul(copy.stride())), below.wrapping_mul(width).wrapping_mul(4));
        }
    }
}
