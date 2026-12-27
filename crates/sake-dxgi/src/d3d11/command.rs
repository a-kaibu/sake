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

/// 直ちの文脈 `context` で命令を行う。
///
/// # 契約
/// - 拒む: 指す物が無いか、命令を行えなければ `End`
/// - 後: 命令の分だけ中身か問い合わせが進む。描画は記録した時の状態で描き、文脈の状態は変えない @test(sake::guests d3d11deferred::the_default_host_matches_windows)
fn perform(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, command: Command) -> Result<(), End> {
    match command {
        Command::Fill { resource, sheets, apart, pixel, mask } => fill(ctx.dll_mut(), resource, &sheets, apart, (pixel, mask)),
        Command::Write { to, sub, region, bytes } => {
            let part = ctx.dll().resource_of(to)?.part(sub).ok_or(state("資源の番が無い"))?;
            scatter(ctx, to, part, region.into(), &bytes)
        }
        Command::Copy { to, to_sub, place, from, from_sub, region } => {
            let into = ctx.dll().resource_of(to)?.part(to_sub);
            let part = ctx.dll().resource_of(from)?.part(from_sub);
            let (into, part) = into.zip(part).ok_or(state("資源の番が無い"))?;
            let bytes = extract(ctx, from, part, region.into())?;
            scatter(ctx, to, into, place.into(), &bytes)
        }
        Command::Resolve { to, to_sub, from, from_sub, format } => super::resolve::resolve(ctx, (to, to_sub), (from, from_sub), format),
        Command::Mips { resource, format, volume, steps } => steps.into_iter().try_for_each(|step| super::shrink::shrink(ctx, resource, format, step, volume)),
        Command::Draw { pipeline, count, order, instances } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            super::draw::render(ctx, api, context, Call { count, order, instances })?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::Indirect { pipeline, arguments, offset, listed } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            super::draw::render_indirect(ctx, api, context, arguments, (offset, listed))?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::Dispatch { pipeline, groups } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            super::compute::run(ctx, api, context, groups)?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::DispatchIndirect { pipeline, arguments, offset } => {
            let own = core::mem::replace(ctx.dll_mut().pipeline_mut(context)?, *pipeline);
            super::compute::run_indirect(ctx, api, context, arguments, offset)?;
            *ctx.dll_mut().pipeline_mut(context)? = own;
            Ok(())
        }
        Command::Count { view, value } => {
            ctx.dll_mut().view_mut(view)?.count = value;
            Ok(())
        }
        Command::CopyCount { into, offset, view } => super::compute::copy_count(ctx, api, into, view, offset),
        Command::Begin(query) => super::query::advance(ctx, context, query, Progress::Open),
        Command::End(query) => {
            let now = performance_count(ctx.now());
            super::query::advance(ctx, context, query, Progress::Ended(now))
        }
    }
}

/// 面 `sheets` を一画素 `pixel` で、覆い `mask` のビットだけ塗りつぶす命令を、資源 `id` の中身へ溜める。`apart` は、面が重ならないか。
///
/// # 契約
/// - 拒む: 面が 16 ビットの高さに収まらないか、中身がゲストのメモリにあれば内部の不変条件の違反
/// - 後: 読むと、面の全ての画素が塗られている @test(sake::guests d3d11use::the_default_host_matches_windows)
/// - 失敗: 変えうる dxgi — 資源を借りた後で、中身がゲストのメモリに在ると分かって止まる
#[flux_rs::spec(fn(&mut Dxgi, Id, &[Sheet], bool, (Vec<u8>, Vec<u8>)) -> Result<(), End>)]
fn fill(dxgi: &mut Dxgi, id: Id, sheets: &[Sheet], apart: bool, (pixel, mask): (Vec<u8>, Vec<u8>)) -> Result<(), End> {
    let odd = || state("塗りつぶす面");
    let bytes = u32::try_from(pixel.len()).map_err(|_| odd())?;
    let (surfaces, painted) = surfaces(sheets, bytes).ok_or_else(odd)?;
    let Memory::Host(old) = &mut dxgi.resource_mut(id)?.memory else { return Err(odd()) };
    let covers = apart && painted == sake::guest::len64(old.size()) && mask.iter().all(|bits| *bits == 0xFF);
    let painted = Contents::painted(vec![core::mem::take(old)], &[covers], Action::Fill(0, Rc::new(Fill { surfaces, pixel, mask })));
    *old = painted.into_iter().next().ok_or_else(odd)?;
    Ok(())
}

