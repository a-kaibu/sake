//! IUnknown と IDXGIObject の方法。
use super::*;
use sake_d3d11_core::faces::iid;

/// ゲストの IID を名前にする。
///
/// # 契約
/// - 拒む: 読めないか、測っていない新しいインターフェイスなら `End`
/// - 後: 表に無い IID は `None`、あればその名前 @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32) -> Result<Option<Iid>, End>)]
pub(crate) fn read_iid(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, at: u32) -> Result<Option<Iid>, End> {
    use sake::win::abi::{self, Guest};
    let mut bytes = [0u8; 16];
    abi::read_into(ctx.process(), ctx.env(), Va::new(at), &mut bytes).or_unsupported(api, DxgiCase::BadPointer)?;
    match iid(&bytes) {
        Some(Iid::Direct3d10) => Err(unsupported(api, DxgiCase::Direct3d10Interface)),
        Some(Iid::Later) => Err(unsupported(api, DxgiCase::LaterInterface)),
        name => Ok(name),
    }
}

/// DXGI のオブジェクトの GetParent — 持ち主の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、鎖の裏の面、測っていない IID、書けない出力先なら `End`
/// - 後: アダプタと鎖は工場、装置はアダプタ、資源は装置の面。答えない IID は E_NOINTERFACE で NULL。持ち主の無い工場は、どの IID でも E_NOINTERFACE で NULL @test(sake::guests dxgifirst::the_default_host_matches_windows) @test(sake::guests dxgimore::the_default_host_matches_windows) @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn get_parent(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIObject::GetParent";
    let id = ctx.dll().id(API, this.0)?;
    let object = ctx.dll().object(id)?;
    if matches!(object.kind, Kind::Factory { .. }) {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_NOINTERFACE));
    }
    let parent = match (&object.kind, object.parents()) {
        // 鎖は装置と工場の参照を持つ。
        (Kind::SwapChain(_), [_, factory, ..]) => *factory,
        (_, [parent, ..]) => *parent,
        (_, []) => return Err(state("持ち主の無いオブジェクト")),
    };
    if matches!(ctx.dll().object(parent)?.kind, Kind::SwapChain(_)) {
        return Err(unsupported(API, DxgiCase::BufferParent));
    }
    hand_out(ctx, API, parent, (iid, out))
}

/// IDXGIDeviceSubObject::GetDevice — 鎖・資源・見え方の装置の、`iid` に答える面を書く。
///
/// # 契約
/// - 拒む: 面でない、装置の子でも鎖でもない、測っていない IID、書けない出力先なら `End`
/// - 後: 装置の面で S_OK。答えない IID は E_NOINTERFACE で NULL @test(sake::guests d3d11swap::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::dxgi) fn get_owner(ctx: &mut Ctx<'_, '_, Dxgi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDXGIDeviceSubObject::GetDevice";
    let id = ctx.dll().id(API, this.0)?;
    let device = ctx.dll().device_of(id)?;
    hand_out(ctx, API, device, (iid, out))
}
