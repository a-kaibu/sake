//! 色の段と、誤差の散らし方。

use super::*;

/// DXT1 の塊の色の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Steps {
    /// 3 色と透明な黒。
    Three,
    /// 4 色。
    Four,
}

impl Steps {
    /// 端の間の段の (始めの端の重み, 終わりの端の重み)。
    pub(super) const fn weights(self) -> &'static [(f32, f32)] {
        match self {
            Steps::Three => &[(1.0, 0.0), (0.5, 0.5), (0.0, 1.0)],
            Steps::Four => &[(1.0, 0.0), (2.0 / 3.0, 1.0 / 3.0), (1.0 / 3.0, 2.0 / 3.0), (0.0, 1.0)],
        }
    }

    /// 始めの端から数えた段の、塊に書く番号。
    pub(super) const fn numbers(self) -> &'static [u32] {
        match self {
            Steps::Three => &[0, 2, 1],
            Steps::Four => &[0, 2, 3, 1],
        }
    }

    /// 段の番号の最大。
    pub(super) const fn last(self) -> f32 {
        match self {
            Steps::Three => 2.0,
            Steps::Four => 3.0,
        }
    }
}

/// 誤差拡散 (Floyd-Steinberg): 塊の中で、右・左下・下・右下へ誤差の 7・3・5・1/16 を配る。ディザ無しは何も足さない。
pub(super) struct Diffusion<const N: usize> {
    pub(super) on: bool,
    pub(super) carried: [[f32; N]; 16],
}

impl<const N: usize> Diffusion<N> {
    pub(super) const fn new(on: bool) -> Self {
        Diffusion { on, carried: [[0.0; N]; 16] }
    }

    /// `at` 番目の画素の値に、配られた誤差を足したもの。
    pub(super) fn with(&self, at: usize, value: [f32; N]) -> [f32; N] {
        match self.carried.get(at) {
            Some(carried) if self.on => {
                let mut value = value;
                for (value, carried) in value.iter_mut().zip(carried) {
                    *value = chop::add(*value, *carried);
                }
                value
            }
            _ => value,
        }
    }

    /// `at` 番目の画素の誤差 `miss` を配る。
    pub(super) fn spread(&mut self, at: usize, miss: [f32; N]) {
        if !self.on {
            return;
        }
        let column = at % 4;
        let below = at < 12;
        let shares = [(column != 3, 1, 7.0), (below && column != 0, 3, 3.0), (below, 4, 5.0), (below && column != 3, 5, 1.0)];
        for (reaches, step, sixteenths) in shares {
            if let Some(carried) = self.carried.get_mut(at.saturating_add(step)).filter(|_| reaches) {
                for (carried, miss) in carried.iter_mut().zip(miss) {
                    *carried = chop::add(*carried, chop::mul(miss, sixteenths / 16.0));
                }
            }
        }
    }
}
