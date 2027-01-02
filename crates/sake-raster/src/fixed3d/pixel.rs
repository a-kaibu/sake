//! 画素の試験と、描く先への書き込み。
//!
//! 順: 反射の色を足す (D3D9.SPECULAR)、霧 (D3D9.FOG)、アルファの試験 (D3D9.ALPHATEST: 8 ビットの値どうし)、ステンシル (D3D9.STENCIL)、深度
//! (D3D9.DEPTH: 24 ビットへ、半分は偶数へ丸めた値)、混ぜ ([`super::blend`])、書く段の選択 (D3D9.COLORWRITE)。

mod stencil;

pub use self::stencil::{Compare, StencilOp, Stencil, Depth, AlphaTest};

use sake_num::{Absent, OrAbsent as _};
use super::blend::Blend;
use super::color::{Rgba, bounded, color, share};
use super::format::Format;
use super::program::Shade;
use super::stage::{Chain, Varied};
use sake_mem::guest::host_len;
use crate::single::{floor_i32, narrow};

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

/// 霧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    /// 濃さの決め方。
    pub mode: FogMode,
    /// 奥行の代わりに、カメラからの隔たり (同次の座標) で決めるか。
    pub far: bool,
    /// 色 (D3DCOLOR)。
    pub color: u32,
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
    /// - 後: 番号と値の決め方 @test(sake_raster::fixed3d::pixel::tests::a_fog_number_names_its_formula)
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
    pub(super) fn clear(self, z: f32, own: f32) -> f32 {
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

impl Fog {
    /// 色 `under` に霧を掛けた色。`z` は奥行、`own` は頂点の割合。
    ///
    /// # 契約
    /// - 後: 倍精度で求めて 0 から 1 で止めた割合の、単精度の混ぜ。アルファは変わらない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn over(&self, [red, green, blue, alpha]: Rgba, z: f32, own: f32) -> Rgba {
        let clear = self.mode.clear(z, own);
        let [fr, fg, fb, _] = color(self.color);
        let mix = |value: f32, fog: f32| clear * value + (1.0 - clear) * fog;
        [mix(red, fr), mix(green, fg), mix(blue, fb), alpha]
    }
}

/// 画素の色を求めた後の状態。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    /// 反射の色を足すか (D3DRS_SPECULARENABLE)。
    pub specular: bool,
    /// 霧。
    pub fog: Option<Fog>,
    /// アルファの試験。
    pub alpha: Option<AlphaTest>,
    /// 深度の試験。
    pub depth: Option<Depth>,
    /// ステンシルの試験。
    pub stencil: Option<Stencil>,
    /// 描く先との混ぜ。
    pub blend: Option<Blend>,
    /// 書く段 (D3DRS_COLORWRITEENABLE)。
    pub lanes: u32,
    /// ビューポートの手前と奥の奥行。書く深度をこの間で止める。
    pub range: [f32; 2],
}

/// 描く先。
#[derive(Debug)]
pub struct Target<'a> {
    /// 幅。
    pub width: u16,
    /// 高さ。
    pub height: u16,
    /// 一行のバイト数。
    pub pitch: usize,
    /// 形式。
    pub format: Format,
    /// 上の行からの画素。
    pub pixels: &'a mut [u8],
    /// 深度の面。
    pub depths: Option<Depths<'a>>,
}

/// 深度の値の細かさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grain {
    /// 16 ビット。
    Sixteen,
    /// 24 ビット。
    TwentyFour,
}

/// 深度の面。
#[derive(Debug)]
pub struct Depths<'a> {
    /// 深度の値の細かさ。
    pub grain: Grain,
    /// 一行の画素の数。
    pub pitch: usize,
    /// 画素ごとの、深度 (上の 24 ビット) とステンシル (下の 8 ビット)。
    pub pixels: &'a mut [u32],
    /// 深度のテストがあるとき、奥行が 1 以上の画素を描かないか (Direct3D 7 の HAL の装置。guest/ddzhal.golden の far と slope)。
    pub stops_at_far: bool,
}

impl Grain {
    /// 奥行 `z` の整数。掛けた答えは単精度で丸まる (頂点の奥行もシェーダーの書いた奥行も同じ)。
    ///
    /// # 契約
    /// - 後: 0 から 1 で止めて単精度で一番大きい整数を掛け、最も近い整数 (半分は偶数) へ丸めた値。NaN は 0 @kani(fixed3d_depths) @test(sake::guests d3d8psz::the_default_host_matches_windows)
    #[must_use]
    pub fn depth(self, z: f32) -> u32 {
        let most = match self {
            Grain::Sixteen => 65_535.0_f32,
            Grain::TwentyFour => 16_777_215.0_f32,
        };
        floor_i32(f64::from((bounded(z) * most).round_ties_even())).unsigned_abs()
    }
}

