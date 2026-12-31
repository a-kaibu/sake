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
    // 2D の三つ目の座標は枚の番号で、段の選び方に入れない。
    let deep = surfaces.depth().map(|depth| f32::from(u16::clamped(depth))).absent(Absent::Omitted, 0.0);
    let flat = [f32::from(first.width), f32::from(first.height)];
    let [width, height] = flat;
    let size = [width, height, deep];
    let cube = matches!(surfaces, Surfaces::Cube(..));
    let anisotropic = sampler.anisotropy > 1;
    // 立方体の暗黙の段は向きの差から決める。
    let implicit = || if cube { cube::slopes(at, width) } else { slopes(at, size) };
    let footprints = || anisotropic.then(|| stretched::footprints(at, flat, sampler.anisotropy));
    match level {
        Level::Slopes => (implicit(), footprints()),
        // 渡した段は、足す値を足す前に 1/256 の最も近い値にする (guest/d3d11volume.golden の flat_。足す値は切り捨て)。
        Level::Given(lods) => (lods.map(|lod| nearest(f32::from_bits(lod))), None),
        Level::Biased(biases) => {
            let mut lods = implicit();
            let mut found = footprints();
            for (lod, &bias) in lods.iter_mut().zip(biases) {
                *lod += nearest(f32::from_bits(bias));
            }
            for (own, &bias) in found.iter_mut().flatten().zip(biases) {
                own.lod += nearest(f32::from_bits(bias));
            }
            (lods, found)
        }
        Level::Gradients(across, down) => {
            let value = |gradient: &Register, part: usize, lane: usize| f32::from_bits(gradient.get(part).and_then(|part| part.get(lane)).copied().absent(Absent::PastEnd, 0));
            let mut lods = [0.0; LANES];
            for (lane, lod) in lods.iter_mut().enumerate() {
                let steps = [across, down].map(|gradient| [0, 1, 2].map(|part| value(gradient, part, lane)));
                *lod = if cube {
                    cube::stepped([0, 1, 2].map(|part| value(at, part, lane)), steps, width * 0.5)
                } else {
                    let [first, second] = steps.map(|step| {
                        let mut length = 0.0;
                        for (part, size) in step.into_iter().zip(size) {
                            let moved = if size == 0.0 { 0.0 } else { part * size };
                            length += moved * moved;
                        }
                        length
                    });
                    math::level(first.max(second))
                };
            }
            let found = anisotropic.then(|| {
                let mut found = [Footprint::default(); LANES];
                for (lane, own) in found.iter_mut().enumerate() {
                    let step = |gradient: &Register| [value(gradient, 0, lane) * width, value(gradient, 1, lane) * height];
                    *own = stretched::footprint(step(across), step(down), sampler.anisotropy);
                }
                stretched::crowd(&mut found);
                found
            });
            (lods, found)
        }
    }
}

/// 1/256 の最も近い値。
///
/// # 契約
/// - 後: 1/256 の倍数 @test(sake::guests d3d11volume::the_default_host_matches_windows)
fn nearest(lod: f32) -> f32 {
    (lod * 256.0 + 0.5).floor() / 256.0
}
