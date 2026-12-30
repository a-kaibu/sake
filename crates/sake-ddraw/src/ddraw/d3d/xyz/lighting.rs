//! マテリアル・光源と ComputeSphereVisibility。

use super::*;

/// # 契約
/// - 拒む: IDirect3DDevice7 のオブジェクトでない、読めない中心か半径、書けない出力先なら `End`
/// - 後: 球ごとにひとつの DWORD — 面 (左・右・上・下・前・奥) それぞれ、交わるなら 1<<idx、
///   完全に外ならさらに 0x1000<<idx (実機: d3d7csv.golden)。変換は world×view×projection の
///   合成が効き (moved-neg・projmoved-neg・viewmoved-neg)、特異な行列はエラーにならず全て内側
///   (sing)。数 0・フラグ非零も DD_OK (count0・flags1)
///   @test(sake::guests d3d7csv::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, DataLength, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn compute_sphere_visibility(ctx: &mut Ctx<'_, '_, Ddraw>, (this, centers, radii, count, _flags, out): (ComObject, Va, Va, DataLength, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice7::ComputeSphereVisibility";
    let dev = device7(ctx.dll(), API, this.0)?;
    // Direct3D 6 の装置は、選んだビューポートの箱を掛けた後の範囲で測り、答えの並びも違う。
    let older = dev.early.is_some();
    let total = if older { mat_mul(&combined_transform(dev), &viewport_box(ctx.dll(), API, dev)?.map(f32::to_bits)) } else { combined_transform(dev) };
    let planes = frustum(&total, if older { Volume::Unit } else { Volume::Clip });
    // 中心は一つ 12 バイト、半径は一つ 4 バイト。32 ビットの空間に収まらない数は、0 個とみなさずに断る。
    let sized = |stride| Run { count: count.0, stride }.bytes().ok_or(unsupported(API, DdrawCase::UnreadableArgs));
    let (center_bytes, radius_bytes) = (sized(12)?, sized(4)?);
    let centers = read_in(ctx, API, centers.get(), center_bytes)?;
    let radii = read_in(ctx, API, radii.get(), radius_bytes)?;
    let centers = centers.as_chunks::<4>().0.as_chunks::<3>().0;
    let mut results = Vec::new();
    for (center, radius) in centers.iter().zip(radii.as_chunks::<4>().0) {
        let (center, radius) = (center.map(f32::from_le_bytes), f32::from_le_bytes(*radius));
        results.push(if older { visibility6(&planes, center, radius) } else { visibility7(&planes, center, radius) });
    }
    for (at, dword) in (0u32..).zip(&results) {
        let place = Row { base: out.get(), stride: 4 }.at(at).ok_or(state("答えの番地"))?;
        write_out(ctx, API, place, &dword.to_le_bytes())?;
    }
    Ok(Reply::Return(DD_OK))
}
