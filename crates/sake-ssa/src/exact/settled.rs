//! 丸めの扱いと、仮定できる値の範囲。

use sake_ordered::BTreeMap;
use sake_cpu::ieee::Size;
use crate::ir::Value;

/// 計算する欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Extent {
    /// 最下位の一つ。
    Low,
    /// 全て。
    All,
}

impl Extent {
    /// 計算する欄を 1 にした、欄の最上位のビットの集まり ([`Packed::Mask`]) の覆い。
    #[flux_rs::spec(fn(Extent, Size) -> u64{v: v == 1 || v == 3 || v == 15})]
    pub(super) const fn cover(self, size: Size) -> u64 {
        match (self, size) {
            (Extent::Low, _) => 1,
            (Extent::All, Size::Single) => 0xF,
            (Extent::All, Size::Double) => 3,
        }
    }
}

/// 不正確の印について、持ち上げが仮定すること。印は一度立つと、プログラムが消すまで立ったままになる。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rounding {
    /// 立っている: 丸めた計算も、印を変えずに済む。
    #[default]
    Rounded,
    /// まだ立っていない: 誤差の無い計算だけが、印を変えずに済む。計算ごとに誤差が無いことを確かめる ([`lossless::Lossless`])。
    Exact,
    /// 立っていて、実行器の Wasm の積和 (`relaxed_madd`) が一度だけ丸めると確かめてある: 積和を一つの演算で求める。
    Fused,
}

/// ブロックの中で、もう確かめた事。
#[derive(Debug, Default)]
pub(crate) struct Settled {
    /// 不正確の印について仮定すること。
    pub(crate) rounding: Rounding,
    /// 制御の語が、丸めが既定で不正確の印が立っている形である。
    pub(crate) steady: bool,
    /// 制御の語の、印の他の所が既定の形である。
    pub(crate) plain: bool,
    /// 非正規化数でも NaN でもない欄の、大きさと範囲。
    pub(super) readable: BTreeMap<Value, (Size, Extent)>,
}

impl Settled {
    /// # 契約
    /// - 後: 不正確の印について `rounding` を仮定し、まだ何も確かめていない @test(exact_x64_floats_match_the_reference_at_the_edges)
    pub(crate) fn new(rounding: Rounding) -> Settled {
        Settled { rounding, ..Settled::default() }
    }
}

/// 大きさごとの境の値。
pub(super) struct Bounds {
    /// 最小の正規化数。
    pub(super) least: u64,
    /// 無限大。
    pub(super) infinity: u64,
}

/// 大きさ `size` の境の値のビット。
pub(super) const fn bounds(size: Size) -> Bounds {
    match size {
        Size::Single => Bounds { least: 0x0080_0000, infinity: 0x7F80_0000 },
        Size::Double => Bounds { least: 0x0010_0000_0000_0000, infinity: 0x7FF0_0000_0000_0000 },
    }
}

/// 単精度の最小の正規化数の、倍精度のビット。
pub(super) const LEAST_SINGLE: u64 = 0x3810_0000_0000_0000;
