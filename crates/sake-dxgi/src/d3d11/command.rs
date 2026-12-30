//! 中身を変える命令と、遅延コンテキストとコマンドリスト。
//!
//! 描く・消す・写す・解決する・縮小した段を作る・問い合わせる命令は [`submit`] を通る。直ちの文脈ではすぐに行い、遅延コンテキストでは
//! [`Command`] として記録する。記録した命令は指す物の内の参照を持ち、実行は FinishCommandList で閉じた列を順に行う
//! (guest/d3d11deferred.golden)。

pub(crate) use sake_d3d11_core::object::commands::{Command, Deferred};
use std::rc::Rc;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::{Bool32, ComObject, Flags, Index, ValueType};
use sake::win::ctx::Ctx;
use sake_kernel32::clock::performance_count;
use sake::win::ole32::com::S_OK;
use sake::win::state;
use sake_d3d11_core::clear::{Sheet, surfaces};
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::map::{MapTarget, allowed};
use sake_d3d11_core::query::Progress;
use sake_d3d11_core::recording::{Mapped, Sub, close, discard, reopen};
use sake_d3d11_core::resource::Usage;
use sake_raster::shading::contents::Contents;
use sake_raster::shading::paint::{Action, Fill};

use super::Kind as Child;
use super::copy::{extract, scatter};
use super::draw::Call;
use super::store::Memory;
use crate::d3d11::cases::D3d11Case;
use crate::dxgi::needs;
use crate::dxgi::object::{Kind, let_go, make, put, put_words};
use crate::dxgi::{Dxgi, E_INVALIDARG, E_OUTOFMEMORY, INVALID_CALL, S_FALSE};
mod mapping;
pub(super) use mapping::{get_list_flags, map_deferred, unmap_deferred};
use mapping::record_write;
mod performing;
mod lists;
use performing::*;
pub(super) use lists::*;

/// D3D11_ERROR_DEFERRED_CONTEXT_MAP_WITHOUT_INITIAL_DISCARD。
const MAP_WITHOUT_DISCARD: u32 = 0x887C_0004;
/// D3D11_DEVICE_CONTEXT_DEFERRED。
pub(super) const DEFERRED: u32 = 1;
/// D3D11_MAP_WRITE_DISCARD。
const DISCARD: u32 = 4;
/// D3D11_MAP_WRITE_NO_OVERWRITE。
const NO_OVERWRITE: u32 = 5;

impl Dxgi {
    /// 文脈 `context` が遅延コンテキストか。
    pub(super) fn deferred(&self, context: Id) -> Result<bool, End> {
        Ok(matches!(&self.object(context)?.kind, Kind::Child(Child::Deferred(_))))
    }

    /// 遅延コンテキスト `context`。
    fn recording(&mut self, context: Id) -> Result<&mut Deferred, End> {
        let Kind::Child(Child::Deferred(deferred)) = &mut self.object_mut(context)?.kind else {
            return Err(state("遅延コンテキストでないオブジェクト"));
        };
        Ok(deferred)
    }
}

/// 文脈 `context` に命令を出す。
///
/// # 契約
/// - 拒む: 命令を行えないか、指す物が無ければ `End`
/// - 後: 直ちの文脈なら命令を行い、遅延コンテキストなら指す物の内の参照を持って記録する @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub(super) fn submit(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, command: Command) -> Result<(), End> {
    if !ctx.dll().deferred(context)? {
        return perform(ctx, api, context, command);
    }
    for id in command.objects() {
        ctx.dll_mut().hold(id)?;
    }
    ctx.dll_mut().recording(context)?.commands.push(command);
    Ok(())
}
