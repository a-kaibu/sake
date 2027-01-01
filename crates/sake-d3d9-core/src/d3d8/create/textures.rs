//! テクスチャの作り方。

use sake_winapi::args::{ComObject, D3dFormat, D3dPool, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Made, Requested, Verdict};
use crate::d3d8::adapter::Tables;
use crate::common::queries::Wanted;
use crate::d3d8::cases::D3d8Case;
use crate::d3d8::held::Queried;
use crate::d3d8::image::{POOL_DEFAULT, POOL_MANAGED, POOL_SCRATCH, POOL_SYSTEMMEM, Shape, USAGE_RENDERTARGET, packing};
use crate::d3d8::texture::{Form, USAGE_DYNAMIC};
use crate::d3d8::update::Layout;

/// 立体のテクスチャの、測った一辺の限り。
const VOLUME_EXTENT: u32 = 2049;

/// CheckDeviceFormat は受けるが、画素の並びと作る呼び出しの答えを測っていない形式 (91・92・AYUV) か。
///
/// # 契約
/// - 後: その三つだけ真 @test(super::tests::only_a_makeable_thing_is_asked_for)
pub(crate) const fn unformed(format: u32) -> bool {
    matches!(format, 91 | 92 | 0x5655_5941)
}

/// 使い道と置き場所と形式で作れるか。
///
/// # 契約
/// - 拒む: 測っていない組なら止まる
/// - 後: 描く先は DEFAULT だけ、動的は MANAGED と SCRATCH でなく、描く先で動的のものは作れず、立体は描く先にならず、形式は CheckDeviceFormat の受けるもの。A2R10G10B10・A16B16G16R16・L16 と 110 から 116 の形式は、CheckDeviceFormat が受けても DEFAULT だけ。平らな SCRATCH は画素の並びのある形式の全て @test(super::tests::only_a_makeable_thing_is_asked_for)
fn allowed(tables: &Tables, form: Form) -> Result<bool, Halt> {
    let Shape { format, usage, pool, width, height, depth, .. } = form.shape;
    let unmeasured = || Halt::Refused(D3d8Case::TextureShape.into());
    if form.layout == Layout::Volume && width.max(height).max(depth) > VOLUME_EXTENT {
        return Err(unmeasured());
    }
    let placed = match (usage, pool) {
        (0, POOL_DEFAULT..=POOL_SCRATCH) | (USAGE_DYNAMIC, POOL_DEFAULT | POOL_SYSTEMMEM) => true,
        (USAGE_RENDERTARGET, POOL_DEFAULT) => form.layout != Layout::Volume,
        _ => false,
    };
    let flat = form.layout == Layout::Flat;
    if matches!(format, 35 | 36 | 81 | 110..=116) && (flat || (placed, pool) == (true, POOL_MANAGED)) {
        return Ok(placed && pool == POOL_DEFAULT);
    }
    if placed && unformed(format) {
        return Err(unmeasured());
    }
    let known = tables.creatable(Wanted { usage: form.rendered(), resource: form.layout.resource(), format });
    if !placed {
        return Ok(false);
    }
    let Some(known) = known else { return Err(unmeasured()) };
    match (known, pool) {
        (true, _) => Ok(true),
        (false, POOL_DEFAULT..=POOL_SYSTEMMEM) => Ok(false),
        // 自分のメモリの平らなテクスチャは、アダプタの作れない形式でも、画素の並びがあれば作れる。
        (false, POOL_SCRATCH) if flat => Ok(packing(format).is_some()),
        (false, _) => Err(unmeasured()),
    }
}

/// 頼み `form` を作るか。
///
/// # 契約
/// - 拒む: [`allowed`] の拒むもの
/// - 後: 段の数のある作れる形なら作る、他は NULL を書いて拒む @test(super::tests::only_a_makeable_thing_is_asked_for)
fn verdict(tables: &Tables, form: Form) -> Result<Verdict, Halt> {
    let Some(levels) = form.level_count().filter(|_| form.shape.pool <= POOL_SCRATCH) else {
        return Ok(Verdict::Refuse);
    };
    Ok(if allowed(tables, form)? { Verdict::Make(Made::Texture { form, levels }) } else { Verdict::Refuse })
}

/// 頼む形。
#[derive(Clone, Copy)]
struct Asked {
    width: u32,
    height: u32,
    depth: u32,
    levels: u32,
    usage: u32,
    format: u32,
    pool: u32,
}

impl Asked {
    const fn form(self, layout: Layout) -> Form {
        let shape = Shape { format: self.format, usage: self.usage, pool: self.pool, samples: 0, width: self.width, height: self.height, depth: self.depth };
        Form { layout, levels: self.levels, shape }
    }
}

/// IDirect3DDevice8::CreateTexture。
pub struct Flat;

impl Requested for Flat {
    type Args = (ComObject, Number, Number, Number, Flags, D3dFormat, D3dPool, Va);

    fn judge<K>(state: &Queried<'_, K>, (this, width, height, levels, usage, format, pool, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        let asked = Asked { width: width.0, height: height.0, depth: 1, levels: levels.0, usage: usage.0, format: format.0, pool: pool.0 };
        Ok((this, out, verdict(state.tables, asked.form(Layout::Flat))?))
    }
}

/// IDirect3DDevice8::CreateCubeTexture。
pub struct Cube;

impl Requested for Cube {
    type Args = (ComObject, Number, Number, Flags, D3dFormat, D3dPool, Va);

    fn judge<K>(state: &Queried<'_, K>, (this, edge, levels, usage, format, pool, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        let asked = Asked { width: edge.0, height: edge.0, depth: 1, levels: levels.0, usage: usage.0, format: format.0, pool: pool.0 };
        Ok((this, out, verdict(state.tables, asked.form(Layout::Cube))?))
    }
}

/// IDirect3DDevice8::CreateVolumeTexture。
pub struct Volume;

impl Requested for Volume {
    type Args = (ComObject, Number, Number, Number, Number, Flags, D3dFormat, D3dPool, Va);

    fn judge<K>(state: &Queried<'_, K>, (this, width, height, depth, levels, usage, format, pool, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        let asked = Asked { width: width.0, height: height.0, depth: depth.0, levels: levels.0, usage: usage.0, format: format.0, pool: pool.0 };
        Ok((this, out, verdict(state.tables, asked.form(Layout::Volume))?))
    }
}
