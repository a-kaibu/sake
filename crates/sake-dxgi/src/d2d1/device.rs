//! 装置 (ID2D1Device) の作り方と方法。
//!
//! 装置は工場の参照を一つと、元にした Direct3D 11 の装置の参照を持つ (guest/d2ddevice.golden の device.dxgi.held と released.dxgi.refs)。
//! 描画先が自分で作る装置は、Direct3D 11 の装置を持たない。

use sake_d2d1_core::places::Halves;
use sake_save::Save;
use super::D2d1;
use super::factory::{E_INVALIDARG, factory, refuse};
use super::needs;
use super::object::{Object, create, given, release, stranger};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{ComObject, HighHalf, LowHalf, Millis};
use sake::win::ctx::Ctx;
use sake_d3d11_core::lives::Id;
use sake::win::ole32::com::S_OK;

/// 最後のスレッドの使い方 (D2D1_THREADING_MODE_MULTI_THREADED)。
const LAST_THREADING: u32 = 1;
/// 最後の調べる度合い (D2D1_DEBUG_LEVEL_INFORMATION)。
const LAST_LEVEL: u32 = 3;
/// 初めのテクスチャのメモリの上限 (128 MiB)。
const TEXTURE_MEMORY: u64 = 0x0800_0000;

/// 装置を作る関数。
pub static APIS: [Api; 1] = [
    api!(D2d1, "D2D1CreateDevice", create_device_alone, loads Unmeasured),
];

/// 装置の状態。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Device {
    /// 工場のポインタ。
    #[save(1)]
    pub(super) factory: u32,
    /// 元にした Direct3D 11 の装置。描画先が自分で作った装置には無い。
    #[save(2)]
    pub(super) source: Option<Id>,
    /// テクスチャのメモリの上限 (バイト)。
    #[save(3)]
    memory: u64,
}

impl Device {
    /// 工場 `factory` の、`source` を元にした装置。
    pub(super) const fn new(factory: u32, source: Option<Id>) -> Self {
        Device { factory, source, memory: TEXTURE_MEMORY }
    }

    /// テクスチャのメモリの上限を、二つの語 `low`・`high` の 64 ビットの数にする。
    ///
    /// # 契約
    /// - 後: 上限の下の語は `low`、上の語は `high` @kani(d2d_device_texture_memory) @test(sake::guests d2ddevice::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    pub(super) fn limit(&mut self, low: u32, high: u32) {
        self.memory = Halves { low, high }.joined();
    }

    /// テクスチャのメモリの上限。
    pub(super) const fn limited(&self) -> u64 {
        self.memory
    }
}

/// 記述 (スレッドの使い方、調べる度合い、選択肢) の装置を作れるか。
///
/// # 契約
/// - 後: スレッドの使い方が 0 か 1 で、度合いが 0 から 3 なら `true`。選択肢では変わらない @kani(d2d_device_properties) @test(sake::guests d2ddevice::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
pub(super) const fn known_device([threading, level, _options]: [u32; 3]) -> bool {
    threading <= LAST_THREADING && level <= LAST_LEVEL
}

/// 装置の記述 `properties` (NULL でもよい) の装置を作れなければ、その答え。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 記述が無いか [`known_device`] なら `None`。知らない記述は `out` に NULL を書いた E_INVALIDARG、読めなければ access violation @test(sake::guests d2ddevice::the_default_host_matches_windows) @test(sake::guests d2dstraight::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, Va, Va) -> Result<Option<Reply>, End>)]
pub(super) fn turned_down(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, properties: Va, out: Va) -> Result<Option<Reply>, End> {
    if properties.get() == 0 {
        return Ok(None);
    }
    match ctx.read_or_raise::<[u32; 3]>(properties)? {
        Ok(words) if known_device(words) => Ok(None),
        Ok(_) => refuse(ctx, api, out, E_INVALIDARG).map(Some),
        Err(raised) => Ok(Some(raised)),
    }
}

