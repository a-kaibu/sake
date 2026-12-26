//! 不透明度を掛けた画素を背景の色に重ねる。

use crate::pixel::convert::premultiplied;

#[cfg(kani)]
mod proofs;

/// 背景の色 (青・緑・赤と、使わない不透明度)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Background(pub [u8; 4]);

/// 不透明度を掛けた画素 (青・緑・赤・不透明度)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Over(pub [u8; 4]);

impl Over {
    /// 背景の色 `under` に重ねた画素。
    ///
    /// # 契約
    /// - 後: 不透明度は画素のまま。不透明度が 0 なら背景の成分で、他は、背景の成分に残りの不透明度を掛けて足し、255 で止めた値 @kani(gdiplus_laid_pixels) @test(sake::guests gdiphbm::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 成分はどの値でも
    #[must_use]
    pub fn onto(self, Background([under_blue, under_green, under_red, _]): Background) -> [u8; 4] {
        let [blue, green, red, alpha] = self.0;
        let mix = |top: u8, under: u8| if alpha == 0 { under } else { top.saturating_add(premultiplied(under, u8::MAX.saturating_sub(alpha))) };
        [mix(blue, under_blue), mix(green, under_green), mix(red, under_red), alpha]
    }
}
