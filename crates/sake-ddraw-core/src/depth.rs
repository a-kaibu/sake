//! 描くときの深度とステンシルの試験の設定 (レンダーステートから)。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::fixed3d::{Compare, Stencil, StencilOp};
use sake_raster::soft3d::output::Deep;

use crate::devices::{Named, Rasterizer};
use crate::states::depth_compare_of;

/// 16 ビットの深度の DDPIXELFORMAT の 8 語。
const DEPTH16: [u32; 8] = [32, 0x400, 0, 16, 0, 0xffff, 0, 0];
/// 上の 24 ビットが深度で下の 8 ビットがステンシルの DDPIXELFORMAT の 8 語。
const DEPTH24_STENCIL8: [u32; 8] = [32, 0x4400, 0, 32, 8, 0xffff_ff00, 0xff, 0];

/// 装置の GUID の指すもの `named` の EnumZBufferFormats の並べる形式。
///
/// # 契約
/// - 後: RGB Emulation と MMX Emulation は 16 ビットとステンシル付き、ほかは 16 ビット (guest/ddzdraw.golden) @test(sake::guests ddzdraw::the_default_host_matches_windows) @test(software_devices_offer_a_stencil)
#[must_use]
pub const fn depth_formats(named: Named) -> &'static [[u32; 8]] {
    match named {
        Named::Drawing(Rasterizer::Rgb | Rasterizer::Mmx) => &[DEPTH16, DEPTH24_STENCIL8],
        Named::Drawing(Rasterizer::Hal | Rasterizer::Tnl | Rasterizer::Ramp) | Named::Reference | Named::Null | Named::Unknown => &[DEPTH16],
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
fn stencil_of(states: &[u32]) -> Stencil {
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
        /// ステンシル付きの深度を並べるのはソフトウェアの装置だけ。
        #[test]
        fn software_devices_offer_a_stencil(named in proptest::sample::select(crate::devices::DEVICES.map(|(_, named)| named).to_vec())) {
            let software = matches!(named, Named::Drawing(rasterizer) if rasterizer.draws_in_software());
            prop_assert_eq!(depth_formats(named).contains(&DEPTH24_STENCIL8), software);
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
