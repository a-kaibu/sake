//! 3D テクスチャの一つの段の標本。実機は、角のテクセルごとに奥行きの二面を先に混ぜてから、面の中を混ぜる
//! (guest/d3d11volume.golden)。

use super::*;
use super::mixing::across;

/// 段の面 `slices` の、座標 `at` と奥行き `depth` の標本。`blend` は隣との混ぜ方。
///
/// # 契約
/// - 後: 混ぜないなら奥行きの座標の面の標本、混ぜるなら前後の二面をテクセルごとに 1/256 の端数で混ぜた標本。外の面は縁の色 @test(sake::guests d3d11volume::the_default_host_matches_windows)
pub(super) fn sample<T: Mixed, F: Fn(&Sheet<'_>, Option<(u32, u32)>) -> Four<T>>(bytes: &[u8], slices: &[Slab], (depth, at, moved): (f32, [f32; 2], [i32; 3]), blend: Blend, sampler: &Sampler, load: &F) -> Four<T> {
    let [_, _, sunk] = moved;
    let count = u16::clamped(slices.len());
    let [_, _, deep] = sampler.reach;
    let sheet = |index: Option<u32>| {
        let surface = index.and_then(|index| slices.get(host_len(index))).or(slices.first()).copied();
        Sheet { bytes, surface: surface.absent(Absent::PastEnd, Slab { offset: 0, row: 0, width: 1, height: 1 }) }
    };
    let z = depth * f32::from(count);
    if blend == Blend::Nearest {
        let index = deep.index(floor(z).saturating_add(sunk), count);
        return sheet(index).sample(at, moved, blend, sampler, |sheet, place| load(sheet, index.and(place)));
    }
    let fine = floor((z - 0.5) * 256.0);
    let first = (fine >> 8).saturating_add(sunk);
    let [near, far] = [deep.index(first, count), deep.index(first.saturating_add(1), count)];
    let [near_sheet, far_sheet] = [sheet(near), sheet(far)];
    near_sheet.sample(at, moved, blend, sampler, |_, place| {
        let front = load(&near_sheet, near.and(place));
        if count > 1 || near != far { across(sampler.reduction, front, load(&far_sheet, far.and(place)), fine & 255) } else { front }
    })
}
