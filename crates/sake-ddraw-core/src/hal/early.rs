//! Direct3D 5・6 の HAL の装置の状態を、Direct3D 7 の状態の形に直す。
//!
//! 実機 (guest/d3d6hal.golden): 画面座標の頂点の描画は Direct3D 7 の装置と同じ画素になる。テクスチャの段 0 は、
//! レンダーステートと段の状態の後から変えた方 ([`crate::texels::Texels`]) が効く。

use sake_num::{Absent, OrAbsent as _};

use crate::devices::{Edition, Rasterizer};
use crate::legacy::first_state;
use crate::states::state_default;
use crate::texels::Texels;

/// 段の状態へ移るレンダーステート (TEXTUREHANDLE・TEXTUREADDRESS・TEXTUREMAG・TEXTUREMIN・TEXTUREMAPBLEND・BORDERCOLOR・ADDRESSU・ADDRESSV)。
const MOVED: [usize; 8] = [1, 3, 17, 18, 21, 43, 44, 45];

/// 描くときに効く状態: レンダーステートと、書いた段の状態 (段, ステート, 値)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// レンダーステート (番号の順)。段の状態へ移るものは既定。
    pub states: Vec<u32>,
    /// 段の状態。
    pub stages: Vec<(u32, u32, u32)>,
}

/// 版の古い装置の状態 `states`・段の状態 `written`・段 0 の効く状態 `texels` から、描くときの状態を組む。
///
/// `opaque` は段 0 のテクスチャが透明さを持たないこと。混ぜ方の MODULATE は、そのときアルファを頂点から取る。
///
/// # 契約
/// - 後: 移るレンダーステートは既定で、段 0 は `texels` の状態、ほかの段は `written` のまま @test(sake_ddraw_core::hal::early::tests::stage_zero_comes_from_the_texels)
#[must_use]
pub fn seen(states: &[u32], written: &[(u32, u32, u32)], (edition, texels, opaque): (Edition, &Texels, bool)) -> Seen {
    const ALPHAOP: u32 = 4;
    const SELECTARG2: u32 = 3;
    let states = (0..)
        .zip(states)
        .map(|(index, value)| {
            // 移るものと、版の古い装置だけの番号の作ったときの値は、何にも効かない。
            let idle = index == 0 || MOVED.contains(&index) || !super::state_is_measured(index, *value) && first_state(edition, index) == Some(*value);
            if idle { state_default(Rasterizer::Hal, index).absent(Absent::Unset, 0) } else { *value }
        })
        .collect();
    let mut stages: Vec<(u32, u32, u32)> = written.iter().copied().filter(|(stage, _, _)| *stage != 0).collect();
    stages.extend(texels.changed().map(|(index, value)| (0, index, value)));
    if texels.loose() && opaque {
        stages.retain(|(stage, index, _)| (*stage, *index) != (0, ALPHAOP));
        stages.push((0, ALPHAOP, SELECTARG2));
    }
    Seen { states, stages }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::texels::Put;

    proptest! {
        #[test]
        fn stage_zero_comes_from_the_texels(index in 1..24u32, value: u32, handle: u32, opaque: bool) {
            let mut texels = Texels::default();
            texels.put(Put { index, value });
            let seen = seen(&[0, handle], &[(0, index, value.wrapping_add(1)), (1, index, value)], (Edition::Third, &texels, opaque));
            prop_assert_eq!(seen.states.get(1), Some(&state_default(Rasterizer::Hal, 1).unwrap_or(0)));
            prop_assert!(seen.stages.contains(&(0, index, value)));
            prop_assert!(seen.stages.contains(&(1, index, value)));
            prop_assert!(!seen.stages.contains(&(0, index, value.wrapping_add(1))));
        }
    }
}
