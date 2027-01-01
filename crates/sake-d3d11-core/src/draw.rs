//! 三角形を描く命令の組み立て: 状態の語と形の番号を、描く側の型に写す。頂点の番号を並べる。

use super::resource::Part;
use sake_num::{Absent, OrAbsent as _};
use core::ops::Range;
use sake_raster::fixed3d::Block;
use sake_raster::shading::bias::{Bias, Step};
use sake_raster::shading::indices::Width;
use sake_raster::shading::math::short;
use sake_raster::shading::mesh::{Cull, FillMode, Shape, Viewport};
use sake_raster::shading::output::{Compare, Depths, Join, Keep, LogicOp, Merge, Mix, Side, Stencil, Test, Weight};
use sake_raster::shading::paint::{Field, Pixels, Slab};
use sake_raster::shading::texture::{Octets, Reach, Reduction, Sampler, Texels, Wide};
use sake_raster::single::trunc_i32;
mod areas;
mod coverage;
pub use self::coverage::alpha_to_coverage;
pub use areas::*;

/// 一つの描く命令の、使う頂点の番号の幅の限り。
pub const MOST_VERTICES: u32 = 1 << 20;

/// 番の置き場所の、描く面。
///
/// # 契約
/// - 拒む: 幅か高さが 16 ビットに収まらなければ `None`
/// - 後: 番の先頭と行の歩幅と大きさ @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(Part) -> Option<Slab>)]
#[must_use]
pub fn surface(part: Part) -> Option<Slab> {
    let [width, height, _] = part.level.size;
    Some(Slab {
        offset: usize::try_from(part.offset).ok()?,
        row: usize::try_from(part.level.row).ok()?,
        width: u16::try_from(width).ok()?,
        height: u16::try_from(height).ok()?,
    })
}

/// 語 `words` の `at` 番目。
///
/// # 契約
/// - 後: 外は 0
#[flux_rs::spec(fn(&[u32], usize) -> u32)]
fn word(words: &[u32], at: usize) -> u32 {
    words.get(at).copied().absent(Absent::PastEnd, 0)
}

/// 一つの描く先の混ぜ方の語の数。
const EACH: usize = 10;

/// 混ぜる状態の語のうち、描く先の口 `target` の混ぜ方を、0 番の口の位置に置いた語。状態は口ごとの混ぜ方を全て持つ。
///
/// # 契約
/// - 後: 初めの二語と、口の混ぜ方の語 @test(sake::guests d3d11mrt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u32], usize) -> Vec<u32>)]
#[must_use]
pub fn for_target(words: &[u32], target: usize) -> Vec<u32> {
    let from = target.saturating_mul(EACH).saturating_add(2);
    let mut made = vec![word(words, 0), word(words, 1)];
    for more in 0..EACH {
        made.push(word(words, from.saturating_add(more)));
    }
    made
}

/// 混ぜる状態の語と、文脈の係数と標本の覆いから、描く先への書き方。
///
/// # 契約
/// - 拒む: 整数でない描く先への論理の演算と、二つ目の色の係数なら `None`
/// - 後: 整数の描く先は混ぜず、論理の演算があればその演算 @test(sake::guests d3d11logic::the_default_host_matches_windows)
/// - 後: 状態が無ければ混ぜずに全ての要素を書く。標本の覆いの 0 番が 0 なら何も書かない @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(Option<&[u32]>, [u32; _], u32, Pixels) -> Option<Merge>)]
#[must_use]
pub fn merge(words: Option<&[u32]>, factor: [u32; 4], samples: u32, pixels: Pixels) -> Option<Merge> {
    let factor = factor.map(f32::from_bits);
    if samples & 1 == 0 {
        return Some(Merge { mixes: None, factor, mask: [false; 4], logic: None });
    }
    let Some(words) = words else { return Some(Merge { mixes: None, factor, mask: [true; 4], logic: None }) };
    let at = |at: usize| word(words, at);
    let logic = if at(3) == 0 {
        None
    } else if pixels == Pixels::Uints {
        Some(LogicOp::of(at(10))?)
    } else {
        return None;
    };
    let mix = |first: usize| {
        Some(Mix { source: Weight::of(at(first))?, target: Weight::of(at(first.checked_add(1)?))?, join: Join::of(at(first.checked_add(2)?))? })
    };
    // 整数の描く先には混ぜ方が働かない。
    let mixes = if at(2) == 0 || pixels == Pixels::Uints { None } else { Some([mix(4)?, mix(7)?]) };
    Some(Merge { mixes, factor, mask: [1, 2, 4, 8].map(|bit| at(11) & bit != 0), logic })
}