impl Output {
    /// 深度とステンシル `stored` の画素に奥行の整数 `new` を描くか。`stored` を書き換える。
    ///
    /// # 契約
    /// - 後: 両方の試験を通れば真。ステンシルは試験の答えで変わり、深度は通ったときだけ書く @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut u32, u32) -> bool)]
    fn passes(&self, stored: &mut u32, new: u32) -> bool {
        let near = self.depth.is_none_or(|test| test.compare.holds(new, *stored >> 8));
        if let Some(stencil) = self.stencil {
            let [old, ..] = stored.to_le_bytes();
            let (passed, made) = stencil.applied(old, near);
            *stored = (*stored & !0xFF) | u32::from(made);
            if !passed {
                return false;
            }
        }
        if near && self.depth.is_some_and(|test| test.write) {
            *stored = (new << 8) | (*stored & 0xFF);
        }
        near
    }

    /// 値 `input` の画素の、段の色 `made` に反射の色と霧を足した色。
    ///
    /// # 契約
    /// - 後: 反射の色は 1 で止める @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn finished<V: Varied>(&self, made: Rgba, input: &V) -> Rgba {
        if !self.specular && self.fog.is_none() {
            return made;
        }
        let ([red, green, blue, alpha], [r, g, b, _], own) = (made, input.specular(), input.fog());
        let made = if self.specular { [(red + r).min(1.0), (green + g).min(1.0), (blue + b).min(1.0), alpha] } else { made };
        self.fog.map(|fog| fog.over(made.map(|value| value.clamp(0.0, 1.0)), if fog.far { input.distance() } else { input.depth() }, own)).absent(Absent::Omitted, made)
    }

    /// 描く先 `target` の画素 (`x`, `y`) に、段の手順 `chain` の色を描く。
    ///
    /// # 契約
    /// - 後: 試験を通れば、混ぜて段を選んだ色。描く先の外なら何もしない @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, [u16; _], &Chain, &V))]
    pub(super) fn draw<V: Varied>(&self, target: &mut Target<'_>, pixel: [u16; 2], chain: &Chain<'_>, input: &V) {
        self.put(target, pixel, input, chain.kills() || chain.deepens(), || chain.color(input));
    }

    /// 描く先の画素 (`x`, `y`) に、`made` の作る色を試して書く。`discards` は `made` が画素を捨てるか奥行を書くことがあるか。
    ///
    /// # 契約
    /// - 後: [`Self::draw`] の色を `made` が作った色にしたもの @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &mut Target, [u16; _], &V, bool, F))]
    pub(super) fn put<V: Varied, F: Fn() -> Option<Shade>>(&self, target: &mut Target<'_>, [x, y]: [u16; 2], input: &V, discards: bool, made: F) {
        if x >= target.width || y >= target.height {
            return;
        }
        let (column, row) = (host_len(u32::from(x)), host_len(u32::from(y)));
        let bytes = target.format.bytes();
        let start = row.saturating_mul(target.pitch).saturating_add(column.saturating_mul(bytes));
        let Some(pixel) = target.pixels.get_mut(start..start.saturating_add(bytes)) else { return };
        let [near, far] = self.range;
        // `written` はシェーダーの書いた奥行。無ければ補間した奥行で、どちらも描く範囲に止める。
        let mut tested = |written: Option<f32>| {
            let Some(depths) = target.depths.as_mut() else { return true };
            let stored = depths.pixels.get_mut(row.saturating_mul(depths.pitch).saturating_add(column));
            let at = written.absent(Absent::Omitted, input.depth());
            if depths.stops_at_far && self.depth.is_some() && at >= 1.0 {
                return false;
            }
            let new = depths.grain.depth(at.max(near).min(far));
            stored.is_some_and(|stored| self.passes(stored, new))
        };
        // アルファの試験と捨てる画素と奥行の書き込みが無ければ、隠れた画素の色は求めない。
        let made = if self.alpha.is_some() || discards {
            // 捨てる画素は、深度とステンシルを書かない。
            let Some(shade) = made() else { return };
            let made = self.finished(shade.color, input);
            let [_, _, _, alpha] = made;
            if self.alpha.is_some_and(|test| !test.compare.holds(alpha, share(test.reference))) || !tested(shade.depth) {
                return;
            }
            made
        } else {
            if !tested(None) {
                return;
            }
            let Some(shade) = made() else { return };
            self.finished(shade.color, input)
        };
        let all = self.lanes & 0xF == 0xF;
        if self.blend.is_none() && all {
            target.format.write(made, pixel);
            return;
        }
        let old = target.format.real(pixel, 0, &[]);
        let made = self.blend.map(|blend| blend.mixed(made, old, (target.format.mixes_whole(), target.format.is_padded()))).absent(Absent::Omitted, made);
        let mut kept = made;
        for ((value, old), bit) in kept.iter_mut().zip(old).zip([1, 2, 4, 8]) {
            if self.lanes & bit == 0 {
                *value = old;
            }
        }
        target.format.write(kept, pixel);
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
