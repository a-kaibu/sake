//! 三角形を描く命令の組み立て: 状態の語と形の番号を、描く側の型に写す。頂点の番号を並べる。

use super::resource::Subresource;
use sake_num::{Absent, OrAbsent as _};
use super::resource::Resource;
use core::ops::Range;
use sake_raster::fixed3d::Block;
use sake_raster::shading::indices::Width;
use sake_raster::shading::math::short;
use sake_raster::shading::mesh::{Cull, Viewport};
use sake_raster::shading::output::{Compare, Depths, Join, Keep, LogicOp, Merge, Mix, Side, Stencil, Test, Weight};
use sake_raster::shading::paint::{Field, Pixels, Slab};
use sake_raster::shading::texture::{Reach, Sampler, Texels};
use sake_raster::single::trunc_i32;
use sake_raster::texel::encode::SIGN;

/// 一つの描く命令の、使う頂点の番号の幅の限り。
pub const MOST_VERTICES: u32 = 1 << 20;

/// 番ごとの置き場所の、描く面。
///
/// # 契約
/// - 拒む: 番が無いか、幅か高さが 16 ビットに収まらなければ `None`
/// - 後: 番の先頭と行の歩幅と大きさ @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番はどの値でも (外は拒む)
#[flux_rs::spec(fn<M>(&Resource<M>, Subresource) -> Option<Slab>)]
#[must_use]
pub fn surface<M>(resource: &Resource<M>, at: Subresource) -> Option<Slab> {
    let part = resource.at(at)?;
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
///
/// 篩型で絞らない: 番号はどの値でも (外は 0)
#[flux_rs::spec(fn(&[u32], usize) -> u32)]
fn word(words: &[u32], at: usize) -> u32 {
    words.get(at).copied().absent(Absent::PastEnd, 0)
}

/// 混ぜる状態の語と、文脈の係数と標本の覆いから、描く先への書き方。
///
/// # 契約
/// - 拒む: 覆いへのアルファと、整数でない描く先への論理の演算と、二つ目の色の係数と、浮動小数の描く先へ混ぜる状態なら `None`
/// - 後: 整数の描く先は混ぜず、論理の演算があればその演算 @test(sake::guests d3d11logic::the_default_host_matches_windows)
/// - 後: 状態が無ければ混ぜずに全ての要素を書く。標本の覆いの 0 番が 0 なら何も書かない @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[flux_rs::spec(fn(Option<&[u32]>, [u32; _], u32, Pixels) -> Option<Merge>)]
#[must_use]
pub fn merge(words: Option<&[u32]>, factor: [u32; 4], samples: u32, pixels: Pixels) -> Option<Merge> {
    let factor = factor.map(f32::from_bits);
    if samples & 1 == 0 {
        return Some(Merge { mixes: None, factor, mask: [false; 4], logic: None });
    }
    let Some(words) = words else { return Some(Merge { mixes: None, factor, mask: [true; 4], logic: None }) };
    let at = |at: usize| word(words, at);
    if at(0) != 0 {
        return None;
    }
    let logic = if at(3) == 0 {
        None
    } else if pixels == Pixels::Uints {
        Some(LogicOp::of(at(10))?)
    } else {
        return None;
    };
    if at(2) != 0 && matches!(pixels, Pixels::Singles | Pixels::Single | Pixels::Halves) {
        return None;
    }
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
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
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
/// - 拒む: 比べる取り方・小さい値か大きい値を選ぶ取り方・傾いた面の取り方なら `None`
/// - 後: 状態が無ければ、線形で端のテクセルに止める @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[flux_rs::spec(fn(Option<&[u32]>) -> Option<Sampler>)]
#[must_use]
pub fn sampler(words: Option<&[u32]>) -> Option<Sampler> {
    let Some(words) = words else {
        return Some(Sampler { blends: [true; 3], reach: [Reach::Clamp; 2], bias: 0.0, range: [f32::MIN, f32::MAX], border: [0.0; 4] });
    };
    let at = |at: usize| word(words, at);
    let real = |place: usize| f32::from_bits(at(place));
    if !matches!(at(0), 0 | 1 | 0x10 | 0x14 | 0x15) {
        return None;
    }
    Some(Sampler {
        blends: [0x10, 4, 1].map(|bit| at(0) & bit != 0),
        reach: [Reach::of(at(1))?, Reach::of(at(2))?],
        bias: real(4),
        range: [real(11), real(12)],
        border: [7, 8, 9, 10].map(real),
    })
}

/// 描く範囲の語の写し。
///
/// # 契約
/// - 拒む: 画素の間から始まるか終わる範囲なら `None`
/// - 後: 語の単精度の値の範囲 @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ID3D11DeviceContext::RSSetViewports が確かめている)
#[flux_rs::spec(fn([u32; _]) -> Option<Viewport>)]
#[must_use]
pub fn viewport(words: [u32; 6]) -> Option<Viewport> {
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    [left, top, width, height].iter().all(|edge| edge.fract() == 0.0).then_some(Viewport { corner: [left, top], size: [width, height], depths: [near, far] })
}

/// 描いてよい列と行: 描く範囲・切り抜き・描く先の重なり。
///
/// # 契約
/// - 後: 三つの全てに入る画素だけの範囲 @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切り抜きの語はどの値でも (重なりが無ければ空の範囲)
#[flux_rs::spec(fn(&Viewport, Option<[u32; _]>, &Slab) -> [Range<u16>; _])]
#[must_use]
pub fn bounds(view: &Viewport, scissor: Option<[u32; 4]>, surface: &Slab) -> [Range<u16>; 2] {
    let ([left, top], [width, height]) = (view.corner.map(trunc_i32), view.size.map(trunc_i32));
    let [first_x, first_y, end_x, end_y] = scissor.map(|scissor| scissor.map(u32::cast_signed)).absent(Absent::Omitted, [0, 0, i32::MAX, i32::MAX]);
    let span = |start: i32, len: i32, first: i32, end: i32, most: u16| {
        let kept = |at: i32| short(i64::from(at)).min(most);
        let start = kept(start.max(first))..kept(start.saturating_add(len).min(end));
        start.start..start.end.max(start.start)
    };
    [span(left, width, first_x, end_x, surface.width), span(top, height, first_y, end_y, surface.height)]
}

/// 形 `format` の描く先の画素の並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Pixels>)]
#[must_use]
pub const fn pixels(format: u32) -> Option<Pixels> {
    Some(match format {
        0x02 => Pixels::Singles,
        0x0A => Pixels::Halves,
        0x1C => Pixels::Rgba,
        0x1E => Pixels::Uints,
        0x29 => Pixels::Single,
        0x57 => Pixels::Bgra,
        _ => return None,
    })
}

/// 形 `format` のテクスチャのテクセルの並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Texels>)]
#[must_use]
pub const fn texels(format: u32) -> Option<Texels> {
    Some(match format {
        0x1C => Texels::Rgba,
        0x29 => Texels::Single,
        0x38 => Texels::Word,
        0x41 => Texels::Alpha,
        0x47 => Texels::Packed(Block::Cut),
        0x4A => Texels::Packed(Block::Listed),
        0x4D => Texels::Packed(Block::Mixed),
        0x57 => Texels::Bgra,
        _ => return None,
    })
}

/// 形 `format` の深さの面の並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11half::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
#[flux_rs::spec(fn(u32) -> Option<Depths>)]
#[must_use]
pub const fn depths(format: u32) -> Option<Depths> {
    Some(match format {
        0x14 => Depths::Single,
        0x37 => Depths::Short,
        _ => return None,
    })
}

/// 三角形の面の扱い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Faces {
    /// 塗らない向き。
    pub cull: Cull,
    /// 反時計回りが表か。
    pub counter: bool,
    /// 手前と奥の外を切るか。
    pub clips: bool,
    /// 切り抜きの四角を使うか。
    pub scissored: bool,
}

/// 塗り方の状態の語から、面の扱い。
///
/// # 契約
/// - 拒む: 線だけの塗り方・深さの偏り・滑らかな線・保守的な塗り方・標本の数を強いる塗り方なら `None`
/// - 後: 状態が無ければ、時計回りを表として裏を消し、手前と奥の外を切る。多重標本の印 (語 8) は、標本が一つの描く先では線の描き方だけを変えるので見ない @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (受けないものは拒む)
#[must_use]
pub fn faces(words: Option<&[u32]>) -> Option<Faces> {
    let words = words.absent(Absent::Unset, &[3, 3, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
    let at = |at: usize| word(words, at);
    // 傾きの偏りの -0.0 は 0 と同じ。
    if words.len() > 11 || at(10) != 0 || at(0) != 3 || at(3) != 0 || at(5) & !SIGN != 0 || at(9) != 0 {
        return None;
    }
    let counter = at(2) != 0;
    let cull = match (at(1), counter) {
        (1, _) => Cull::None,
        (2, false) | (3, true) => Cull::Clockwise,
        _ => Cull::Counter,
    };
    Some(Faces { cull, counter, clips: at(6) != 0, scissored: at(7) != 0 })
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
    ///
    /// 篩型で絞らない: 数はどの値でも (留める)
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
    ///
    /// 篩型で絞らない: 大きさはどの値でも (外は切る)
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
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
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
///
/// 篩型で絞らない: 足す値はどの値でも (32 ビットで一周する)
#[must_use]
pub fn listed(width: Width, bytes: &[u8], count: usize, more: u32) -> Vec<u32> {
    let mut found = width.numbers(bytes);
    found.resize(count, 0);
    for index in &mut found {
        *index = index.wrapping_add(more);
    }
    found
}

/// つなぎ方 `topology` で並ぶ頂点の番号 `listed` を、三つずつの三角形にする。
///
/// # 契約
/// - 拒む: 三角形の並び (4) と帯 (5) でないつなぎ方と、番号のバッファから来る (`indexed`) 帯は `None`
/// - 後: 並びは三つに足りない終わりを捨てる。帯の奇数番目の三角形は後の二つを入れ替える @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (並べ替えるだけ)
#[must_use]
pub fn triangles(topology: u32, indexed: bool, mut listed: Vec<u32>) -> Option<Vec<u32>> {
    match topology {
        4 => {
            listed.truncate(listed.as_chunks::<3>().0.as_flattened().len());
            Some(listed)
        }
        5 if !indexed => {
            let turned = |(at, corners): (usize, &[u32])| match *corners {
                [a, b, c] if at.is_multiple_of(2) => [a, b, c],
                [a, b, c] => [a, c, b],
                _ => [0; 3],
            };
            Some(listed.windows(3).enumerate().flat_map(turned).collect())
        }
        _ => None,
    }
}

/// 番号 `listed` を、一番小さい番号から数え直す。
///
/// # 契約
/// - 拒む: 一番大きい番号との隔たりが [`MOST_VERTICES`] 以上なら `None`
/// - 後: 数え直した番号と、一番小さい番号 (番号が無ければ 0) @test(sake::guests d3d11draw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (離れた番号は拒む)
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
///
/// 篩型で絞らない: 番号はどの値でも (他は拒む)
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
