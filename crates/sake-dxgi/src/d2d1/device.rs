//! 装置 (ID2D1Device) の作り方と方法。
//!
//! 装置は工場の参照を一つと、元にした Direct3D 11 の装置の参照を持つ (guest/d2ddevice.golden の device.dxgi.held と released.dxgi.refs)。
//! 描画先が自分で作る装置は、Direct3D 11 の装置を持たない。

use sake_save::Save;
use super::D2d1;
use super::factory::{E_INVALIDARG, refuse};
use super::needs;
use super::object::{Object, create, release, stranger};
use super::made::shaper;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use sake_d2d1_core::made::{CreateDeviceAlone, MakingDevice, known_device};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::ComObject;
use sake::win::ctx::Ctx;
use sake_d3d11_core::lives::Id;

/// 初めのテクスチャのメモリの上限 (128 MiB)。
const TEXTURE_MEMORY: u64 = 0x0800_0000;

/// 初めの色付きの文字を蓄えるメモリの上限 (32 MiB)。
const GLYPH_MEMORY: u64 = 0x0200_0000;

/// 装置を作る関数。
pub static APIS: [Api; 1] = [
    api!(D2d1, "D2D1CreateDevice", narrow step(shaper) CreateDeviceAlone, loads Unmeasured),
];

/// 装置の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Device {
    /// 工場のポインタ。
    pub(super) factory: u32,
    /// 元にした Direct3D 11 の装置。描画先が自分で作った装置には無い。
    pub(super) source: Option<Id>,
    /// テクスチャのメモリの上限 (バイト)。
    pub(super) memory: u64,
    /// SetRenderingPriority の数。
    pub(super) priority: u32,
    /// 色付きの文字を蓄えるメモリの上限 (バイト)。
    pub(super) glyph_memory: u64,
}

impl Device {
    /// 工場 `factory` の、`source` を元にした装置。
    pub(super) const fn new(factory: u32, source: Option<Id>) -> Self {
        Device { factory, source, memory: TEXTURE_MEMORY, priority: 0, glyph_memory: GLYPH_MEMORY }
    }
}

/// 装置の記述 `properties` (NULL でもよい) の装置を作れなければ、その答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 記述が無いか [`known_device`] なら `None`。知らない記述は `out` に NULL を書いた E_INVALIDARG、読めなければ access violation @test(sake::guests d2ddevice::the_default_host_matches_windows) @test(sake::guests d2dstraight::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, Va) -> Result<Option<Reply>, End>)]
pub(super) fn turned_down(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, properties: Va, out: Va) -> Result<Option<Reply>, End> {
    if properties.get() == 0 {
        return Ok(None);
    }
    match ctx.read_or_raise::<[u32; 3]>(properties)? {
        Ok(words) if known_device(words.into()) => Ok(None),
        Ok(_) => refuse(ctx, api, out, E_INVALIDARG).map(Some),
        Err(raised) => Ok(Some(raised)),
    }
}

/// 方法 `api` を呼んだ装置 `this` の状態。
pub(super) fn device<'c>(dll: &'c mut D2d1, api: &'static str, this: u32) -> Result<&'c mut Device, End> {
    match dll.objects.kind_mut(this) {
        Some(Object::Device(device)) => Ok(device),
        Some(Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// 工場 `factory` の、IDXGIDevice `dxgi` を元にした装置を作る。BGRA の旗の無い装置は作らずに 0。
#[flux_rs::spec(fn(&mut Ctx<D2d1>, u32, u32) -> Result<u32, End>)]
fn device_of(ctx: &mut Ctx<'_, '_, D2d1>, factory: u32, dxgi: u32) -> Result<u32, End> {
    const API: &str = "D2D1CreateDevice";
    let Some(source) = needs::shared_device(ctx, API, ComObject(dxgi))? else { return Ok(0) };
    needs::keep_reference(ctx, source)?;
    create(ctx, API, Object::Device(Device::new(factory, Some(source))))
}

impl Carry<D2d1> for MakingDevice {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D2d1>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        if let Some(factory) = self.factory {
            return Ok(Carried::Now(device_of(ctx, factory, self.dxgi)?, keep));
        }
        let factory = create(ctx, "D2D1CreateDevice", Object::Factory)?;
        let made = device_of(ctx, factory, self.dxgi)?;
        release(ctx, (ComObject(factory),))?;
        Ok(Carried::Now(made, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("装置を作る頼みは後から届かない"))
    }
}
