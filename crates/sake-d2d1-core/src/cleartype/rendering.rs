//! 字の描き方の指定から、ClearType の描き方を決める。

use sake_vector::real::Real;
use super::{Strength, Tuning};

/// ClearType の字の、赤・緑・青の濃さの使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// そのまま (画素の並びが平らか RGB)。
    Rgb,
    /// 赤と青を入れ替える (画素の並びが BGR)。
    Bgr,
    /// 三色とも緑の濃さ (ClearType の強さが 0)。
    Green,
}

impl Order {
    /// 三色の濃さ `levels` (赤・緑・青) を、混ぜる色の順にする。
    ///
    /// # 契約
    /// - 後: 並べ方ごとの三色 @test(sake-d2d1-core cleartype::tests) @test(sake::guests d2dlevel::the_default_host_matches_windows)
    #[must_use]
    pub(super) const fn apply(self, [red, green, blue]: [u8; 3]) -> [u8; 3] {
        match self {
            Order::Rgb => [red, green, blue],
            Order::Bgr => [blue, green, red],
            Order::Green => [green; 3],
        }
    }
}

/// 描画の方法 (DWRITE_RENDERING_MODE) が決める、字の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// DEFAULT: ビットマップのある大きさはビットマップ、輪郭の大きさは縦横に滑らかにする。
    Default,
    /// ALIASED・GDI_CLASSIC・GDI_NATURAL・NATURAL: ビットマップのある大きさはビットマップ。輪郭の大きさは命令で整える形で、描けない。
    Hinted,
    /// NATURAL_SYMMETRIC: 輪郭の大きさは既定と同じ。
    Symmetric,
}

/// IDWriteRenderingParams から読んだ値で決まる、字の混ぜ方。
#[derive(Clone, Copy, Debug)]
pub struct Rendering {
    /// ガンマとコントラストの重み。
    pub tuning: Tuning,
    /// 三色の濃さの使い方。
    pub order: Order,
    /// 描画の方法。
    pub mode: Mode,
    /// 0 と 1 の間の ClearType の強さ (行ごとの濃さを [`Strength::mix`] で混ぜる)。
    pub strength: Option<Strength>,
}

impl Rendering {
    /// 読んだ値の並び `read` (ガンマ・コントラスト・ClearType の強さ・画素の並び・方法の順。描画の設定が無ければ空) の混ぜ方。
    ///
    /// # 契約
    /// - 拒む: 並びが空でも 5 個でもないか、ClearType の強さが 0 から 1 でないか (NaN も)、方法が 0 から 5 でないか、重みを作れないガンマとコントラストは `None`
    /// - 後: 空なら機械の設定。そうでなければ読んだ値の混ぜ方 @test(sake-d2d1-core cleartype::tests)
    #[must_use]
    pub fn read(read: &[u32]) -> Option<Rendering> {
        match *read {
            [] => Some(Rendering { tuning: Tuning::MACHINE, order: Order::Rgb, mode: Mode::Default, strength: None }),
            [gamma, contrast, level, geometry, mode] => {
                let level = Real::from_bits(level);
                if !(level.larger(Real::ZERO).smaller(Real::ONE).equals(level)) {
                    return None;
                }
                let tuning = Tuning::new(Real::from_bits(gamma), Real::from_bits(contrast))?;
                let order = match geometry {
                    _ if level.is_zero() => Order::Green,
                    2 => Order::Bgr,
                    _ => Order::Rgb,
                };
                let strength = (!level.is_zero() && !level.equals(Real::ONE)).then_some(Strength(level));
                let mode = match mode {
                    0 => Mode::Default,
                    1..=4 => Mode::Hinted,
                    5 => Mode::Symmetric,
                    _ => return None,
                };
                Some(Rendering { tuning, order, mode, strength })
            }
            _ => None,
        }
    }
}
