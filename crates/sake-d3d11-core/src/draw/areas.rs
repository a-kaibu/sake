//! ビューポート・範囲・画素と深さの面の計算。
use crate::compute::element;
use super::*;

/// 描く範囲の語の写し。
///
/// # 契約
/// - 拒む: 左・上・幅・高さのどれかが有限でなければ `None`
/// - 後: 語の単精度の値の範囲 @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[flux_rs::spec(fn([u32; _]) -> Option<Viewport>)]
#[must_use]
pub fn viewport(words: [u32; 6]) -> Option<Viewport> {
    let [left, top, width, height, near, far] = words.map(f32::from_bits);
    [left, top, width, height].iter().all(|edge| edge.is_finite()).then_some(Viewport { corner: [left, top], size: [width, height], depths: [near, far] })
}

/// 描いてよい列と行: 描く範囲・切り抜き・描く先の重なり。
///
/// 描く範囲の左と上は 256 分の 1 に丸め (ちょうど半分は偶数へ)、中心がそこ以後の画素から始まる。右と下は、足した端を整数に切り捨てた
/// 画素の手前まで (guest/d3d11fracview.golden)。
///
/// # 契約
/// - 後: 三つの全てに入る画素だけの範囲 @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11fracview::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Viewport, Option<[u32; _]>, &Slab) -> [Range<u16>; _])]
#[must_use]
pub fn bounds(view: &Viewport, scissor: Option<[u32; 4]>, surface: &Slab) -> [Range<u16>; 2] {
    let first_of = |edge: f32| trunc_i32((edge * 256.0).round_ties_even()).saturating_add(127) >> 8;
    let end_of = |edge: f32, long: f32| trunc_i32((edge + long).floor());
    let ([x, y], [width, height]) = (view.corner, view.size);
    let ([left, top], [right, bottom]) = ([x, y].map(first_of), [end_of(x, width), end_of(y, height)]);
    let [first_x, first_y, end_x, end_y] = scissor.map(|scissor| scissor.map(u32::cast_signed)).absent(Absent::Omitted, [0, 0, i32::MAX, i32::MAX]);
    let span = |start: i32, stop: i32, first: i32, end: i32, most: u16| {
        let kept = |at: i32| short(i64::from(at)).min(most);
        let start = kept(start.max(first))..kept(stop.min(end));
        start.start..start.end.max(start.start)
    };
    [span(left, right, first_x, end_x, surface.width), span(top, bottom, first_y, end_y, surface.height)]
}

/// 形 `format` の描く先の画素の並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows)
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
        0x0B | 0x10 | 0x18 | 0x1A | 0x1D | 0x23 | 0x31 | 0x36 | 0x38 | 0x3D | 0x41 | 0x55 | 0x56 | 0x58 | 0x5B | 0x22 | 0x73 => Pixels::Coded(format),
        0x03 | 0x04 | 0x07 | 0x08 | 0x0C | 0x0E | 0x11 | 0x12 | 0x19 | 0x20 | 0x24 | 0x26 | 0x2A | 0x2B | 0x32 | 0x34 | 0x39 | 0x3B | 0x3E | 0x40 => return match element(format) {
            Some(whole) => Some(Pixels::Whole(whole)),
            None => None,
        },
        _ => return None,
    })
}

