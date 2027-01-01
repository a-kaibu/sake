//! CS_HREDRAW・CS_VREDRAW のクラスの窓の大きさ替えで、クライアントの全体を描き直すか (Windows 実機 guest/resizeclass.golden)。

use sake_geom::Size;

/// CS_VREDRAW。
const CS_VREDRAW: u32 = 0x0001;
/// CS_HREDRAW。
const CS_HREDRAW: u32 = 0x0002;

/// 大きさを替えた窓。
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    /// クラスの様式。
    pub class: u32,
    /// 前のクライアントの大きさ。
    pub before: Size<u32>,
    /// 後のクライアントの大きさ。
    pub after: Size<u32>,
}

/// クライアントの全体を描き直すか: CS_HREDRAW で幅が替わったか、CS_VREDRAW で高さが替わったとき。
#[must_use]
pub const fn redraws_whole(resize: Resize) -> bool {
    resize.class & CS_HREDRAW != 0 && resize.before.width != resize.after.width || resize.class & CS_VREDRAW != 0 && resize.before.height != resize.after.height
}

#[cfg(test)]
mod tests {
    use super::{CS_HREDRAW, CS_VREDRAW, Resize, redraws_whole};
    use proptest::prelude::*;
    use sake_geom::Size;

    proptest! {
        #[test]
        fn redraws_whole_follows_the_side_that_changed(class in any::<u32>(), width in 0_u32..4, height in 0_u32..4, wider in 0_u32..4, taller in 0_u32..4) {
            let before = Size { width, height };
            let after = Size { width: wider, height: taller };
            let across = class & CS_HREDRAW != 0 && width != wider;
            let down = class & CS_VREDRAW != 0 && height != taller;
            prop_assert_eq!(redraws_whole(Resize { class, before, after }), across || down);
        }
    }
}
