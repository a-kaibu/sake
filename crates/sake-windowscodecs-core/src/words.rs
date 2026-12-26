//! 呼ぶだけの関数の引数と、語の組の読み方。Windows 実機との照合は guest/wicproxy.c。

use sake_image::Depth;

#[cfg(test)]
mod tests;

/// 通る最小の解像度。
const FINEST: f64 = f64::EPSILON;

/// 下の語と上の語に分けて渡された 64 ビットの値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

impl Halves {
    /// 二つの語を並べた倍精度の数。
    ///
    /// # 契約
    /// - 後: 下の語と上の語を並べたビットの数 @test(words_make_the_double_they_were_cut_from)
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[must_use]
    pub const fn double(self) -> f64 {
        let [a, b, c, d] = self.low.to_le_bytes();
        let [e, f, g, h] = self.high.to_le_bytes();
        f64::from_le_bytes([a, b, c, d, e, f, g, h])
    }

    /// 解像度として通る大きさか。
    ///
    /// # 契約
    /// - 後: 通る最小の数以上なら真、非数は偽 @kani(wic_resolutions_are_positive) @test(sake::guests wicproxy::the_default_host_matches_windows)
    #[must_use]
    pub fn fine(self) -> bool {
        self.double() >= FINEST
    }
}

/// `needed` の位の立つ番目の引数が、どれも 0 でないか。
///
/// # 契約
/// - 後: 印の付いた引数が全て 0 でないときだけ真 @kani(wic_proxies_need_their_arguments) @test(sake::guests wicproxy::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数と印はどの値でも
#[must_use]
pub fn supplied(args: &[u32], needed: u32) -> bool {
    let mut left = needed;
    for &arg in args {
        if left & 1 == 1 && arg == 0 {
            return false;
        }
        left = left.wrapping_shr(1);
    }
    true
}

/// 深さ `depth` の索引の画素が指せる色の数。
///
/// # 契約
/// - 後: 2 の、画素のビット数の乗 @test(a_depth_names_as_many_colors_as_its_bits)
#[must_use]
pub fn entries(depth: Depth) -> usize {
    usize::from(depth.mask()).wrapping_add(1)
}