/// 深さとステンシルの状態の語と基準の値から、試し方。
///
/// # 契約
/// - 拒む: 無い番号の比べ方か書き方なら `None`
/// - 後: 状態が無ければ、小さい深さだけを描いて書く @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn(Option<&[u32]>, u32, Depths) -> Option<Test>)]
#[must_use]
pub fn test(words: Option<&[u32]>, reference: u32, depths: Depths) -> Option<Test> {
    let Some(words) = words else { return Some(Test { depth: Some((Compare::Less, true)), stencil: None, depths }) };
    let at = |at: usize| word(words, at);
    let byte = |word: u32| u8::try_from(word & 0xFF).ok();
    let side = |first: usize| {
        let keep = |more: usize| Keep::of(at(first.checked_add(more)?));
        Some(Side { fail: keep(0)?, behind: keep(1)?, pass: keep(2)?, compare: Compare::of(at(first.checked_add(3)?))? })
    };
    Some(Test {
        depth: if at(0) == 0 { None } else { Some((Compare::of(at(2))?, at(1) != 0)) },
        stencil: if at(3) == 0 { None } else { Some(Stencil { masks: [byte(at(4))?, byte(at(4) >> 8)?], reference: byte(reference)?, sides: [side(5)?, side(9)?] }) },
        depths,
    })
}

/// 標本の取り方の状態の語から、取り方。
///
/// # 契約
/// - 拒む: 名前の無い番号の取り方・上限が 1 から 16 でない異方性の取り方なら `None`
/// - 後: 状態が無ければ、線形で端のテクセルに止める @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11filters::the_default_host_matches_windows) @test(sake::guests d3d11aniso::the_default_host_matches_windows) @test(sake::guests d3d11compare::the_default_host_matches_windows)
#[flux_rs::spec(fn(Option<&[u32]>) -> Option<Sampler>)]
#[must_use]
pub fn sampler(words: Option<&[u32]>) -> Option<Sampler> {
    let Some(words) = words else {
        return Some(Sampler { reduction: Reduction::Weighted, blends: [true; 3], reach: [Reach::Clamp; 3], bias: 0.0, range: [f32::MIN, f32::MAX], border: [0.0; 4], anisotropy: 1 });
    };
    let at = |at: usize| word(words, at);
    let real = |place: usize| f32::from_bits(at(place));
    // 異方性の取り方 (0x55) は三つとも線形の取り方に、引き伸ばした向きの点を加えたもの (guest/d3d11aniso.golden)。
    let reduction = match at(0) >> 7 {
        0 => Reduction::Weighted,
        1 => Reduction::Compare(Compare::of(at(6))?),
        2 => Reduction::Minimum,
        3 => Reduction::Maximum,
        _ => return None,
    };
    // 異方性の取り方 (0x55) は三つとも線形の取り方に、引き伸ばした向きの点を加えたもの (guest/d3d11aniso.golden)。
    let kind = at(0) & 0x7F;
    let (filter, anisotropy) = if kind == 0x55 { (0x15, u8::try_from(at(5)).ok().filter(|limit| (1..=16).contains(limit))?) } else { (kind, 1) };
    if !matches!(filter, 0 | 1 | 4 | 5 | 0x10 | 0x11 | 0x14 | 0x15) {
        return None;
    }
    Some(Sampler {
        reduction,
        blends: [0x10, 4, 1].map(|bit| filter & bit != 0),
        reach: [Reach::of(at(1))?, Reach::of(at(2))?, Reach::of(at(3))?],
        bias: real(4),
        range: [real(11), real(12)],
        border: [7, 8, 9, 10].map(real),
        anisotropy,
    })
}

/// バッファの中の読む所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// 先頭。
    pub offset: u32,
    /// バイト数。
    pub len: u32,
}

/// 同じ大きさで並ぶ物。
#[derive(Clone, Copy, Debug)]
pub struct Elements {
    /// 0 番の物の位置。
    pub base: u32,
    /// 一つのバイト数。
    pub size: u32,
}

/// 並びの中の続いた番号。
#[derive(Clone, Copy, Debug)]
pub struct Run {
    /// 初めの番号。
    pub first: u32,
    /// 数。
    pub count: u32,
}

