//! 描くときの深度とステンシルの試験の設定 (レンダーステートから)。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::fixed3d::{Compare, Grain, Stencil, StencilOp};
use sake_raster::surface::blit::Masked;
use sake_raster::soft3d::output::Deep;

use crate::devices::{Named, Rasterizer};
use crate::hal::PixelMasks;
use crate::states::depth_compare_of;

/// 16 ビットの深度の DDPIXELFORMAT の 8 語。
const DEPTH16: [u32; 8] = [32, 0x400, 0, 16, 0, 0xffff, 0, 0];
/// 上の 24 ビットが深度で下の 8 ビットがステンシルの DDPIXELFORMAT の 8 語。
const DEPTH24_STENCIL8: [u32; 8] = [32, 0x4400, 0, 32, 8, 0xffff_ff00, 0xff, 0];

/// HAL の装置の並べる、ほかの 32 ビットの形式と 24 ビットの形式。
const DEPTH32: [u32; 8] = [32, 0x400, 0, 32, 0, 0xffff_ff00, 0, 0];
/// 深度が下の 24 ビットでステンシルが上の 8 ビット。
const STENCIL8_DEPTH24: [u32; 8] = [32, 0x4400, 0, 32, 8, 0x00ff_ffff, 0xff00_0000, 0];
/// 深度が下の 24 ビット。
const LOW_DEPTH32: [u32; 8] = [32, 0x400, 0, 32, 0, 0x00ff_ffff, 0, 0];
/// Lock すると 16 ビットの、24 ビットの深度。
const DEPTH24: [u32; 8] = [32, 0x400, 0, 24, 0, 0x00ff_ffff, 0, 0];

/// 装置の GUID の指すもの `named` の EnumZBufferFormats の並べる形式。
///
/// # 契約
/// - 後: RGB Emulation と MMX Emulation は 16 ビットとステンシル付き、HAL と T&L HAL は 6 つ、ほかは 16 ビット (guest/ddzdraw.golden・ddzhal.golden) @test(sake::guests ddzdraw::the_default_host_matches_windows) @test(sake::guests ddzhal::the_default_host_matches_windows) @test(stencils_are_offered_where_measured)
#[must_use]
pub const fn depth_formats(named: Named) -> &'static [[u32; 8]] {
    match named {
        Named::Drawing(Rasterizer::Rgb | Rasterizer::Mmx) => &[DEPTH16, DEPTH24_STENCIL8],
        Named::Drawing(Rasterizer::Hal | Rasterizer::Tnl) => &[DEPTH16, DEPTH32, DEPTH24_STENCIL8, STENCIL8_DEPTH24, LOW_DEPTH32, DEPTH24],
        Named::Drawing(Rasterizer::Ramp) | Named::Reference | Named::Null | Named::Unknown => &[DEPTH16],
    }
}

/// 装置の GUID の指すもの `named` の IDirect3D3::EnumZBufferFormats の並べる形式。`None` は E_INVALIDARG。
///
/// # 契約
/// - 拒む: MMX Emulation・T&L HAL・知らない GUID は `None` (guest/d3d3zfmt.golden)
/// - 後: Reference と NULL の装置は空。ほかは [`depth_formats`] と同じ @test(the_third_root_refuses_what_windows_refuses)
#[must_use]
pub const fn third_root_depth_formats(named: Named) -> Option<&'static [[u32; 8]]> {
    match named {
        Named::Drawing(Rasterizer::Rgb | Rasterizer::Hal | Rasterizer::Ramp) => Some(depth_formats(named)),
        Named::Reference | Named::Null => Some(&[]),
        Named::Drawing(Rasterizer::Mmx | Rasterizer::Tnl) | Named::Unknown => None,
    }
}

/// HAL の装置の深度の面の画素の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HalDepth {
    /// 16 ビットの深度。
    Sixteen,
    /// 下の 24 ビットが深度の 32 ビット。深度のマスクの欄がどちらでも同じ (guest/ddzhal.golden)。
    Packed {
        /// 上の 8 ビットがステンシルか。
        stencil: bool,
    },
}