/// 形 `format` のテクスチャのテクセルの並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11texels::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> Option<Texels>)]
#[must_use]
pub const fn texels(format: u32) -> Option<Texels> {
    Some(match format {
        0x02 => Texels::Wide(Wide::Single4),
        0x15 => Texels::Wide(Wide::DeepSingle),
        0x2E => Texels::Wide(Wide::Deep24),
        0x0A => Texels::Wide(Wide::Half4),
        0x0B => Texels::Wide(Wide::Word4),
        0x10 => Texels::Wide(Wide::Single2),
        0x18 => Texels::Wide(Wide::Ten),
        0x1A => Texels::Wide(Wide::Eleven),
        0x1C => Texels::Octets(Octets::Rgba),
        0x1D => Texels::Wide(Wide::SrgbRgba),
        0x22 => Texels::Wide(Wide::Half2),
        0x23 => Texels::Wide(Wide::Word2),
        0x29 => Texels::Wide(Wide::Single1),
        0x31 => Texels::Octets(Octets::Pair),
        0x36 => Texels::Wide(Wide::Half1),
        0x38 => Texels::Wide(Wide::Word1),
        0x3D => Texels::Octets(Octets::Red),
        0x41 => Texels::Octets(Octets::Alpha),
        0x47 => Texels::Packed(Block::Cut),
        0x4A => Texels::Packed(Block::Listed),
        0x4D => Texels::Packed(Block::Mixed),
        0x57 => Texels::Octets(Octets::Bgra),
        0x58 => Texels::Octets(Octets::Bgrx),
        0x5B => Texels::Wide(Wide::SrgbBgra),
        0x03 | 0x04 | 0x07 | 0x08 | 0x0C | 0x0E | 0x11 | 0x12 | 0x19 | 0x1E | 0x20 | 0x24 | 0x26 | 0x2A | 0x2B | 0x32 | 0x34 | 0x39 | 0x3B | 0x3E | 0x40 => return match element(format) {
            Some(whole) => Some(Texels::Whole(whole)),
            None => None,
        },
        _ => return None,
    })
}

/// 形 `format` の深さの面の並び。
///
/// # 契約
/// - 拒む: 答えを確かめていない形なら `None`
/// - 後: 形の並び @test(sake::guests d3d11draw::the_default_host_matches_windows) @test(sake::guests d3d11half::the_default_host_matches_windows)
#[flux_rs::spec(fn(u32) -> Option<Depths>)]
#[must_use]
pub const fn depths(format: u32) -> Option<Depths> {
    Some(match format {
        0x14 => Depths::Single,
        0x28 => Depths::Plain,
        0x2D => Depths::Packed,
        0x37 => Depths::Short,
        _ => return None,
    })
}

/// 三角形の面の扱い。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Faces {
    /// 塗らない向き。
    pub cull: Cull,
    /// 反時計回りが表か。
    pub counter: bool,
    /// 手前と奥の外を切るか。
    pub clips: bool,
    /// 切り抜きの四角を使うか。
    pub scissored: bool,
    /// 深さの偏りの整数・上限・傾き。刻みは深さの面で決まる。
    pub bias: Bias,
    /// 面を塗るか、辺の線だけを描くか。
    pub fill: FillMode,
}