/// ID3D11Device::CreateDeferredContext と、版 1・2・3 の装置の同じ方法。
///
/// # 契約
/// - 拒む: 装置でないか、書けない出力先なら `End`
/// - 後: 一つのスレッドの装置は DXGI_ERROR_INVALID_CALL、旗があれば E_INVALIDARG、出力先が NULL なら S_FALSE で何も書かない。他は参照 1 の遅延コンテキストを書いて S_OK @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(super) fn create_deferred_context(ctx: &mut Ctx<'_, '_, Dxgi>, (this, flags, out): (ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11Device::CreateDeferredContext";
    let (device, found) = ctx.dll().device(API, this.0)?;
    if !found.multithread() {
        return Ok(Reply::Return(INVALID_CALL));
    }
    if flags.0 != 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if out.get() == 0 {
        return Ok(Reply::Return(S_FALSE));
    }
    let addr = make(ctx, Kind::Child(Child::Deferred(Box::default())), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    Ok(Reply::Return(S_OK))
}

/// ID3D11DeviceContext::FinishCommandList。
///
/// # 契約
/// - 拒む: 文脈でないか、出力先が NULL か書けなければ `End`
/// - 後: 直ちの文脈は NULL を書いて DXGI_ERROR_INVALID_CALL。遅延コンテキストは、閉じていない写しも書く命令にして、記録した命令の列を書いて S_OK。写した領域は返し、`restore` が偽なら文脈の状態は初めのものになる @test(sake::guests d3d11deferred::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, Bool32, Va)) -> Result<Reply, End>)]
pub(super) fn finish_command_list(ctx: &mut Ctx<'_, '_, Dxgi>, (this, restore, out): (ComObject, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::FinishCommandList";
    let context = ctx.dll().context(API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, D3d11Case::BadPointer));
    }
    if !ctx.dll().deferred(context)? {
        put(ctx, API, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(INVALID_CALL));
    }
    let maps = core::mem::take(&mut ctx.dll_mut().recording(context)?.maps);
    for mapped in maps {
        if mapped.open {
            record_write(ctx, API, context, &mapped)?;
        }
        ctx.free_pages(mapped.memory)?;
    }
    let device = ctx.dll().device_of(context)?;
    let commands = core::mem::take(&mut ctx.dll_mut().recording(context)?.commands);
    let addr = make(ctx, Kind::Child(Child::List(Rc::new(commands))), vec![device], Vec::new())?;
    put(ctx, API, out.get(), &addr.to_le_bytes())?;
    if restore.0 == 0 {
        forget_state(ctx, context)?;
    }
    Ok(Reply::Return(S_OK))
}

/// 文脈の状態を初めのものにする。
///
/// # 契約
/// - 拒む: 文脈でないか、物を手放せなければ `End`
/// - 後: 全ての口が空 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
fn forget_state(ctx: &mut Ctx<'_, '_, Dxgi>, context: Id) -> Result<(), End> {
    let held = ctx.dll_mut().pipeline_mut(context)?.clear();
    held.into_iter().try_for_each(|id| let_go(ctx, id))
}

/// ID3D11DeviceContext::ExecuteCommandList。
///
/// # 契約
/// - 拒む: 文脈とコマンドリストでないか、命令を行えなければ `End`
/// - 後: 直ちの文脈は列の命令を順に行い、遅延コンテキストは列の命令を記録する。`restore` が偽なら、その文脈の状態は初めのものになる @test(sake::guests d3d11deferred::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject, ComObject, Bool32)) -> Result<Reply, End>)]
pub(super) fn execute_command_list(ctx: &mut Ctx<'_, '_, Dxgi>, (this, list, restore): (ComObject, ComObject, Bool32)) -> Result<Reply, End> {
    const API: &str = "ID3D11DeviceContext::ExecuteCommandList";
    let context = ctx.dll().context(API, this.0)?;
    let id = ctx.dll().id(API, list.0)?;
    let Kind::Child(Child::List(commands)) = &ctx.dll().object(id)?.kind else {
        return Err(unsupported(API, D3d11Case::NotCommandList));
    };
    let commands = Rc::clone(commands);
    for command in commands.iter() {
        submit(ctx, API, context, command.clone())?;
    }
    if restore.0 == 0 {
        forget_state(ctx, context)?;
    }
    Ok(Reply::Return(0))
}