impl HalDepth {
    /// 形式の旗、ビット数、ステンシルのビット数と深度とステンシルのマスク。描いた値を測っていない形式は `None`。
    ///
    /// # 契約
    /// - 後: [`depth_formats`] の 24 ビットのほかの形式 @test(stencils_are_offered_where_measured)
    #[must_use]
    pub const fn of(format: PixelMasks) -> Option<Self> {
        let PixelMasks { flags, four_cc: _, bits, masks } = format;
        match (flags, bits, masks) {
            (0x400, 16, _) => Some(Self::Sixteen),
            (0x400, 32, [_, 0xffff_ff00 | 0x00ff_ffff, _, _]) => Some(Self::Packed { stencil: false }),
            (0x4400, 32, [8, 0xffff_ff00, 0xff, _] | [8, 0x00ff_ffff, 0xff00_0000, _]) => Some(Self::Packed { stencil: true }),
            _ => None,
        }
    }

    /// Clear が画素に書く値と桁。`z` は深度、`stencil` はステンシルの値で、消さない方は `None`。
    ///
    /// # 契約
    /// - 後: ステンシル付きは、消さない方の桁を含まない @test(hal_clears_keep_the_other_part)
    #[must_use]
    pub fn clearing(self, z: Option<f32>, stencil: Option<u8>) -> Masked {
        match self {
            Self::Sixteen => Deep::Sixteen.clearing(z, None),
            Self::Packed { stencil: own } => {
                let (value, mask) = z.map(|z| (Grain::TwentyFour.depth(z), if own { 0x00ff_ffff } else { u32::MAX })).absent(Absent::Omitted, (0, 0));
                match stencil.filter(|_| own) {
                    Some(stencil) => Masked { value: value | u32::from(stencil) << 24, mask: mask | 0xff00_0000 },
                    None => Masked { value, mask },
                }
            }
        }
    }

    /// 描くときの深度の値の細かさ。
    #[must_use]
    pub const fn grain(self) -> Grain {
        match self {
            Self::Sixteen => Grain::Sixteen,
            Self::Packed { .. } => Grain::TwentyFour,
        }
    }

    /// ステンシルがあるか。
    #[must_use]
    pub const fn has_stencil(self) -> bool {
        matches!(self, Self::Packed { stencil: true })
    }
}

/// 描くときの深度の面の試験。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tests {
    /// 深度の比べ方。
    pub compare: Compare,
    /// 通った画素の深度を書くか。
    pub write: bool,
    /// ステンシルの試験。
    pub stencil: Option<Stencil>,
}

/// 深度の面の形式 `format` の描画の試験。深度の面を読み書きしないなら `None`。
///
/// 深度のテストはレンダーステート 7、ステンシルは 52 で、どちらも切れていれば面に触れない。深度のテストが切れていて
/// ステンシルだけなら、深度はいつも通して書かない (guest/ddzdraw.golden の zoff)。
///
/// # 契約
/// - 後: ステンシルは 8 ビットのステンシルのある形式だけ @test(stencils_need_a_stencil_format)
#[must_use]
pub fn tests_of(states: &[u32], format: Deep) -> Option<Tests> {
    let set = |index: usize| states.get(index).is_some_and(|value| *value != 0);
    let deep = set(7);
    let stencil = match format {
        Deep::Stenciled => set(52).then(|| stencil_of(states)),
        Deep::Sixteen | Deep::ThirtyTwo => None,
    };
    if !deep && stencil.is_none() {
        return None;
    }
    let compare = if deep { depth_compare_of(states) } else { Compare::Always };
    Some(Tests { compare, write: deep && set(14), stencil })
}

