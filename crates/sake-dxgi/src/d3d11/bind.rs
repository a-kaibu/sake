//! 文脈に結び付けた物: 描く先・シェーダの資源・状態・シェーダ・頂点の並び。
//!
//! 実機 (guest/d3d11use.golden): 結び付けは見せる参照の数を変えず (内の参照で生かす)、Get は見せる参照を一つ増やす。
//! 同じ番を描く先とシェーダの資源の両方には結び付けない: 描く先にするとシェーダの口から外し、描く先を見る見え方は口に入らない。

use crate::dxgi::object::ended;
use sake_d3d11_core::object::lookup;
use sake_d3d11_core::address;
use sake_d3d11_core::pipeline::{Exchange, Pipeline, Slot};
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::d3d11::cases::D3d11Case;
use sake::win::ctx::Ctx;
use crate::dxgi::Dxgi;
use crate::dxgi::object::{face, let_go, put};
use sake_d3d11_core::faces::Face;
use sake_d3d11_core::lives::Id;

impl Dxgi {
    /// 番号 `id` の文脈の状態。
    pub(super) fn pipeline(&self, id: Id) -> Result<&Pipeline<Id>, End> {
        lookup::pipeline(&self.objects, id).map_err(|halt| ended("ID3D11DeviceContext", halt))
    }

    /// [`Dxgi::pipeline`] の書き換えられる形。
    pub(super) fn pipeline_mut(&mut self, id: Id) -> Result<&mut Pipeline<Id>, End> {
        lookup::pipeline_mut(&mut self.objects, &mut self.discarded, id).map_err(|halt| ended("ID3D11DeviceContext", halt))
    }
}

/// 呼び出しの間に状態を書いた、D3D10 の装置の ID3D11DeviceContext の状態を捨てる。
///
/// # 契約
/// - 拒む: 文脈が無いか、手放せなければ `End`
/// - 後: その文脈の状態は初めのもの @test(sake::guests d3d10ghost::the_default_host_matches_windows) @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub(crate) fn discard_state(ctx: &mut Ctx<'_, '_, Dxgi>) -> Result<(), End> {
    let Some(context) = ctx.dll_mut().discarded.take() else {
        return Ok(());
    };
    let held = ctx.dll_mut().pipeline_mut(context)?.clear();
    ctx.dll_mut().discarded = None;
    held.into_iter().try_for_each(|id| let_go(ctx, id))
}

/// 資源 `resource` を見る見え方を、装置の直ちの文脈の全ての口から外す。
///
/// # 契約
/// - 拒む: 資源の装置か文脈が無いか、見え方を消せなければ `End`
/// - 後: どの口にもその資源を見る見え方が無い @test(sake::guests d3d11swap::the_default_host_matches_windows)
pub(crate) fn unbind(ctx: &mut Ctx<'_, '_, Dxgi>, resource: Id) -> Result<(), End> {
    let dxgi = ctx.dll();
    let context = dxgi.kept(dxgi.device_of(resource)?)?;
    let slots = dxgi.pipeline(context)?.seeing(|id| dxgi.view_of(id), resource);
    slots.into_iter().try_for_each(|slot| attach(ctx, context, slot, None))
}

/// 口 `slot` の物を `new` に替える。
///
/// # 契約
/// - 拒む: 文脈か物が無いか、前の物を消せなければ `End`
/// - 後: `new` の内の参照が一つ増え、前の物の内の参照が一つ減る @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 順序: 新しい物を持ってから前の物を手放す (同じ物でも消えない)
pub(super) fn attach(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id, slot: Slot, new: Option<Id>) -> Result<(), End> {
    // 錠を持たないバッファは頂点・番号・定数・流し出す先に結べない (guest/d3d11keyedbind.golden)。
    let new = new.filter(|id| !matches!(slot, Slot::Vertex(_) | Slot::Index | Slot::Constants(..) | Slot::Stream(_)) || !ctx.dll().locked_out(*id));
    let Exchange { held, released } = ctx.dll_mut().pipeline_mut(context)?.exchange(slot, new);
    if let Some(held) = held {
        ctx.dll_mut().hold(held)?;
    }
    if let Some(released) = released {
        let_go(ctx, released)?;
    }
    Ok(())
}

/// 口 `slot` の物の主な面を `out` へ書き、参照を一つ増やす。
///
/// # 契約
/// - 拒む: 文脈が無いか、書けない出力先なら `End`
/// - 後: 口が空なら NULL を書く。`out` が NULL なら何もしない @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, Id, Slot, u32) -> Result<(), End>)]
pub(super) fn hand(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, slot: Slot, out: u32) -> Result<(), End> {
    if out == 0 {
        return Ok(());
    }
    let addr = match ctx.dll().pipeline(context)?.at(slot) {
        Some(id) => {
            ctx.dll_mut().retain(id)?;
            face(ctx, id, Face::Main)?
        }
        None => 0,
    };
    put(ctx, api, out, &addr.to_le_bytes())
}

/// ゲストの `count` 個のポインタの並び。
///
/// # 契約
/// - 拒む: 読めない番地なら `End`
/// - 後: 並びの順のポインタ @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, &str, u32, u32) -> Result<Vec<u32>, End>)]
pub(super) fn pointers(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, list: u32, count: u32) -> Result<Vec<u32>, End> {
    let len = address::words(count).ok_or(unsupported(api, D3d11Case::BadPointer))?;
    if len == 0 {
        return Ok(Vec::new());
    }
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(list), len).or_unsupported(api, D3d11Case::BadPointer)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect())
}
