//! 中身を変える命令と、遅延コンテキストとコマンドリスト。
//!
//! 描く・消す・写す・解決する・縮小した段を作る・問い合わせる命令は [`submit`] を通る。直ちの文脈ではすぐに行い、遅延コンテキストでは
//! [`Command`] として記録する。記録した命令は指す物の内の参照を持ち、実行は FinishCommandList で閉じた列を順に行う
//! (guest/d3d11deferred.golden)。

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
use sake_d3d11_core::copy::Region;
use sake_d3d11_core::lives::Id;
use sake_d3d11_core::map::{MapTarget, allowed};
use sake_d3d11_core::pipeline::Pipeline;
use sake_d3d11_core::query::Progress;
use sake_d3d11_core::recording::{Mapped, Sub, close, discard, reopen};
use sake_d3d11_core::resource::Usage;
use sake_raster::shading::contents::Contents;
use sake_raster::shading::paint::{Action, Fill};
use sake_save::Save;

use super::Kind as Child;
use super::copy::{extract, scatter};
use super::draw::{Call, Order};
use sake_d3d11_core::vertices::Instances;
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

/// 資源の中の範囲 (記録に持つ形。組の欄を持つ型の derive(Clone) は Flux が落ちる)。
#[derive(Clone, Copy, Debug, Save)]
pub(crate) struct Area {
    /// 角。
    #[save(1)]
    corner: [u32; 3],
    /// 寸法。
    #[save(2)]
    size: [u32; 3],
}

impl From<Region> for Area {
    fn from((corner, size): Region) -> Self {
        Self { corner, size }
    }
}

impl From<Area> for Region {
    fn from(Area { corner, size }: Area) -> Self {
        (corner, size)
    }
}

/// 中身を変えるか、順番に意味のある命令。引数は確かめ終えた値で、ゲストのメモリから読む物は写してある。
#[derive(Clone, Debug, Save)]
pub(crate) enum Command {
    /// 面を一つの画素で塗る。
    #[save(1)]
    Fill {
        #[save(1)]
        resource: Id,
        #[save(2)]
        sheets: Vec<Sheet>,
        /// 面が重ならないか。
        #[save(3)]
        apart: bool,
        #[save(4)]
        pixel: Vec<u8>,
        /// 覆うビット。
        #[save(5)]
        mask: Vec<u8>,
    },
    /// 詰めた行の並びを、資源の番の範囲へ書く。
    #[save(2)]
    Write {
        #[save(1)]
        to: Id,
        #[save(2)]
        sub: u32,
        #[save(3)]
        region: Area,
        #[save(4)]
        bytes: Vec<u8>,
    },
    /// 資源の範囲を、実行する時の中身で別の資源へ写す。
    #[save(3)]
    Copy {
        #[save(1)]
        to: Id,
        #[save(2)]
        to_sub: u32,
        #[save(3)]
        place: Area,
        #[save(4)]
        from: Id,
        #[save(5)]
        from_sub: u32,
        #[save(6)]
        region: Area,
    },
    /// 標本の多い面をまとめる。
    #[save(4)]
    Resolve {
        #[save(1)]
        to: Id,
        #[save(2)]
        to_sub: u32,
        #[save(3)]
        from: Id,
        #[save(4)]
        from_sub: u32,
        #[save(5)]
        format: u32,
    },
    /// 縮小した段を順に作る。
    #[save(5)]
    Mips {
        #[save(1)]
        resource: Id,
        #[save(2)]
        format: u32,
        #[save(3)]
        volume: bool,
        #[save(4)]
        steps: Vec<u32>,
    },
    /// 三角形を、記録した時の文脈の状態で描く。
    #[save(6)]
    Draw {
        #[save(1)]
        pipeline: Box<Pipeline<Id>>,
        #[save(2)]
        count: u32,
        #[save(3)]
        order: Order,
        #[save(4, absent = Instances::ONE)]
        instances: Instances,
    },
    /// 引数のバッファを実行する時に読んで描く。
    #[save(9)]
    Indirect {
        #[save(1)]
        pipeline: Box<Pipeline<Id>>,
        #[save(2)]
        arguments: Id,
        #[save(3)]
        offset: u32,
        /// 番号の描画か。
        #[save(4)]
        listed: bool,
    },
    /// 計算の段を、記録した時の文脈の状態で、組の数だけ動かす。
    #[save(10)]
    Dispatch {
        #[save(1)]
        pipeline: Box<Pipeline<Id>>,
        #[save(2)]
        groups: [u32; 3],
    },
    /// 計算の段を、実行する時の引数のバッファの組の数だけ動かす。
    #[save(11)]
    DispatchIndirect {
        #[save(1)]
        pipeline: Box<Pipeline<Id>>,
        #[save(2)]
        arguments: Id,
        #[save(3)]
        offset: u32,
    },
    /// 順番の無い見え方の隠れた数えを置き換える。
    #[save(12)]
    Count {
        #[save(1)]
        view: Id,
        #[save(2)]
        value: u32,
    },
    /// 順番の無い見え方の隠れた数えをバッファに写す。
    #[save(13)]
    CopyCount {
        #[save(1)]
        into: Id,
        #[save(2)]
        offset: u32,
        #[save(3)]
        view: Id,
    },
    /// 問い合わせを始める。
    #[save(7)]
    Begin(#[save(1)] Id),
    /// 問い合わせを終える。
    #[save(8)]
    End(#[save(1)] Id),
}

impl Command {
    /// 命令が指す物。記録している間は内の参照を一つずつ持つ。
    ///
    /// # 契約
    /// - 後: 指す物の並び @test(sake::guests d3d11deferred::the_default_host_matches_windows)
    pub(crate) fn objects(&self) -> Vec<Id> {
        match self {
            Command::Fill { resource, .. } | Command::Mips { resource, .. } => vec![*resource],
            Command::Write { to, .. } => vec![*to],
            Command::Copy { to, from, .. } | Command::Resolve { to, from, .. } => vec![*to, *from],
            Command::Draw { pipeline, .. } | Command::Dispatch { pipeline, .. } => pipeline.all(),
            Command::Indirect { pipeline, arguments, .. } | Command::DispatchIndirect { pipeline, arguments, .. } => pipeline.all().into_iter().chain([*arguments]).collect(),
            Command::Begin(query) | Command::End(query) => vec![*query],
            Command::Count { view, .. } => vec![*view],
            Command::CopyCount { into, view, .. } => vec![*into, *view],
        }
    }
}

/// 遅延コンテキスト。
#[derive(Debug, Default, Save)]
pub(crate) struct Deferred {
    /// 文脈の状態。
    #[save(1)]
    pub(crate) pipeline: Pipeline<Id>,
    /// 記録した命令。
    #[save(2)]
    pub(crate) commands: Vec<Command>,
    /// この列で捨てて写した領域 (新しい順に後ろ)。
    #[save(3)]
    pub(crate) maps: Vec<Mapped<Va>>,
}

impl Deferred {
    /// 内の参照を持つ物。
    ///
    /// # 契約
    /// - 後: 結び付けた物と、記録した命令の指す物 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
    pub(crate) fn holding(&self) -> Vec<Id> {
        self.pipeline.all().into_iter().chain(self.commands.iter().flat_map(Command::objects)).collect()
    }
}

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
