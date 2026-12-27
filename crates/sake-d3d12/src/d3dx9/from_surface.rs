//! D3DXLoadSurfaceFromSurface。
//!
//! 二つの面の形を聞き、矩形の大きさが同じで色抜きが無ければ装置を聞いて、置き場で写し方を選ぶ (guest/d3dxsurf.golden)。
//! 書く面も読む面も既定の置き場なら StretchRect、主記憶から既定の置き場へなら UpdateSurface。他は読む面をロックし、
//! D3DXLoadSurfaceFromMemory と同じ順で書いて、読む面を解く。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Color, ComObject, Flags};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{leaf, state};
use sake_d3dx9_core::address::{Stride, signed_extent};
use sake_d3dx9_core::dxt::{self, Codec};
use sake_d3dx9_core::load::{self as rules, Colors, Filter, Format};
use sake_geom::{Rect, Size};
use sake_save::Save;

use super::file::blocks_made;
use super::load::{self, After, Locked, Made, Pixels, Request, rect_at, sides, word, write_rows};
use super::{D3dx9, cases::D3dx9Case, needs, profile::Asked};

mod types;
mod regions;

use types::*;
pub use types::{Call, Desc, Pair, Step, Tail};
use regions::*;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 1] = [
    api!(D3dx9, "D3DXLoadSurfaceFromSurface", load_surface_from_surface),
];

const NAME: &str = "D3DXLoadSurfaceFromSurface";
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DLOCK_READONLY と D3DLOCK_NOSYSLOCK。
const READ_LOCK: u32 = 0x810;
/// IUnknown の表の AddRef の欄。
const ADD_REF: u32 = 1;
/// IUnknown の表の Release の欄。
const RELEASE: u32 = 2;
/// IDirect3DSurface9 の表の GetDevice の欄。
const GET_DEVICE: u32 = 3;
/// IDirect3DSurface9 の表の GetDesc の欄。
const GET_DESC: u32 = 12;
/// IDirect3DSurface9 の表の LockRect の欄。
const LOCK_RECT: u32 = 13;
/// IDirect3DSurface9 の表の UnlockRect の欄。
const UNLOCK_RECT: u32 = 14;
/// IDirect3DDevice9 の表の TestCooperativeLevel の欄。
const TEST_COOPERATIVE_LEVEL: u32 = 3;
/// IDirect3DDevice9 の表の UpdateSurface の欄。
const UPDATE_SURFACE: u32 = 30;
/// IDirect3DDevice9 の表の StretchRect の欄。
const STRETCH_RECT: u32 = 34;
/// D3DTEXF_NONE。
const NO_FILTER: u32 = 0;
/// D3DSURFACE_DESC のバイト数。
const DESC_BYTES: usize = 32;

/// D3DXLoadSurfaceFromSurface。
///
/// # 契約
/// - 拒む: 矩形か面の方法の番地が読めなければ access violation、測っていない置き場の組み合わせなら `End`
/// - 後: どちらかの面が NULL なら何も呼ばず D3DERR_INVALIDCALL。他は面を聞いて写す @test(sake::guests d3dxsurf::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va, ComObject, Va, Va, Flags, Color)) -> Result<Reply, End>)]
fn load_surface_from_surface(ctx: &mut Ctx<'_, '_, D3dx9>, (target, _palette, to, source, _source_palette, from, filter, key): (ComObject, Va, Va, ComObject, Va, Va, Flags, Color)) -> Result<Reply, End> {
    if target.0 == 0 || source.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let call = Call { target: target.0, to, source: source.0, from, filter: filter.0, key: key.0 };
    describe(ctx, call.target, Step::TargetDescribed { call })
}

fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, object: u32, slot: u32, rest: Vec<Arg>, step: Step) -> Result<Reply, End> {
    leaf::call_method(ctx, ComObject(object), slot, rest, &Asked::Surface(step))
}

fn describe(ctx: &mut Ctx<'_, '_, D3dx9>, surface: u32, step: Step) -> Result<Reply, End> {
    invoke(ctx, surface, GET_DESC, vec![Arg::Block(vec![0; DESC_BYTES])], step)
}