/// 塗り方の状態の語と深さの面の形 (深さが無ければ単精度) から、面の扱い。
///
/// # 契約
/// - 拒む: 滑らかな線・保守的な塗り方・標本の数を強いる塗り方・深さの偏りのある線だけの塗り方なら `None`
/// - 後: 状態が無ければ、時計回りを表として裏を消し、手前と奥の外を切る。多重標本の印 (語 8) は、標本が一つの描く先では線の描き方だけを変えるので見ない @test(sake::guests d3d11draw::the_default_host_matches_windows)
#[must_use]
pub fn faces(words: Option<&[u32]>, depths: Depths) -> Option<Faces> {
    let words = words.absent(Absent::Unset, &[3, 3, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
    let at = |at: usize| word(words, at);
    if words.len() > 11 || at(10) != 0 || at(9) != 0 {
        return None;
    }
    // D3D11_FILL_WIREFRAME と D3D11_FILL_SOLID。線に偏りを足す答えは確かめていない。
    let fill = match at(0) {
        2 => FillMode::Edges,
        3 => FillMode::Solid,
        _ => return None,
    };
    let counter = at(2) != 0;
    let cull = match (at(1), counter) {
        (1, _) => Cull::None,
        (2, false) | (3, true) => Cull::Clockwise,
        _ => Cull::Counter,
    };
    let bias = Bias { units: at(3).cast_signed(), clamp: f32::from_bits(at(4)), slope: f32::from_bits(at(5)), step: match depths {
        Depths::Packed => Step::Fine,
        Depths::Short => Step::Coarse,
        Depths::Single | Depths::Plain => Step::Floating,
    } };
    if fill == FillMode::Edges && (bias.units != 0 || bias.slope != 0.0) {
        return None;
    }
    Some(Faces { cull, counter, clips: at(6) != 0, scissored: at(7) != 0, bias, fill })
}

/// 組んだ図形 `assembly` を、面の扱い `faces` で描く形。
///
/// # 契約
/// - 拒む: 深さの偏りのある線と点は `None` (答えを確かめていない)
/// - 後: 三角形は状態の塗り方、線と点はそのまま @test(a_raster_state_becomes_faces)
#[must_use]
pub fn shape(assembly: Assembly, faces: &Faces) -> Option<Shape> {
    let flat = faces.bias.units == 0 && faces.bias.slope == 0.0;
    match assembly {
        Assembly::Triangles => Some(Shape::Triangles(faces.fill)),
        Assembly::Lines => flat.then_some(Shape::Lines),
        Assembly::Points => flat.then_some(Shape::Points),
    }
}

/// 標本の命令に合わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    /// 取り方。
    Sampler,
    /// テクスチャ。
    Texture,
}

/// 比べるかが `compared` の標本の命令に、まとめ方が `reduction` の取り方と、並びが `texels` のテクスチャ (結び付いていなければ `None`) が合わないもの。
///
/// # 契約
/// - 後: 比べる命令と比べる取り方が揃わなければ取り方、比べる命令の読むのが深さの読める形 (R32_FLOAT・R16_UNORM・R24_UNORM_X8・R32_FLOAT_X8X24) でなければテクスチャ @test(comparisons_need_a_comparison_sampler_and_a_depth_like_texture)
#[must_use]
pub const fn unfit(compared: bool, reduction: Reduction, texels: Option<Texels>) -> Option<Unfit> {
    if matches!(reduction, Reduction::Compare(_)) != compared {
        return Some(Unfit::Sampler);
    }
    if compared && !matches!(texels, Some(Texels::Wide(Wide::Single1 | Wide::Word1 | Wide::Deep24 | Wide::DeepSingle))) {
        return Some(Unfit::Texture);
    }
    None
}

/// 3D テクスチャを標本できない組み合わせ。実機と答えを比べていない、塊に縮めた形と、重み付きの混ぜと異方性でない取り方だけでない取り方。
///
/// # 契約
/// - 後: 塊に縮めた形は [`Unfit::Texture`]、重み付きの混ぜでないか異方性の取り方は [`Unfit::Sampler`]、他は `None` @test(volumes_take_only_the_measured_samplers) @test(sake::guests d3d11volume::the_default_host_matches_windows)
#[must_use]
pub fn unfit_volume(texels: Texels, sampler: &Sampler) -> Option<Unfit> {
    if matches!(texels, Texels::Packed(_)) {
        return Some(Unfit::Texture);
    }
    unfit_reach(sampler)
}

/// 立方体テクスチャを標本できない取り方。実機と答えを比べていない、重み付きの混ぜでない取り方と異方性の取り方。
///
/// # 契約
/// - 後: 重み付きの混ぜでないか異方性の取り方は [`Unfit::Sampler`]、他は `None` @test(volumes_take_only_the_measured_samplers) @test(sake::guests d3d11cube::the_default_host_matches_windows)
#[must_use]
pub fn unfit_reach(sampler: &Sampler) -> Option<Unfit> {
    (!matches!(sampler.reduction, Reduction::Weighted) || sampler.anisotropy > 1).then_some(Unfit::Sampler)
}