/// 写した領域の中身を、番の全体へ書く命令にして記録する。
///
/// # 契約
/// - 拒む: 読めないか、資源の番が無ければ `End`
/// - 後: 列に書く命令が増える @test(sake::guests d3d11deferred::the_default_host_matches_windows)
fn record_write(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, mapped: &Mapped<Va>) -> Result<(), End> {
    let len = usize::try_from(mapped.len).map_err(|_| state("写した領域の長さ"))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), mapped.memory, len).or_unsupported(api, D3d11Case::BadPointer)?;
    let part = ctx.dll().resource_of(mapped.resource)?.part(mapped.sub).ok_or(state("資源の番が無い"))?;
    submit(ctx, api, context, Command::Write { to: mapped.resource, sub: mapped.sub, region: ([0; 3], part.level.size).into(), bytes })
}

/// 遅延コンテキストの Map。
///
/// # 契約
/// - 拒む: 資源でないか、旗があるか、書けない出力先なら `End`
/// - 後: 動的な資源の WRITE_DISCARD は新しい領域を、この列で捨てた後の WRITE_NO_OVERWRITE は同じ領域を書き、行と面の歩幅は 0。捨てる前の WRITE_NO_OVERWRITE は D3D11_ERROR_DEFERRED_CONTEXT_MAP_WITHOUT_INITIAL_DISCARD、他の写し方は E_INVALIDARG で、番地にだけ 0 を書く @test(sake::guests d3d11deferred::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 領域を確保した後で書けずに止まる
pub(super) fn map_deferred(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, (resource, sub, kind, flags, out): (ComObject, Index, ValueType, Flags, Va)) -> Result<Reply, End> {
    if flags.0 != 0 {
        return Err(unsupported(api, D3d11Case::MapFlags));
    }
    let (id, found) = ctx.dll().resource(api, resource.0)?;
    let part = found.part(sub.0).filter(|_| found.usage == Usage::Dynamic && matches!(kind.0, DISCARD | NO_OVERWRITE) && allowed(MapTarget { shape: found.shape, usage: found.usage, cpu: found.cpu }, kind.0));
    let Some(part) = part else {
        put(ctx, api, out.get(), &0u32.to_le_bytes())?;
        return Ok(Reply::Return(E_INVALIDARG));
    };
    let [_, _, deep] = part.level.size;
    let len = part.level.bytes(deep).ok_or(state("番の大きさ"))?;
    let at = Sub { resource: id, sub: sub.0 };
    let memory = if kind.0 == NO_OVERWRITE {
        let Some(memory) = reopen(&mut ctx.dll_mut().recording(context)?.maps, at) else {
            put(ctx, api, out.get(), &0u32.to_le_bytes())?;
            return Ok(Reply::Return(MAP_WITHOUT_DISCARD));
        };
        memory
    } else {
        let Some(memory) = needs::allocate_surface(ctx, len)? else {
            return Ok(Reply::Return(E_OUTOFMEMORY));
        };
        discard(&mut ctx.dll_mut().recording(context)?.maps, at, memory, len);
        memory
    };
    put_words(ctx, api, out, [memory.get(), 0, 0])?;
    Ok(Reply::Return(S_OK))
}

/// 遅延コンテキストの Unmap。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 写している領域があれば、その中身を書く命令を記録する @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub(super) fn unmap_deferred(ctx: &mut Ctx<'_, '_, Dxgi>, api: &'static str, context: Id, resource: ComObject, sub: Index) -> Result<Reply, End> {
    let (id, _) = ctx.dll().resource(api, resource.0)?;
    let open = close(&mut ctx.dll_mut().recording(context)?.maps, Sub { resource: id, sub: sub.0 });
    if let Some(mapped) = open {
        record_write(ctx, api, context, &mapped)?;
    }
    Ok(Reply::Return(0))
}

/// コマンドリストの主な面を書かずに返す (GetDevice などは装置の子の共通の方法)。
///
/// # 契約
/// - 拒む: コマンドリストでなければ `End`
/// - 後: 0 @test(sake::guests d3d11deferred::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dxgi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_list_flags(ctx: &mut Ctx<'_, '_, Dxgi>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "ID3D11CommandList::GetContextFlags";
    let id = ctx.dll().id(API, this.0)?;
    if !matches!(&ctx.dll().object(id)?.kind, Kind::Child(Child::List(_))) {
        return Err(unsupported(API, D3d11Case::NotCommandList));
    }
    Ok(Reply::Return(0))
}
