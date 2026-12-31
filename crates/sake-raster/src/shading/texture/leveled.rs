//! 画素ごとの段と異方性の跡。
use super::*;
use super::stretched::Footprint;
use crate::shading::run::LANES;

/// 2×2 の画素の組の、座標 `at` の差から求めた段。`size` は 0 番の段の大きさ。
///
/// # 契約
/// - 後: 冒頭の規則の段。並びごとに同じ組は同じ値 @test(levels_stay_in_the_range) @test(sake::guests d3d11draw::the_default_host_matches_windows)
fn slopes(at: &Register, size: [f32; 3]) -> [f32; LANES] {
    let [u, v, w, _] = at;
    let mut made = [0.0; LANES];
    let value = |lane: &Lane, place: usize| f32::from_bits(lane.get(place).copied().absent(Absent::PastEnd, 0));
    for left in (0..ACROSS).step_by(2) {
        let (right, below) = (left.saturating_add(1), left.saturating_add(ACROSS));
        let square = |to: usize| {
            let [across, down, deep] = [(u, size[0]), (v, size[1]), (w, size[2])].map(|(lane, size)| if size == 0.0 { 0.0 } else { value(lane, to) * size - value(lane, left) * size });
            across * across + down * down + deep * deep
        };
        let steps = math::level(square(right).max(square(below)));
        for at in [left, right, below, below.saturating_add(1)] {
            if let Some(made) = made.get_mut(at) {
                *made = steps;
            }
        }
    }
    made
}

/// 段の決め方 `level` による画素ごとの段と、異方性の取り方なら跡。
///
/// # 契約
/// - 後: 画素ごとの段。跡のある画素の段は跡の段 @test(sake::guests d3d11grad::the_default_host_matches_windows)
pub(super) fn leveled(surfaces: &Surfaces, first: &Slab, sampler: &Sampler, at: &Register, level: Level<'_>) -> ([f32; LANES], Option<[Footprint; LANES]>) {
    match level {
        Level::Slopes => (implicit(surfaces, first, at), seen(first, sampler, at)),
        // 渡した段は、足す値を足す前に 1/256 の最も近い値にする (guest/d3d11volume.golden の flat_。足す値は切り捨て)。
        Level::Given(lods) => {
            let mut made = [0.0; LANES];
            for (made, &lod) in made.iter_mut().zip(lods) {
                *made = nearest(f32::from_bits(lod));
            }
            (made, None)
        }
        Level::Biased(biases) => {
            let mut lods = implicit(surfaces, first, at);
            let mut found = seen(first, sampler, at);
            for (lane, &bias) in biases.iter().enumerate() {
                let bias = nearest(f32::from_bits(bias));
                if let Some(lod) = lods.get_mut(lane) {
                    *lod += bias;
                }
                if let Some(own) = found.as_mut().and_then(|found| found.get_mut(lane)) {
                    own.lod += bias;
                }
            }
            (lods, found)
        }
        Level::Gradients(across, down) => (given_levels(surfaces, first, at, across, down), given_footprints(first, sampler, across, down)),
    }
}

/// 隣の画素との座標の差からの段。立方体の段は向きの差から決める。
///
/// # 契約
/// - 後: 画素ごとの段 @test(sake::guests d3d11cube::the_default_host_matches_windows)
fn implicit(surfaces: &Surfaces, first: &Slab, at: &Register) -> [f32; LANES] {
    if matches!(surfaces, Surfaces::Cube(..)) {
        return cube::slopes(at, f32::from(first.width));
    }
    slopes(at, extent(surfaces, first))
}

/// 0 番の段の幅・高さ・奥行き。2D の三つ目の座標は枚の番号で段の選び方に入れないので、奥行きは 0。
///
/// # 契約
/// - 後: 3D だけ奥行きを持つ @test(sake::guests d3d11gradshape::the_default_host_matches_windows)
fn extent(surfaces: &Surfaces, first: &Slab) -> [f32; 3] {
    let deep = surfaces.depth().map(|depth| f32::from(u16::clamped(depth))).absent(Absent::Omitted, 0.0);
    [f32::from(first.width), f32::from(first.height), deep]
}

