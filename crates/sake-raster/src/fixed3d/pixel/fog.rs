//! 霧の濃さの決め方。

use crate::single::narrow;

/// 霧の濃さの決め方。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FogMode {
    /// 頂点の割合。変換した頂点なら反射の色のアルファ。
    Vertex,
    /// 奥行と濃さの積の指数。
    Exponential {
        /// D3DRS_FOGDENSITY。
        density: f32,
        /// 積を二乗するか (D3DFOG_EXP2)。
        squared: bool,
    },
    /// 奥行の一次式。
    Linear {
        /// D3DRS_FOGSTART。
        start: f32,
        /// D3DRS_FOGEND。
        end: f32,
    },
}

/// 番号で霧を選ぶときの、レンダーステートの値。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogRange {
    /// D3DRS_FOGSTART。
    pub start: f32,
    /// D3DRS_FOGEND。
    pub end: f32,
    /// D3DRS_FOGDENSITY。
    pub density: f32,
}

impl FogMode {
    /// 番号 `code` (D3DFOGMODE) の決め方。0 は頂点の割合。
    ///
    /// # 契約
    /// - 拒む: 0 から 3 でなければ `None`
    /// - 後: 番号と値の決め方 @test(sake_raster::fixed3d::pixel::fog::tests::a_fog_number_names_its_formula)
    #[must_use]
    pub const fn coded(code: u32, FogRange { start, end, density }: FogRange) -> Option<Self> {
        Some(match code {
            0 => Self::Vertex,
            1 => Self::Exponential { density, squared: false },
            2 => Self::Exponential { density, squared: true },
            3 => Self::Linear { start, end },
            _ => return None,
        })
    }

    /// 奥行 `z` の画素か頂点の、霧の掛からない割合。`own` は頂点の割合。
    ///
    /// # 契約
    /// - 後: 倍精度で求めて 0 から 1 で止めた割合 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(in crate::fixed3d) fn clear(self, z: f32, own: f32) -> f32 {
        let z = f64::from(z);
        let clear = match self {
            FogMode::Vertex => f64::from(own),
            FogMode::Exponential { density, squared } => {
                let thick = z * f64::from(density);
                libm::exp(if squared { -thick * thick } else { -thick })
            }
            FogMode::Linear { start, end } if start > end => 0.0,
            FogMode::Linear { start, end } => (f64::from(end) - z) / (f64::from(end) - f64::from(start)),
        };
        narrow(clear.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{FogMode, FogRange};

    proptest! {
        /// 指数の番号だけが濃さを、線形の番号だけが始まりと終わりを持ち、4 以上の番号は無い。
        #[test]
        fn a_fog_number_names_its_formula(code in 0u32..8, start in -8.0f32..8.0, end in -8.0f32..8.0, density in 0.0f32..4.0) {
            let mode = FogMode::coded(code, FogRange { start, end, density });
            prop_assert_eq!(mode.is_some(), code <= 3);
            let exponential = matches!(mode, Some(FogMode::Exponential { density: d, squared }) if d == density && squared == (code == 2));
            prop_assert_eq!(exponential, code == 1 || code == 2);
            let linear = matches!(mode, Some(FogMode::Linear { start: s, end: e }) if s == start && e == end);
            prop_assert_eq!(linear, code == 3);
        }
    }
}
