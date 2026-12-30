//! IDirect3DDevice3 と 7 の ComputeSphereVisibility (guest/d3d7csv.golden)。

use sake_num::host_len;
use sake_raster::fixed3d::mat_mul;
use sake_winapi::args::{ComObject, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Volume, frustum, visibility6, visibility7};
use crate::borrow::Surfaces;
use crate::buffers::{Row, Run};
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::device7::broken;
use crate::held::Device7;
use crate::objects::{Kind, Table};

/// 扱わない使い方。
fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

impl Table {
    /// 装置 `dev` の選んだビューポートの箱を写す行列。箱の無い装置は実機の答えを測っていない。
    fn viewport_box(&self, dev: &Device7) -> Result<[f32; 16], Halt> {
        let current = dev.early.as_ref().and_then(|early| early.current).ok_or(refused(DdrawCase::OtherEarlyState))?;
        match self.objects.get(&current).map(|object| &object.kind) {
            Some(Kind::Viewport(viewport)) => Ok(viewport.window.ok_or(refused(DdrawCase::OtherEarlyState))?.unit()),
            Some(_) | None => Err(refused(DdrawCase::OtherEarlyState)),
        }
    }
}

/// ComputeSphereVisibility。
///
/// 球ごとにひとつの DWORD を書く: 面 (左・右・上・下・前・奥) それぞれ、交わるなら 1<<idx、完全に外ならさらに
/// 0x1000<<idx。変換は world×view×projection の合成が効き (moved-neg・projmoved-neg・viewmoved-neg)、特異な行列はエラーにならず全て内側
/// (sing)。数 0・旗非零も DD_OK (count0・flags1)。Direct3D 6 の装置は、選んだビューポートの箱を掛けた後の範囲で測り、答えの並びも違う。
///
/// # Errors
///
/// 装置でないか、読めない中心か半径か、書けない出力先なら扱わない使い方。
pub fn compute_sphere_visibility(mut state: Surfaces<'_>, (this, centers, radii, count, _flags, out): (ComObject, Va, Va, DataLength, Flags, Va)) -> Result<Answer, Halt> {
    let dev = state.table.device7(this.0)?;
    let older = dev.early.is_some();
    let [_, world, view, projection, ..] = dev.transforms;
    let combined = mat_mul(&mat_mul(&world, &view), &projection);
    let total = if older { mat_mul(&combined, &state.table.viewport_box(dev)?.map(f32::to_bits)) } else { combined };
    let planes = frustum(&total, if older { Volume::Unit } else { Volume::Clip });
    // 中心は一つ 12 バイト、半径は一つ 4 バイト。32 ビットの空間に収まらない数は、0 個とみなさずに断る。
    let sized = |stride| Run { count: count.0, stride }.bytes().ok_or(refused(DdrawCase::UnreadableArgs));
    let (center_bytes, radius_bytes) = (sized(12)?, sized(4)?);
    let centers = state.read(centers, host_len(center_bytes))?;
    let radii = state.read(radii, host_len(radius_bytes))?;
    let centers = centers.as_chunks::<4>().0.as_chunks::<3>().0;
    let mut results = Vec::new();
    for (center, radius) in centers.iter().zip(radii.as_chunks::<4>().0) {
        let (center, radius) = (center.map(f32::from_le_bytes), f32::from_le_bytes(*radius));
        results.push(if older { visibility6(&planes, center, radius) } else { visibility7(&planes, center, radius) });
    }
    for (at, word) in (0u32..).zip(&results) {
        let place = Row { base: out.get(), stride: 4 }.at(at).ok_or(broken("答えの番地"))?;
        state.put_words(Va::new(place), &[*word])?;
    }
    Ok(Answer::new(DD_OK))
}

#[cfg(test)]
mod tests;
