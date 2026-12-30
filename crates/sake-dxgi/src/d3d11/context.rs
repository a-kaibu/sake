//! 直ちの文脈 (ID3D11DeviceContext) の、文脈そのものを尋ねる方法。

use crate::dxgi::object::ended;
use sake_d3d11_core::object::lookup;
use sake::guest::Va;
use sake::win::args::ComObject;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{Kind, face, put};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;

impl Dxgi {
    /// 面 `this` (文脈か ID3D10Device) の文脈の番号。
    pub(super) fn context(&self, api: &'static str, this: u32) -> Result<Id, End> {
        lookup::context(&self.objects, this).map_err(|halt| ended(api, halt))
    }

    /// 装置 `device` が D3D10 の面に答えるか。D3D10 の装置か、状態の物を作った装置。
    pub(crate) fn answers_ten(&self, device: Id) -> Result<bool, End> {
        Ok(self.object(device)?.held().len() > 1)
    }

    /// 文脈 `id` の呼び出しが効かないか。効かない呼び出しは状態が残らず、描く・写す・消す命令は行わない。
    ///
    /// D3D10 の装置の ID3D11DeviceContext は効かない (guest/d3d10ghost.golden・d3d10pipe.golden)。D3D11 の装置は、D3D10 の形の
    /// 状態が入っている間は D3D11 の文脈が、他の間は D3D10 の面が効かない (guest/d3d11ctxten.golden)。
    pub(super) fn detached(&self, id: Id) -> Result<bool, End> {
        lookup::detached(&self.objects, id).map_err(|halt| ended("ID3D11DeviceContext", halt))
    }

    /// 面 `this` の文脈が、内容を変える命令を捨てるか。
    pub(super) fn drops(&self, api: &'static str, this: u32) -> Result<bool, End> {
        self.detached(self.context(api, this)?)
    }

    /// 装置 `device` の GetImmediateContext が返す文脈。
    pub(super) fn immediate(&self, device: Id) -> Result<Id, End> {
        match self.object(device)?.held().get(1) {
            Some(second) if matches!(&self.object(device)?.kind, Kind::Device(found) if found.is_ten()) => Ok(*second),
            Some(_) | None => self.kept(device),
        }
    }
}

/// ID3D11DeviceChild::GetDevice — 装置の子はどれも同じ。
///
/// # 契約
/// - 拒む: 面でないか、書けない出力先なら `End`
/// - 後: 装置の主な面を書き、参照を一つ増やす @test(sake::guests d3d11device::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_device(ctx: &mut Ctx<'_, '_, Dxgi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceChild::GetDevice";
    let id = ctx.dll().id(API, this.0)?;
    let device = ctx.dll().device_of(id)?;
    ctx.dll_mut().retain(device)?;
    let addr = face(ctx, device, Face::Main)?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(0))
}
