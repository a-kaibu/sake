//! 画面の大きさと、画面を覆う窓のための CoreGraphics の値。
//!
//! 値は macOS 26 の記録 (`guest/mac/golden/appkit-screen.stdout`)。

/// 画面の枠。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// 左下の x。
    pub x: f64,
    /// 左下の y。
    pub y: f64,
    /// 幅。
    pub width: f64,
    /// 高さ。
    pub height: f64,
}

impl Frame {
    /// `NSRect` のメモリの並び。
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        [self.x, self.y, self.width, self.height].into_iter().flat_map(f64::to_le_bytes).collect()
    }
}

/// 画面の全体。
pub const FULL: Frame = Frame { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 };
/// Dock とメニューの帯を除いた所。
pub const VISIBLE: Frame = Frame { x: 0.0, y: 90.0, width: 1920.0, height: 959.0 };
/// 点と画素の比。
pub const SCALE: f64 = 1.0;
/// `CGShieldingWindowLevel()`。
pub const SHIELDING: u32 = 2_147_483_628;
/// 画面を取り込んでいないときの `CGReleaseAllDisplays()` の答え。取り込む関数は持たないので、いつもこの答えになる。
pub const NOTHING_CAPTURED: u32 = 1000;

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Frame;

    proptest! {
        /// `NSRect` のメモリは、x、y、幅、高さの順の倍精度。
        #[test]
        fn a_frame_lies_in_memory_in_order(x: f64, y: f64, width: f64, height: f64) {
            let bytes = Frame { x, y, width, height }.bytes();
            let words: Vec<u64> = bytes.as_chunks::<8>().0.iter().map(|word| u64::from_le_bytes(*word)).collect();
            prop_assert_eq!(words, [x, y, width, height].map(f64::to_bits).to_vec());
        }
    }
}
