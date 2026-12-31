//! 浮動小数の描く先への混ぜ (guest/d3d11blendf.golden)。
//!
//! CI の Windows の描画装置は、元の色と係数を 0 と 1 の間に収めず、正規でない数を 0 にした単精度で掛けて足し、描く先の形へ書く。
//! 係数が ZERO の項は、相手が無限大や非数でも +0。

use super::*;
use super::super::math::flushed;
use crate::texel::encode::{drawn, held};

/// 単精度の非数を作る計算の答え (x86 の既定の非数)。
const MADE: u32 = 0xFFC0_0000;
/// 非数を静かな非数にする印。
const QUIET: u32 = 0x0040_0000;

/// 正規でない数を符号だけの 0 にした値。
///
/// # 契約
/// - 後: 正規の数と無限大と非数はそのまま @test(float_blending_keeps_the_measured_rules)
const fn tidy(value: f32) -> f32 {
    f32::from_bits(flushed(value))
}

/// `left` と `right` の計算の答え `made`。非数の語はどの計算機でも同じ (x86 の規則) にする。
///
/// # 契約
/// - 後: 非数は、左の非数、右の非数、作った非数の順の語 @test(float_blending_keeps_the_measured_rules)
const fn kept(made: f32, left: f32, right: f32) -> f32 {
    if !made.is_nan() {
        tidy(made)
    } else if left.is_nan() {
        f32::from_bits(left.to_bits() | QUIET)
    } else if right.is_nan() {
        f32::from_bits(right.to_bits() | QUIET)
    } else {
        f32::from_bits(MADE)
    }
}

impl Merge {
    /// 形 `format` の浮動小数の画素 `line` に、色の語 `source` を混ぜて書く。
    ///
    /// # 契約
    /// - 後: 書く要素だけが、混ぜた値を描く先の形にした語になる @test(float_blending_keeps_the_measured_rules) @test(sake::guests d3d11blendf::the_default_host_matches_windows)
    pub(super) fn floating(&self, format: u32, [color, alpha]: [&Mix; 2], source: Four<u32>, line: &mut [u8]) {
        let source = source.map(|word| tidy(f32::from_bits(word)));
        let target = held(format, line).map(tidy);
        let given = self.factor.map(tidy);
        let mut made = [0; 4];
        for (part, ((made, new), old)) in made.iter_mut().zip(source).zip(target).enumerate() {
            let mix = if part == 3 { alpha } else { color };
            let term = |value: f32, weight: Weight| {
                if weight == Weight::Zero {
                    return 0.0;
                }
                let share = tidy(weight.share(part, &source, &target, &given));
                kept(value * share, value, share)
            };
            let value = match mix.join {
                Join::Min => if old.is_nan() || new < old { new } else { old },
                Join::Max => if old.is_nan() || new > old { new } else { old },
                Join::Add | Join::Subtract | Join::Reverse => {
                    let (fresh, stays) = (term(new, mix.source), term(old, mix.target));
                    match mix.join {
                        Join::Subtract => kept(fresh - stays, fresh, stays),
                        Join::Reverse => kept(stays - fresh, stays, fresh),
                        Join::Add | Join::Min | Join::Max => kept(fresh + stays, fresh, stays),
                    }
                }
            };
            *made = value.to_bits();
        }
        drawn(format, made, self.mask, line);
    }
}