impl Span {
    /// 並び `elements` の中の、続き `run` の物。
    ///
    /// # 契約
    /// - 後: 32 ビットを越える先頭と長さは、一番大きい値に留める (どのバッファの外でもある)
    #[must_use]
    pub const fn of(elements: Elements, run: Run) -> Self {
        let (Elements { base, size }, Run { first, count }) = (elements, run);
        Span { offset: base.saturating_add(first.saturating_mul(size)), len: count.saturating_mul(size) }
    }

    /// `whole` バイトのバッファの中にある分。
    ///
    /// # 契約
    /// - 拒む: 中に 1 バイトも無ければ `None`
    /// - 後: 先頭は同じで、終わりはバッファの終わりまで @test(sake::guests d3d11draw::the_default_host_matches_windows)
    #[must_use]
    pub fn within(self, whole: u32) -> Option<Self> {
        let len = whole.saturating_sub(self.offset).min(self.len);
        (len != 0).then_some(Span { len, ..self })
    }
}

/// 番号のバッファの形 `format` の幅。
///
/// # 契約
/// - 拒む: R32_UINT と R16_UINT でなければ `None`
/// - 後: 形の幅 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[must_use]
pub const fn width(format: u32) -> Option<Width> {
    match format {
        0x2A => Some(Width::Long),
        0x39 => Some(Width::Short),
        _ => None,
    }
}

/// 番号のバッファから読んだ `bytes` の `count` 個の番号に、`more` を足したもの。
///
/// # 契約
/// - 後: 読めなかった番号は 0 として足す @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[must_use]
pub fn listed(width: Width, bytes: &[u8], count: usize, more: u32) -> Vec<u32> {
    let mut found = width.numbers(bytes);
    found.resize(count, 0);
    for index in &mut found {
        *index = index.wrapping_add(more);
    }
    found
}

/// つなぎ方で組む図形の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Assembly {
    /// 三角形。
    Triangles,
    /// 線。
    Lines,
    /// 点。
    Points,
}

/// つなぎ方 `topology` で並ぶ頂点の番号 `listed` を、図形ごとに並べたものにする。
///
/// # 契約
/// - 拒む: 点・線の並びと帯・三角形の並びと帯 (1 から 5) でないつなぎ方と、番号のバッファから来る (`indexed`) 帯は `None`
/// - 後: 並びは足りない終わりを捨てる。帯の線は隣り合う二つ。三角形の帯の奇数番目は後の二つを入れ替える @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11topology::the_default_host_matches_windows) @test(assembled_shapes_have_whole_corners)
#[must_use]
pub fn assembled(topology: u32, indexed: bool, mut listed: Vec<u32>) -> Option<(Vec<u32>, Assembly)> {
    match topology {
        1 => Some((listed, Assembly::Points)),
        2 => {
            listed.truncate(listed.as_chunks::<2>().0.as_flattened().len());
            Some((listed, Assembly::Lines))
        }
        3 if !indexed => Some((listed.windows(2).flatten().copied().collect(), Assembly::Lines)),
        4 => {
            listed.truncate(listed.as_chunks::<3>().0.as_flattened().len());
            Some((listed, Assembly::Triangles))
        }
        5 if !indexed => {
            let turned = |(at, corners): (usize, &[u32])| match *corners {
                [a, b, c] if at.is_multiple_of(2) => [a, b, c],
                [a, b, c] => [a, c, b],
                _ => [0; 3],
            };
            Some((listed.windows(3).enumerate().flat_map(turned).collect(), Assembly::Triangles))
        }
        _ => None,
    }
}

/// 番号 `listed` を、一番小さい番号から数え直す。
///
/// # 契約
/// - 拒む: 一番大きい番号との隔たりが [`MOST_VERTICES`] 以上なら `None`
/// - 後: 数え直した番号と、一番小さい番号 (番号が無ければ 0) @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[must_use]
pub fn rebased(mut listed: Vec<u32>) -> Option<(Vec<u32>, u32)> {
    let first = listed.iter().copied().min().absent(Absent::Empty, 0);
    for index in &mut listed {
        *index = index.wrapping_sub(first);
    }
    listed.iter().all(|index| *index < MOST_VERTICES).then_some((listed, first))
}

/// 頂点の要素の形 `format` の読み方。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 単精度の 1 から 4 個か、四つの 8 ビット @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[must_use]
pub const fn field(format: u32) -> Option<Field> {
    Some(match format {
        0x02 => Field::Singles(4),
        0x06 => Field::Singles(3),
        0x10 => Field::Singles(2),
        0x29 => Field::Singles(1),
        0x1C => Field::Bytes,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod blend_tests;
#[cfg(test)]
mod volume_tests;
#[cfg(test)]
mod view_tests;