/// 異方性の取り方なら、座標の差からの跡。
///
/// # 契約
/// - 後: 異方性でなければ `None` @test(sake::guests d3d11aniso::the_default_host_matches_windows)
fn seen(first: &Slab, sampler: &Sampler, at: &Register) -> Option<[Footprint; LANES]> {
    if sampler.anisotropy <= 1 {
        return None;
    }
    Some(stretched::footprints(at, [f32::from(first.width), f32::from(first.height)], sampler.anisotropy))
}

/// 渡した傾き `gradient` の画素 `lane` の三つの成分。
///
/// # 契約
/// - 後: 三つの成分 @test(sake::guests d3d11grad::the_default_host_matches_windows)
fn parts(gradient: &Register, lane: usize) -> [f32; 3] {
    let [u, v, w, _] = gradient;
    let value = |part: &Lane| f32::from_bits(part.get(lane).copied().absent(Absent::PastEnd, 0));
    [value(u), value(v), value(w)]
}

/// 渡した傾きからの画素ごとの段。
///
/// # 契約
/// - 後: 横と縦の傾きの長い方の段 @test(sake::guests d3d11grad::the_default_host_matches_windows) @test(sake::guests d3d11gradshape::the_default_host_matches_windows)
fn given_levels(surfaces: &Surfaces, first: &Slab, at: &Register, across: &Register, down: &Register) -> [f32; LANES] {
    let size = extent(surfaces, first);
    let [width, _, _] = size;
    let cube = matches!(surfaces, Surfaces::Cube(..));
    let mut lods = [0.0; LANES];
    for (lane, lod) in lods.iter_mut().enumerate() {
        let steps = [parts(across, lane), parts(down, lane)];
        *lod = if cube {
            cube::stepped(parts(at, lane), steps, width * 0.5)
        } else {
            let [right, below] = steps;
            math::level(squared(right, size).max(squared(below, size)))
        };
    }
    lods
}

/// 傾き `step` をテクセルの単位に直した長さの二乗。大きさ 0 の向きは数えない。
///
/// # 契約
/// - 後: 長さの二乗 @test(sake::guests d3d11grad::the_default_host_matches_windows)
fn squared(step: [f32; 3], size: [f32; 3]) -> f32 {
    let mut length = 0.0;
    for (part, size) in step.into_iter().zip(size) {
        if size != 0.0 {
            let moved = part * size;
            length += moved * moved;
        }
    }
    length
}

/// 異方性の取り方なら、渡した傾きからの跡。
///
/// # 契約
/// - 後: 異方性でなければ `None`。点の数は 2×2 の組でそろう @test(sake::guests d3d11grad::the_default_host_matches_windows)
fn given_footprints(first: &Slab, sampler: &Sampler, across: &Register, down: &Register) -> Option<[Footprint; LANES]> {
    if sampler.anisotropy <= 1 {
        return None;
    }
    let (width, height) = (f32::from(first.width), f32::from(first.height));
    let mut found = [Footprint::default(); LANES];
    for (lane, own) in found.iter_mut().enumerate() {
        let [right, below] = [parts(across, lane), parts(down, lane)].map(|[u, v, _]| [u * width, v * height]);
        *own = stretched::footprint(right, below, sampler.anisotropy);
    }
    stretched::crowd(&mut found);
    Some(found)
}

/// 1/256 の最も近い値。
///
/// # 契約
/// - 後: 1/256 の倍数 @test(sake::guests d3d11volume::the_default_host_matches_windows)
fn nearest(lod: f32) -> f32 {
    (lod * 256.0 + 0.5).floor() / 256.0
}
