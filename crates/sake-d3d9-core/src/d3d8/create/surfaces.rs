//! 自分の中身を持つ面の作り方。

use sake_winapi::args::{Bool32, ComObject, D3dFormat, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Made, Requested, Storage, Verdict};
use crate::common::Answer;
use crate::d3d8::adapter::Tables;
use crate::common::queries::{DeviceType, SampleQuery, Wanted};
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::held::Queried;
use crate::d3d8::image::{D16_LOCKABLE, POOL_DEFAULT, POOL_SYSTEMMEM, Shape, USAGE_DEPTHSTENCIL, USAGE_RENDERTARGET, packing};

/// D3DRTYPE_SURFACE。
const SURFACE: u32 = 1;
/// D3DFMT の AYUV。
const AYUV: u32 = 0x5655_5941;

/// 使い道が `shape.usage` の面を、標本の数 `shape.samples` で作れるか。
///
/// # 契約
/// - 拒む: 測っていない形式か標本の数なら止まる
/// - 後: 大きさが 0 でなく、CheckDeviceFormat と CheckDeviceMultiSampleType が受ければ真。描く先の標本の数 2 はどの描ける形式でも受ける @test(super::tests::only_a_makeable_thing_is_asked_for)
fn plain_creatable(tables: &Tables, shape: Shape) -> Result<bool, Halt> {
    let unmeasured = || Halt::Refused(D3d8Case::SurfaceShape.into());
    if shape.format == AYUV && shape.usage == USAGE_RENDERTARGET {
        return Ok(false);
    }
    if matches!(shape.format, 91 | 92 | AYUV) {
        return Err(unmeasured());
    }
    let known = tables.creatable(Wanted { usage: shape.usage, resource: SURFACE, format: shape.format }).ok_or_else(unmeasured)?;
    if !known || shape.width == 0 || shape.height == 0 {
        return Ok(false);
    }
    match (shape.usage, shape.samples) {
        (_, 0) | (USAGE_RENDERTARGET, 2) => Ok(true),
        (_, count) => Ok(tables.samples(SampleQuery { device: DeviceType(1), format: shape.format, windowed: true, count }).ok_or_else(unmeasured)? == Answer::Ok),
    }
}

/// IDirect3DDevice8::CreateImageSurface。
pub struct ImageSurface;

impl Requested for ImageSurface {
    type Args = (ComObject, Number, Number, D3dFormat, Va);

    fn judge<K>(_: &Queried<'_, K>, (this, width, height, format, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        // 91 と 92 はテクスチャには作れて、独りの面には作れない (D3D8.CREATE.SCRATCH)。
        let fits = !matches!(format.0, 91 | 92) && packing(format.0).is_some_and(|packing| width.0.is_multiple_of(packing.side) && height.0.is_multiple_of(packing.side));
        let verdict = if fits && width.0 != 0 && height.0 != 0 {
            let shape = Shape { format: format.0, usage: 0, pool: POOL_SYSTEMMEM, samples: 0, width: width.0, height: height.0, depth: 1 };
            Verdict::Make(Made::Surface { shape, storage: Storage::Guest })
        } else {
            Verdict::Refuse
        };
        Ok((this, out, verdict))
    }
}

/// 描く先と深度の面の、大きさと形式と標本の数。
#[derive(Clone, Copy)]
struct Plain {
    width: u32,
    height: u32,
    format: u32,
    samples: u32,
}

impl Plain {
    const fn shape(self, usage: u32) -> Shape {
        Shape { format: self.format, usage, pool: POOL_DEFAULT, samples: self.samples, width: self.width, height: self.height, depth: 1 }
    }
}

/// IDirect3DDevice8::CreateRenderTarget。
pub struct RenderTarget;

impl Requested for RenderTarget {
    type Args = (ComObject, Number, Number, D3dFormat, ValueType, Bool32, Va);

    fn judge<K>(state: &Queried<'_, K>, (this, width, height, format, count, lockable, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        if format.0 == 0 {
            return Ok((this, out, Verdict::Silent));
        }
        let shape = Plain { width: width.0, height: height.0, format: format.0, samples: count.0 }.shape(USAGE_RENDERTARGET);
        if !plain_creatable(state.tables, shape)? || (count.0 != 0 && lockable.0 != 0) {
            return Ok((this, out, Verdict::Refuse));
        }
        let storage = if lockable.0 == 0 { Storage::Hosted } else { Storage::Guest };
        Ok((this, out, Verdict::Make(Made::Surface { shape, storage })))
    }
}

/// IDirect3DDevice8::CreateDepthStencilSurface。
pub struct DepthStencil;

impl Requested for DepthStencil {
    type Args = (ComObject, Number, Number, D3dFormat, ValueType, Va);

    fn judge<K>(state: &Queried<'_, K>, (this, width, height, format, count, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        if format.0 == 0 {
            return Ok((this, out, Verdict::Silent));
        }
        let shape = Plain { width: width.0, height: height.0, format: format.0, samples: count.0 }.shape(USAGE_DEPTHSTENCIL);
        if !plain_creatable(state.tables, shape)? {
            return Ok((this, out, Verdict::Refuse));
        }
        let storage = if format.0 == D16_LOCKABLE { Storage::Guest } else { Storage::Depth };
        Ok((this, out, Verdict::Make(Made::Surface { shape, storage })))
    }
}