/// 工場 `maker` の、IDXGIDevice `dxgi` を元にした装置を作り、出力先 `out` に書く。
///
/// # 契約
/// - 前: `maker` は工場のポインタ @caller
/// - 拒む: Direct3D 11 の装置のポインタでなければ `End`
/// - 後: S_OK。D3D11_CREATE_DEVICE_BGRA_SUPPORT の無い装置は E_INVALIDARG で NULL を書く @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を作った後で書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, &str, u32, ComObject, Va) -> Result<Reply, End>)]
fn produce(ctx: &mut Ctx<'_, '_, D2d1>, api: &'static str, maker: u32, dxgi: ComObject, out: Va) -> Result<Reply, End> {
    let Some(source) = needs::shared_device(ctx, api, dxgi)? else {
        return refuse(ctx, api, out, E_INVALIDARG);
    };
    needs::keep_reference(ctx, source)?;
    let made = create(ctx, api, Object::Device(Device::new(maker, Some(source))))?;
    Ok(Reply::after(ctx.write_or_raise(out, &made.to_le_bytes())?, Reply::Return(S_OK)))
}

/// `HRESULT D2D1CreateDevice(IDXGIDevice *dxgi, const D2D1_CREATION_PROPERTIES *properties, ID2D1Device **device)`。
///
/// # 契約
/// - 拒む: NULL の装置か出力先、Direct3D 11 の装置でないポインタなら `End`
/// - 後: 新しい工場の装置を作って S_OK。工場の参照を持つのは装置だけ。知らない記述と、BGRA の旗の無い装置は E_INVALIDARG で NULL を書く @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Va, Va)) -> Result<Reply, End>)]
fn create_device_alone(ctx: &mut Ctx<'_, '_, D2d1>, (dxgi, properties, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "D2D1CreateDevice";
    given(API, &[Va::new(dxgi.0), out])?;
    if let Some(reply) = turned_down(ctx, API, properties, out)? {
        return Ok(reply);
    }
    let maker = create(ctx, API, Object::Factory)?;
    let reply = produce(ctx, API, maker, dxgi, out)?;
    release(ctx, (ComObject(maker),))?;
    Ok(reply)
}

/// ID2D1Factory1::CreateDevice。
///
/// # 契約
/// - 拒む: 工場のポインタでないか、NULL の装置か出力先、Direct3D 11 の装置でないポインタなら `End`
/// - 後: 工場の装置を作って S_OK。BGRA の旗の無い装置は E_INVALIDARG で NULL を書く @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 物を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_device(ctx: &mut Ctx<'_, '_, D2d1>, (this, dxgi, out): (ComObject, ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID2D1Factory2::CreateDevice";
    factory(ctx.dll(), API, this.0)?;
    given(API, &[Va::new(dxgi.0), out])?;
    produce(ctx, API, this.0, dxgi, out)
}

/// 方法 `api` を呼んだ装置 `this` の状態。
pub(super) fn device<'c>(dll: &'c mut D2d1, api: &'static str, this: u32) -> Result<&'c mut Device, End> {
    match dll.objects.kind_mut(this) {
        Some(Object::Device(device)) => Ok(device),
        Some(Object::Factory | Object::Made(..) | Object::Sink(_) | Object::Owned(..) | Object::Renderer(_)) | None => Err(stranger(api)),
    }
}

/// ID2D1Device::SetMaximumTextureMemory。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: 上限は渡した 64 ビットの数 (0 も断らない) @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, LowHalf, HighHalf)) -> Result<Reply, End>)]
pub(super) fn set_maximum_texture_memory(ctx: &mut Ctx<'_, '_, D2d1>, (this, low, high): (ComObject, LowHalf, HighHalf)) -> Result<Reply, End> {
    device(ctx.dll_mut(), "ID2D1Device::SetMaximumTextureMemory", this.0)?.limit(low.0, high.0);
    Ok(Reply::Return(0))
}

/// ID2D1Device::GetMaximumTextureMemory。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: 上限の 64 ビットの数。初めは 128 MiB @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_maximum_texture_memory(ctx: &mut Ctx<'_, '_, D2d1>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return64(device(ctx.dll_mut(), "ID2D1Device::GetMaximumTextureMemory", this.0)?.limited()))
}

/// ID2D1Device::ClearResources。
///
/// # 契約
/// - 拒む: 装置のポインタでなければ `End`
/// - 後: ゲストに見える状態は何も変わらない (捨てるのは、使い回すために残した GPU の資源だけで、装置はそれを持たない) @test(sake::guests d2ddevice::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, (ComObject, Millis)) -> Result<Reply, End>)]
pub(super) fn clear_resources(ctx: &mut Ctx<'_, '_, D2d1>, (this, _idle): (ComObject, Millis)) -> Result<Reply, End> {
    device(ctx.dll_mut(), "ID2D1Device::ClearResources", this.0)?;
    Ok(Reply::Return(0))
}