/// `step` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めないか、測っていない失敗なら `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxsurf::the_default_host_matches_windows)
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, step: Step, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let succeeded = result.cast_signed() >= 0;
    match step {
        Step::TargetDescribed { call } => {
            let target = desc(contents)?;
            describe(ctx, call.source, Step::SourceDescribed { call, target })
        }
        Step::SourceDescribed { call, target } => compare(ctx, call, Pair { target, source: desc(contents)? }),
        Step::Device { call, pair } => {
            if !succeeded {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceCopy));
            }
            copy(ctx, call, pair, word(contents, 0, 0)?)
        }
        Step::Copied { device } => {
            if !succeeded {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceCopy));
            }
            ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
            invoke(ctx, device, RELEASE, Vec::new(), Step::Done)
        }
        Step::Done => Ok(Reply::Return(0)),
        Step::Dropped { call, pair } => describe(ctx, call.source, Step::Redescribed { call, pair }),
        Step::Redescribed { call, pair } => lock(ctx, call, Pair { source: desc(contents)?, ..pair }),
        Step::Locked { call, pair, rect } => {
            if !succeeded {
                return Err(unsupported(NAME, D3dx9Case::UnlockableSurface));
            }
            let locked = Locked { pitch: word(contents, 0, 0)?, bits: word(contents, 0, 1)? };
            invoke(ctx, call.source, ADD_REF, Vec::new(), Step::Held { call, pair, rect, locked })
        }
        Step::Held { call, pair, rect, locked } => write(ctx, call, pair, rect, locked),
        Step::Asked { tail, answer } => {
            if !succeeded {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceCopy));
            }
            let device = word(contents, 0, 0)?;
            invoke(ctx, device, TEST_COOPERATIVE_LEVEL, Vec::new(), Step::Cooperated { tail, answer, device })
        }
        Step::Cooperated { tail, answer, device } => invoke(ctx, device, RELEASE, Vec::new(), Step::Unheld { tail, answer }),
        Step::Unheld { tail, answer } => unlock(ctx, tail.source, answer),
        Step::Unlocked { source, answer } => invoke(ctx, source, RELEASE, Vec::new(), Step::Released { answer }),
        Step::Released { answer } => Ok(Reply::Return(answer)),
    }
}

/// 二つの面の形を聞いた後。矩形の大きさが同じで色抜きが無ければ装置を聞く。
fn compare(ctx: &mut Ctx<'_, '_, D3dx9>, call: Call, pair: Pair) -> Result<Reply, End> {
    let Rects { to, from } = match rects(ctx, call, pair)? {
        Ok(rects) => rects,
        Err(raised) => return Ok(raised),
    };
    let same = signed_extent(sides(to)) == signed_extent(sides(from));
    if same && call.key == 0 {
        if !inside(to, pair.target) || !inside(from, pair.source) {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredRect));
        }
        return invoke(ctx, call.source, GET_DEVICE, found(), Step::Device { call, pair });
    }
    if Pool::read(pair.source.pool) == Some(Pool::Default) && Pool::read(pair.target.pool) != Some(Pool::Default) {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceCopy));
    }
    describe(ctx, call.source, Step::Redescribed { call, pair })
}

/// 装置 `device` を聞いた後。
fn copy(ctx: &mut Ctx<'_, '_, D3dx9>, call: Call, pair: Pair, device: u32) -> Result<Reply, End> {
    let Rects { to, from } = match rects(ctx, call, pair)? {
        Ok(rects) => rects,
        Err(raised) => return Ok(raised),
    };
    let next = Step::Copied { device };
    match way(pair).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceCopy))? {
        Way::Stretch => {
            let args = vec![Arg::Value(call.source), block(&from), Arg::Value(call.target), block(&to), Arg::Value(NO_FILTER)];
            invoke(ctx, device, STRETCH_RECT, args, next)
        }
        Way::Update => {
            let [left, top, ..] = to;
            let args = vec![Arg::Value(call.source), block(&from), Arg::Value(call.target), block(&[left, top])];
            invoke(ctx, device, UPDATE_SURFACE, args, next)
        }
        Way::Locks => invoke(ctx, device, RELEASE, Vec::new(), Step::Dropped { call, pair }),
    }
}

/// 読む矩形を確かめてロックする。
fn lock(ctx: &mut Ctx<'_, '_, D3dx9>, call: Call, pair: Pair) -> Result<Reply, End> {
    let rect = match rect_or_whole(ctx, call.from, pair.source)? {
        Ok(rect) => rect,
        Err(raised) => return Ok(raised),
    };
    if !inside(rect, pair.source) {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let whole = rect == [0, 0, pair.source.width, pair.source.height];
    if !whole && Codec::from_code(pair.source.format).is_some() {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredRect));
    }
    let given = if whole { Arg::Value(0) } else { block(&rect) };
    invoke(ctx, call.source, LOCK_RECT, vec![Arg::Block(vec![0; 8]), given, Arg::Value(READ_LOCK)], Step::Locked { call, pair, rect })
}

