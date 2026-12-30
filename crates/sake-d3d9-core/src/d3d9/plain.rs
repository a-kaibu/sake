//! IDirect3DDevice9::CreateOffscreenPlainSurface。

use sake_winapi::args::{ComObject, D3dFormat, D3dPool, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::bits::{A8R8G8B8, X8R8G8B8};
use super::calling::{Calling, NewChild, Wanted, device, refused};
use super::cases::D3d9Case;
use super::image::{POOL_DEFAULT, POOL_SCRATCH, POOL_SYSTEMMEM};
use super::making::{Making, Outcome};
use super::surface::Shape;
use crate::common::INVALIDCALL;

#[cfg(test)]
mod tests;

/// IDirect3DDevice9::CreateOffscreenPlainSurface の判断。
pub struct PlainSurface;

impl Making for PlainSurface {
    type Args = (ComObject, Number, Number, D3dFormat, D3dPool, Va, Va);

    /// IDirect3DDevice9::CreateOffscreenPlainSurface。
    ///
    /// # 契約
    /// - 拒む: 装置でない、共有のハンドル、空の大きさか SYSTEMMEM か DEFAULT の X8R8G8B8 か A8R8G8B8 でない面なら止まる
    /// - 後: 画素の全て 0 の新しい面を作る。作れない置き場所の 16 ビットの色と DXT は INVALIDCALL @test(tests::only_known_plain_surfaces_are_made)
    fn run(state: Calling<'_>, (this, width, height, format, pool, out, shared): Self::Args) -> Result<Outcome, Halt> {
        device(state.objects, this.0)?;
        if shared.get() != 0 {
            return Err(refused(D3d9Case::SharedHandle));
        }
        let shape = Shape { format: format.0, usage: 0, pool: pool.0, width: width.0, height: height.0, depth: 1 };
        let (side, _) = shape.cell();
        // 16 ビットの色は MANAGED の他、DXT は SCRATCH だけに作れる (guest/d3d9format.golden)。
        let answered = match shape.converted() {
            Some(_) if side == 4 => Some(pool.0 == POOL_SCRATCH),
            Some(_) => Some(matches!(pool.0, POOL_DEFAULT | POOL_SYSTEMMEM | POOL_SCRATCH)),
            None => None,
        };
        let known = answered.is_some() || (matches!(format.0, X8R8G8B8 | A8R8G8B8) && matches!(pool.0, POOL_DEFAULT | POOL_SYSTEMMEM));
        if !known || width.0 == 0 || height.0 == 0 || !width.0.is_multiple_of(side) || !height.0.is_multiple_of(side) {
            return Err(refused(D3d9Case::PlainSurface));
        }
        if answered == Some(false) {
            return Ok(Outcome::Answer(INVALIDCALL));
        }
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateOffscreenPlainSurface", device: this.0, kind: Wanted::Plain(shape) }, out))
    }
}
