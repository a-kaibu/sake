//! テクスチャの段の大きさを読む (resinfo)。範囲の外の段は大きさと枚の数が 0 で、段の数は残る (guest/d3d11sizes.golden)。

use super::program::{Answer, Form, PARTS};
use super::texture::Surfaces;
use super::math::from_uint;
use sake_num::{Absent, OrAbsent};

/// 一つの段の大きさと、見える枚と段の数。結び付けていない口はすべて 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::shading) struct Extent {
    /// 読んだ段の幅・高さ・奥行き。段が無ければ `None`。
    pub(in crate::shading) size: Option<[u32; 3]>,
    /// 枚の数。
    pub(in crate::shading) layers: u32,
    /// 段の数。
    pub(in crate::shading) levels: u32,
}

impl Surfaces {
    /// 段 `level` の大きさと、枚と段の数。
    ///
    /// # 契約
    /// - 後: 段の番号が段の数より小さいときだけ大きさがある @test(sake::guests d3d11sizes::the_default_host_matches_windows)
    pub(in crate::shading) fn extent(&self, level: u32) -> Extent {
        let at = sake_num::host_len(level);
        let (surface, deep, layers) = match self {
            Surfaces::Layers(layers) => (layers.first().and_then(|levels| levels.get(at)), 1, layers.len()),
            Surfaces::Volume(levels) => (levels.get(at).and_then(|slices| slices.first()), levels.get(at).map(Vec::len).absent(Absent::PastEnd, 0), 1),
            Surfaces::Cube(_, [right, ..]) => (right.get(at), 1, 1),
        };
        let count = |many: usize| sake_num::len32(many).absent(Absent::PastEnd, u32::MAX);
        Extent { size: surface.map(|surface| [u32::from(surface.width), u32::from(surface.height), count(deep)]), layers: count(layers), levels: count(self.count()) }
    }
}

/// 宣言の次元 `form` と答えの型 `answer` の、四つの語。
///
/// # 契約
/// - 後: 幅、高さか 1D の枚の数、奥行きか 2D の枚の数、段の数。無い段は段の数のほかが 0。逆数は幅・高さ・奥行きだけで、0 の逆数は無限大 @test(a_missing_level_keeps_only_the_level_count) @test(only_the_lengths_are_inverted)
pub(super) fn answer(form: Form, answer: Answer, extent: Extent) -> [u32; PARTS] {
    let [width, height, depth] = extent.size.absent(Absent::PastEnd, [0; 3]);
    let layers = if extent.size.is_some() { extent.layers } else { 0 };
    // 値と、長さか (長さだけを逆数にする)。
    let [across, down, deep] = match form {
        Form::Line => [(width, true), (0, false), (0, false)],
        Form::Lines => [(width, true), (layers, false), (0, false)],
        Form::Plane | Form::Cube => [(width, true), (height, true), (0, false)],
        Form::Planes => [(width, true), (height, true), (layers, false)],
        Form::Volume => [(width, true), (height, true), (depth, true)],
    };
    [across, down, deep, (extent.levels, false)].map(|(value, length)| {
        let real = from_uint(value);
        match answer {
            Answer::Integer => value,
            Answer::Reciprocal if length => real.recip().to_bits(),
            Answer::Float | Answer::Reciprocal => real.to_bits(),
        }
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Answer, Extent, Form, answer, from_uint};

    proptest! {
        #[test]
        fn a_missing_level_keeps_only_the_level_count(layers in any::<u32>(), levels in any::<u32>()) {
            let missing = Extent { size: None, layers, levels };
            prop_assert_eq!(answer(Form::Planes, Answer::Integer, missing), [0, 0, 0, levels]);
        }

        #[test]
        fn only_the_lengths_are_inverted(width in 1u32..16_384, layers in 1u32..2048, levels in 1u32..15) {
            let extent = Extent { size: Some([width, width, 1]), layers, levels };
            let [across, down, deep, last] = answer(Form::Planes, Answer::Reciprocal, extent).map(f32::from_bits);
            let width = from_uint(width);
            prop_assert_eq!([across, down, deep, last], [width.recip(), width.recip(), from_uint(layers), from_uint(levels)]);
        }
    }
}
