//! 描く先と深度の面の切り替え。
//!
//! 実機 (guest/d3d8init.golden): SetRenderTarget は描く先が NULL なら前のままにし、深度の面が NULL なら外す。成功するといつもビューポートを
//! 描く先の全体にする。描く先より小さい深度の面は拒む。

use core::marker::PhantomData;

use sake_raster::geom::Size;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::bound::Bindable;
use super::cases::D3d8Case;
use super::fixed::device;
use super::image::{Shape, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET};
use super::query::{Shaped, pictured};
use super::resource::{Resourcing, stopped};
use super::state::{Key, full_view};
use crate::common::lives::{Cleanup, pin, unpin};
use crate::common::reclaim::Reclaiming;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// 描く先の形 `target` に、深度の面の形 `depth` を合わせられるか。
///
/// # 契約
/// - 拒む: 描く先と深度の使い道の組で、標本の数が違えば止まる
/// - 後: 描く先の使い道の面で、深度の面があれば深度の使い道で描く先より小さくなければ真 @test(tests::only_a_fitting_depth_surface_is_taken)
fn matched(target: Shape, depth: Option<Shape>) -> Result<bool, Halt> {
    let Some(depth) = depth else {
        return Ok(target.usage == USAGE_RENDERTARGET);
    };
    let used = (target.usage, depth.usage) == (USAGE_RENDERTARGET, USAGE_DEPTHSTENCIL);
    if used && target.samples != depth.samples {
        return Err(Halt::Refused(D3d8Case::SurfaceShape.into()));
    }
    Ok(used && depth.width >= target.width && depth.height >= target.height)
}

/// IDirect3DDevice8::SetRenderTarget。
pub struct SetRenderTarget<K>(PhantomData<K>);

impl<K: Bindable + Shaped + 'static> Reclaiming for SetRenderTarget<K> {
    type Args = (ComObject, ComObject, ComObject);
    type State<'a> = Resourcing<'a, K>;

    /// IDirect3DDevice8::SetRenderTarget。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 か面でない、標本の数の違う組なら止まる
    /// - 後: 描く先 (NULL なら前のまま) と深度の面 (NULL なら外す) を留めて据え、前の面の留めを外し、ビューポートを描く先の全体にして D3D_OK。使い道の違う面と小さい深度の面は何も変えず INVALIDCALL @test(tests::a_new_target_takes_the_whole_view) @test(tests::only_a_fitting_depth_surface_is_taken)
    fn run(state: Resourcing<'_, K>, (this, target, depth): Self::Args) -> Result<(u32, Cleanup<Va>), Halt> {
        let objects = state.objects;
        let target = if target.0 == 0 { *device(objects, this)?.target } else { device(objects, this).map(|_| target.0)? };
        let depth = (depth.0 != 0).then_some(depth.0);
        let shape = pictured(objects, ComObject(target))?.0;
        let under = depth.map(|depth| pictured(objects, ComObject(depth)).map(|(shape, _)| shape)).transpose()?;
        if !matched(shape, under)? {
            return Ok((INVALIDCALL, Cleanup::default()));
        }
        for surface in std::iter::once(target).chain(depth) {
            pin(objects, surface).map_err(stopped)?;
        }
        let parts = device(objects, this)?;
        let old = (std::mem::replace(parts.target, target), std::mem::replace(parts.depth, depth));
        parts.state.values.insert(Key::Viewport, full_view(Size { width: shape.width, height: shape.height }));
        let mut freed = Cleanup::default();
        for surface in std::iter::once(old.0).chain(old.1) {
            freed.append(unpin(objects, surface).map_err(stopped)?);
        }
        Ok((D3D_OK, freed))
    }
}