/// 読む面をロックした画素を、書く面に読み込む。
fn write(ctx: &mut Ctx<'_, '_, D3dx9>, call: Call, pair: Pair, rect: [u32; 4], locked: Locked) -> Result<Reply, End> {
    ctx.set_last_error(WinError::MOD_NOT_FOUND)?;
    let size = signed_extent(sides(rect)).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredRect))?;
    // ロックした番地は矩形の左上を指す。
    let request = Request {
        surface: call.target,
        to: call.to,
        memory: Va::new(locked.bits),
        format: pair.source.format,
        pitch: locked.pitch,
        from: [0, 0, size.width, size.height],
        filter: call.filter,
        key: call.key,
        pixels: Pixels::Surface,
    };
    let asks_device = Pool::read(pair.source.pool) == Some(Pool::Default) && Pool::read(pair.target.pool) != Some(Pool::Default);
    load::begin(ctx, request, After::Surface(Tail { source: call.source, asks_device }))
}

/// 書く面への読み込みが答え `answer` で終わった。読む面を解く。
pub(super) fn loaded(ctx: &mut Ctx<'_, '_, D3dx9>, tail: Tail, answer: u32) -> Result<Reply, End> {
    if tail.asks_device {
        return invoke(ctx, tail.source, GET_DEVICE, found(), Step::Asked { tail, answer });
    }
    unlock(ctx, tail.source, answer)
}

fn unlock(ctx: &mut Ctx<'_, '_, D3dx9>, source: u32, answer: u32) -> Result<Reply, End> {
    invoke(ctx, source, UNLOCK_RECT, Vec::new(), Step::Unlocked { source, answer })
}

/// ロックした面の `rows` 行 (一行 `line` バイト) の、詰めたバイト。
fn read_lines(ctx: &mut Ctx<'_, '_, D3dx9>, rows: u32, line: u32, request: Request) -> Result<Result<Vec<u8>, Reply>, End> {
    let mut bytes = Vec::new();
    for row in 0..rows {
        let at = Stride { base: request.memory.get(), step: request.pitch }.at(row);
        match ctx.read_vec_or_raise(Va::new(at), host_len(line))? {
            Ok(read) => bytes.extend_from_slice(&read),
            Err(raised) => return Ok(Err(raised)),
        }
    }
    Ok(Ok(bytes))
}

/// ロックした `size` の段の塊の、詰めたバイト。
fn read_blocks(ctx: &mut Ctx<'_, '_, D3dx9>, codec: Codec, size: Size<u32>, request: Request) -> Result<Result<Vec<u8>, Reply>, End> {
    read_lines(ctx, codec.rows(size.height), codec.row_bytes(size.width), request)
}

/// ロックした塊の面の画素を、大きさ `size` の形式 `to` に直す。
pub(super) fn blocks_pixels(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, codec: Codec, to: u32, size: Size<u32>, filter: Filter) -> Result<Made, End> {
    let format = Format::from_code(to).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
    let [_, _, width, height] = request.from;
    let within = Size { width, height };
    let bytes = match read_blocks(ctx, codec, within, request)? {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(Err(raised))),
    };
    let colors = dxt::decode(codec, &bytes, within, needs::x87_control(ctx)?).ok_or(state("読む画素が足りない"))?;
    Ok(Ok(rules::load_colors(Colors { size: within, colors: &colors }, format, size, filter, request.key).ok_or(state("読む画素が足りない"))?))
}

/// 塊の形式の書く面に、大きさを変えずに書く。
pub(super) fn store_blocks(ctx: &mut Ctx<'_, '_, D3dx9>, request: Request, (codec, filter): (Codec, Filter), (size, rect): (Size<u32>, [u32; 4]), locked: Locked) -> Result<Result<u32, Reply>, End> {
    let [_, _, width, height] = request.from;
    let Rect { left, top, .. } = sides(rect);
    if (width, height) != (size.width, size.height) || request.key != 0 || left != 0 || top != 0 {
        return Err(unsupported(NAME, D3dx9Case::UnmeasuredBlockLoad));
    }
    let source = Codec::from_code(request.format);
    let (format, read) = if let Some(source) = source {
        (Format::A8R8G8B8, read_blocks(ctx, source, size, request)?)
    } else {
        let format = Format::from_code(request.format).ok_or(unsupported(NAME, D3dx9Case::UnmeasuredSurfaceFormat))?;
        (format, read_lines(ctx, height, format.row_bytes(width), request)?)
    };
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(raised) => return Ok(Err(raised)),
    };
    let made = blocks_made(ctx, (codec, filter.dither), size, (source, format, &bytes))?;
    Ok(write_rows(ctx, &made, host_len(codec.row_bytes(size.width)), (locked.bits, locked.pitch))?.map(|()| 0))
}
