//! 隣り合うテクセルと段の値をまとめる演算。

use super::*;

/// 混ぜる値の種類。
pub(in crate::shading) trait Mixed: Copy + Default + PartialOrd {
    /// 端数 0 の混ぜが値を変えうるか。無限大と非数は 0 を掛けても非数になる。
    const ZERO_SHARE_MIXES: bool;

    /// [`Mixed::toward`] の足し算を、差の側から先に読むもの。二つとも非数なら差の非数が残る。
    ///
    /// # 契約
    /// - 後: 非数でなければ [`Mixed::toward`] と同じ
    fn toward_from_step(self, other: Self, share: i32) -> Self;

    /// `self` から `other` へ `share` / 256 だけ進めた値。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の混ぜ
    fn toward(self, other: Self, share: i32) -> Self;

    /// 同じ重みで足す二点の、半分ずつの和。
    ///
    /// # 契約
    /// - 後: 整数は半分にする時に端数を切り捨てる @test(sake::guests d3d11aniso::the_default_host_matches_windows)
    fn halves(self, other: Self) -> Self;
}

impl Mixed for i32 {
    const ZERO_SHARE_MIXES: bool = false;

    /// 整数は読む順で変わらない。
    fn toward_from_step(self, other: Self, share: i32) -> Self {
        self.toward(other, share)
    }

    /// 差と端数の積の 1/256 を切り捨てる。
    ///
    /// # 契約
    /// - 後: 端数 0 なら `self` @test(texels_are_mixed_in_order)
    fn toward(self, other: Self, share: i32) -> Self {
        self.saturating_add(other.saturating_sub(self).saturating_mul(share) >> 8)
    }

    /// 半分ずつの和。
    fn halves(self, other: Self) -> Self {
        (self >> 1).saturating_add(other >> 1)
    }
}

impl Mixed for f32 {
    const ZERO_SHARE_MIXES: bool = true;

    /// 差の積に値を足す。
    ///
    /// # 契約
    /// - 後: 三つの演算は [`arithmetic`] @test(texels_are_mixed_in_order) @test(sake::guests d3d11nanmix::the_default_host_matches_windows)
    fn toward_from_step(self, other: Self, share: i32) -> Self {
        let step = arithmetic(arithmetic(other, self, |a, b| a - b), math::from_int(share) / 256.0, |a, b| a * b);
        arithmetic(step, self, |a, b| a + b)
    }

    /// 差に端数を掛けて足す。
    ///
    /// # 契約
    /// - 後: 三つの演算は [`arithmetic`] @test(texels_are_mixed_in_order) @test(sake::guests d3d11texels::the_default_host_matches_windows)
    fn toward(self, other: Self, share: i32) -> Self {
        let step = arithmetic(arithmetic(other, self, |a, b| a - b), math::from_int(share) / 256.0, |a, b| a * b);
        arithmetic(self, step, |a, b| a + b)
    }

    /// 半分ずつの和。
    fn halves(self, other: Self) -> Self {
        arithmetic(arithmetic(self, 0.5, |a, b| a * b), arithmetic(other, 0.5, |a, b| a * b), |a, b| a + b)
    }
}

/// `act` の一回の単精度の演算。非正規化数は入力も結果も符号だけを残した 0、非数は先の入力を静かな非数にして返し、
/// 数でない結果は `0xFFC0_0000`。
///
/// # 契約
/// - 後: 結果は非正規化数でない @test(mixing_keeps_no_small_values)
pub(super) fn arithmetic<F: Fn(f32, f32) -> f32>(a: f32, b: f32, act: F) -> f32 {
    let flushed = |value: f32| f32::from_bits(math::flushed(value));
    let quiet = |value: f32| f32::from_bits(value.to_bits() | 0x0040_0000);
    let (a, b) = (flushed(a), flushed(b));
    if a.is_nan() {
        return quiet(a);
    }
    if b.is_nan() {
        return quiet(b);
    }
    let made = act(a, b);
    if made.is_nan() { f32::from_bits(0xFFC0_0000) } else { flushed(made) }
}

/// 四つの要素を一つずつまとめた値。重みの付く混ぜ方は端数が 0 でも混ぜ、小さい値か大きい値を選ぶ方は端数が 0 の相手を見ない。
///
/// 1 画素に何度も呼ぶので呼び出し元へ展開し、混ぜ方の分岐は要素の輪の外に置く。
///
/// # 契約
/// - 後: 混ぜ方は要素ごとの [`Mixed::toward`]、選ぶ方は端数が 0 でなければ小さいか大きい要素 @test(sake::guests d3d11compare::the_default_host_matches_windows)
#[inline]
pub(super) fn across<T: Mixed>(reduction: Reduction, mut from: Four<T>, to: Four<T>, share: i32) -> Four<T> {
    match reduction {
        Reduction::Weighted | Reduction::Compare(_) => {
            for (from, to) in from.iter_mut().zip(to) {
                *from = from.toward(to, share);
            }
        }
        Reduction::Minimum if share != 0 => {
            for (from, to) in from.iter_mut().zip(to) {
                if to < *from {
                    *from = to;
                }
            }
        }
        Reduction::Maximum if share != 0 => {
            for (from, to) in from.iter_mut().zip(to) {
                if to > *from {
                    *from = to;
                }
            }
        }
        Reduction::Minimum | Reduction::Maximum => {}
    }
    from
}

/// [`across`] の、重みの付く混ぜを差の側から足すもの。段の間と、広げるときの縦の混ぜに使う。
///
/// # 契約
/// - 後: 混ぜ方は要素ごとの [`Mixed::toward_from_step`]、選ぶ方は [`across`] @test(sake::guests d3d11nanmix::the_default_host_matches_windows)
#[inline]
pub(super) fn across_from_step<T: Mixed>(reduction: Reduction, mut from: Four<T>, to: Four<T>, share: i32) -> Four<T> {
    match reduction {
        Reduction::Weighted | Reduction::Compare(_) => {
            for (from, to) in from.iter_mut().zip(to) {
                *from = from.toward_from_step(to, share);
            }
            from
        }
        Reduction::Minimum | Reduction::Maximum => across(reduction, from, to, share),
    }
}

/// 端数が 0 でなければ [`across`]。
///
/// # 契約
/// - 後: 端数が 0 なら `from`
#[inline]
pub(super) fn toward<T: Mixed>(reduction: Reduction, mut from: Four<T>, to: Four<T>, share: i32) -> Four<T> {
    if share != 0 {
        from = across(reduction, from, to, share);
    }
    from
}
