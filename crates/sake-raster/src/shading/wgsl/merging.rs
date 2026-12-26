//! `output.wgsl` の読む、試し方と混ぜ方の語の並べ方。

use super::super::output::{Compare, Join, Keep, Merge, Mix, Side, Test, Weight};

/// 比べ方の番号 (D3D11_COMPARISON_FUNC)。
///
/// # 契約
/// - 後: [`Compare::of`] の逆 @test(words_keep_the_numbers)
const fn compare(compare: Compare) -> u32 {
    match compare {
        Compare::Never => 1,
        Compare::Less => 2,
        Compare::Equal => 3,
        Compare::AtMost => 4,
        Compare::Greater => 5,
        Compare::Unequal => 6,
        Compare::AtLeast => 7,
        Compare::Always => 8,
    }
}

/// ステンシルの書き方の番号 (D3D11_STENCIL_OP)。
///
/// # 契約
/// - 後: [`Keep::of`] の逆 @test(words_keep_the_numbers)
const fn keep(keep: Keep) -> u32 {
    match keep {
        Keep::Stay => 1,
        Keep::Zero => 2,
        Keep::Replace => 3,
        Keep::Raise => 4,
        Keep::Lower => 5,
        Keep::Invert => 6,
        Keep::Next => 7,
        Keep::Before => 8,
    }
}

/// 係数の番号: 下の 4 ビットが種類、16 が 1 からの残り。
///
/// # 契約
/// - 後: `output.wgsl` の `share_of` と `times` の分け方 @test(cases_run_on_the_cpu)
fn weight(weight: Weight) -> u32 {
    let (kind, rest) = match weight {
        Weight::Zero => (0, false),
        Weight::One => (1, false),
        Weight::Source(rest) => (2, rest),
        Weight::SourceAlpha(rest) => (3, rest),
        Weight::TargetAlpha(rest) => (4, rest),
        Weight::Target(rest) => (5, rest),
        Weight::Saturated => (6, false),
        Weight::Given(rest) => (7, rest),
    };
    kind | u32::from(rest) << 4
}

/// 混ぜ方の語: 元の係数 | 先の係数 << 8 | 演算 << 16。
///
/// # 契約
/// - 後: `output.wgsl` の `merged_bytes` の分け方 @test(cases_run_on_the_cpu)
fn mix(mix: Mix) -> u32 {
    let join = match mix.join {
        Join::Add => 1,
        Join::Subtract => 2,
        Join::Reverse => 3,
        Join::Min => 4,
        Join::Max => 5,
    };
    weight(mix.source) | weight(mix.target) << 8 | join << 16
}

/// `merged_bytes` の `merge` の語。
///
/// # 契約
/// - 後: 色とアルファの混ぜ方、混ぜるかと書く要素、論理の演算があれば 16 と真理値表 (無ければ 0) @test(cases_run_on_the_cpu)
#[must_use]
pub fn merging(merge: &Merge) -> [u32; 4] {
    let [color, alpha] = match merge.mixes {
        Some(mixes) => mixes.map(mix),
        None => [0; 2],
    };
    let mask = merge.mask.iter().zip([2, 4, 8, 16]).fold(0, |made, (wanted, bit)| made | if *wanted { bit } else { 0 });
    let logic = match merge.logic {
        Some(logic) => 16 | u32::from(logic.truth()),
        None => 0,
    };
    [color, alpha, u32::from(merge.mixes.is_some()) | mask, logic]
}

/// `tested_single` と `tested_short` の `test` の語。
///
/// # 契約
/// - 後: 深さ、ステンシル、表、裏 @test(cases_run_on_the_cpu)
#[must_use]
pub fn testing(test: &Test) -> [u32; 4] {
    let depth = match test.depth {
        None => 0,
        Some((how, writes)) => compare(how) | u32::from(writes) << 4,
    };
    let Some(stencil) = test.stencil else { return [depth, 0, 0, 0] };
    let [read, write] = stencil.masks;
    let side = |side: Side| keep(side.fail) | keep(side.behind) << 4 | keep(side.pass) << 8 | compare(side.compare) << 12;
    let [front, back] = stencil.sides.map(side);
    [depth, u32::from_le_bytes([1, read, write, stencil.reference]), front, back]
}

#[cfg(test)]
mod tests;