/// レンダーステート 53 から 59 のステンシルの試験。列挙の外の値は、比べ方は ALWAYS、変え方は KEEP (どちらも既定)。
pub(crate) fn stencil_of(states: &[u32]) -> Stencil {
    let word = |index: usize| states.get(index).copied().absent(Absent::NotFound, 0);
    let low = |index: usize| {
        let [low, ..] = word(index).to_le_bytes();
        low
    };
    let then = [53, 54, 55].map(|index| StencilOp::of(word(index)).absent(Absent::NotFound, StencilOp::Keep));
    let compare = Compare::of(word(56)).absent(Absent::NotFound, Compare::Always);
    Stencil { compare, reference: low(57), mask: low(58), write: low(59), then }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// ステンシル付きの深度を並べるのは、描く仕組みのうち Ramp のほか。HAL の並べる 24 ビットのほかの形式は描ける形。
        #[test]
        fn stencils_are_offered_where_measured(named in proptest::sample::select(crate::devices::DEVICES.map(|(_, named)| named).to_vec())) {
            let offered = depth_formats(named).contains(&DEPTH24_STENCIL8);
            prop_assert_eq!(offered, matches!(named, Named::Drawing(rasterizer) if rasterizer != Rasterizer::Ramp));
            for [_, flags, _, bits, stencil_bits, z, s, last] in depth_formats(named) {
                prop_assert_eq!(HalDepth::of(PixelMasks { flags: *flags, four_cc: 0, bits: *bits, masks: [*stencil_bits, *z, *s, *last] }).is_some(), *bits != 24);
            }
        }

        /// IDirect3D3 が並べる形式は、答える装置なら空か [`depth_formats`] のもの。断るのは MMX・T&L HAL・知らない GUID だけ。
        #[test]
        fn the_third_root_refuses_what_windows_refuses(named in proptest::sample::select(crate::devices::DEVICES.map(|(_, named)| named).to_vec())) {
            let refused = matches!(named, Named::Drawing(Rasterizer::Mmx | Rasterizer::Tnl) | Named::Unknown);
            let listed = third_root_depth_formats(named);
            prop_assert_eq!(listed.is_none(), refused);
            prop_assert!(listed.is_none_or(|formats| formats.is_empty() || formats == depth_formats(named)));
        }

        /// ステンシルがあるのはステンシル付きの形だけで、深度の細かさは面のビット数。
        #[test]
        fn hal_forms_keep_their_grain(stencil: bool) {
            let packed = HalDepth::Packed { stencil };
            prop_assert_eq!(packed.has_stencil(), stencil);
            prop_assert!(!HalDepth::Sixteen.has_stencil());
            prop_assert_eq!(packed.grain(), Grain::TwentyFour);
            prop_assert_eq!(HalDepth::Sixteen.grain(), Grain::Sixteen);
        }

        /// HAL の消去は、消さない深度やステンシルの桁を書かない。
        #[test]
        fn hal_clears_keep_the_other_part(z in proptest::option::of(0.0f32..1.0), stencil in proptest::option::of(any::<u8>())) {
            let made = HalDepth::Packed { stencil: true }.clearing(z, stencil);
            prop_assert_eq!(made.value & !made.mask, 0);
            prop_assert_eq!(made.mask & 0x00ff_ffff != 0, z.is_some());
            prop_assert_eq!(made.mask & 0xff00_0000 != 0, stencil.is_some());
        }

        /// ステンシルは形式にあって有効なときだけ、深度の書き込みは深度のテストがあるときだけ。
        #[test]
        fn stencils_need_a_stencil_format(states in proptest::collection::vec(0u32..9, 60), which in 0u8..3) {
            let format = [Deep::Sixteen, Deep::ThirtyTwo, Deep::Stenciled].into_iter().nth(usize::from(which)).unwrap_or(Deep::Sixteen);
            let on = |index: usize| states.get(index).is_some_and(|value| *value != 0);
            let made = tests_of(&states, format);
            let stenciled = format == Deep::Stenciled && on(52);
            prop_assert_eq!(made.is_some(), on(7) || stenciled);
            if let Some(tests) = made {
                prop_assert_eq!(tests.stencil.is_some(), stenciled);
                prop_assert_eq!(tests.write, on(7) && on(14));
            }
        }
    }
}
