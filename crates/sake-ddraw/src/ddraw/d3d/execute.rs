//! Direct3D 2 の実行バッファ (IDirect3DExecuteBuffer と IDirect3DDevice::Execute)。
//!
//! 命令の読みは [`sake_ddraw_core::execute`]。中身はゲストのメモリに置き、Lock がその番地を渡す。

use sake::end::End;
use sake::guest::{PageLen, Va};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Number, ValueType};
use sake::win::ctx::Ctx;
use sake_ddraw_core::execute::{Step, run};
use sake_num::Clamped;
use sake_raster::soft3d::clip::small_f32;
use sake_save::Save;

use super::any_device7;
use super::draw::draw_bytes;
use super::early::{any_early, any_early_mut, set_render_state_early};
use super::early_draw::ready_with;
use super::view::viewport;
use crate::ddraw::api::{DD_OK, read_in, read_word, read_words, write_out, write_words};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::{core_of, new_object};
use crate::ddraw::vtables::IDIRECT3DEXECUTEBUFFER;
use crate::ddraw::{Ddraw, Kind};

const D3DERR_EXECUTE_LOCKED: u32 = 0x8876_02ca;
const D3DERR_EXECUTE_NOT_LOCKED: u32 = 0x8876_02cb;
/// D3DEXECUTEBUFFERDESC の大きさ。
const DESC_SIZE: u32 = 20;
/// D3DEXECUTEDATA の大きさ。
const DATA_SIZE: u32 = 48;
/// dwFlags の「dwBufferSize を指定した」と「lpData を指定した」。
const BUFSIZE: u32 = 1;
const LPDATA: u32 = 4;
/// 実行の後の dsStatus.dwStatus (D3DSTATUS_ZNOTVISIBLE)。
const AFTER_STATUS: u32 = 0x0100_0000;
/// D3DEXECUTE_CLIPPED と D3DEXECUTE_UNCLIPPED。
const CLIPPED: u32 = 1;
const UNCLIPPED: u32 = 2;
/// 画面の座標の頂点の形 (D3DFVF_TLVERTEX)。
const TLVERTEX: u32 = 0x1c4;
/// 描くときに、装置のクリップの状態と範囲を書き換えない旗 (D3DDP_DONOTCLIP と DONOTUPDATEEXTENTS)。
const UNTRACKED: u32 = 0xc;

/// 実行バッファの状態。
#[derive(Debug, Save)]
pub(crate) struct ExecuteBuffer {
    /// 中身のあるゲストのメモリの番地。
    #[save(1)]
    pub(crate) memory: u32,
    /// 大きさ。
    #[save(2)]
    pub(crate) size: u32,
    /// Lock から Unlock の間か。
    #[save(3)]
    pub(crate) locked: bool,
    /// SetExecuteData の D3DEXECUTEDATA。実行すると dsStatus を書き換える。
    #[save(4)]
    pub(crate) data: [u32; 12],
}

fn buffer<'a>(ddraw: &'a Ddraw, api: &'static str, this: u32) -> Result<&'a ExecuteBuffer, End> {
    match ddraw.objects.get(&this).map(|object| &object.kind) {
        Some(Kind::ExecuteBuffer(state)) => Ok(state),
        Some(_) | None => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

fn buffer_mut<'a>(ddraw: &'a mut Ddraw, api: &'static str, this: u32) -> Result<&'a mut ExecuteBuffer, End> {
    match ddraw.objects.get_mut(&this).map(|object| &mut object.kind) {
        Some(Kind::ExecuteBuffer(state)) => Ok(state),
        Some(_) | None => Err(unsupported(api, DdrawCase::OtherDirectDrawKind)),
    }
}

/// IDirect3DDevice::CreateExecuteBuffer。大きさだけを指定した記述を受ける。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va, ComObject)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn create_execute_buffer(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc, out, outer): (ComObject, Va, Va, ComObject)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::CreateExecuteBuffer";
    any_early(ctx.dll(), API, core_of(ctx.dll(), this.0))?;
    let [length, flags, caps, size, data] = read_words(ctx, API, desc.get())?;
    if [length, flags, caps, data, outer.0] != [DESC_SIZE, BUFSIZE, 0, 0, 0] || size == 0 {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    let reserved = PageLen::covering(size).ok_or(unsupported(API, DdrawCase::OtherExecuteBuffer))?;
    let memory = super::super::needs::allocate_pixels(ctx, reserved)?.get();
    let made = ExecuteBuffer { memory, size, locked: false, data: [0; 12] };
    let at = new_object(ctx, &IDIRECT3DEXECUTEBUFFER, Kind::ExecuteBuffer(Box::new(made)))?;
    write_out(ctx, API, out.get(), &at.to_le_bytes())?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DExecuteBuffer::Lock。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn lock_execute_buffer(ctx: &mut Ctx<'_, '_, Ddraw>, (this, desc): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DExecuteBuffer::Lock";
    let state = buffer(ctx.dll(), API, this.0)?;
    let (memory, size, locked) = (state.memory, state.size, state.locked);
    if locked {
        return Ok(Reply::Return(D3DERR_EXECUTE_LOCKED));
    }
    if read_word(ctx, API, desc.get())? != DESC_SIZE {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    write_words(ctx, API, desc.get().wrapping_add(4), &[LPDATA, 0, size, memory])?;
    buffer_mut(ctx.dll_mut(), API, this.0)?.locked = true;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DExecuteBuffer::Unlock。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn unlock_execute_buffer(ctx: &mut Ctx<'_, '_, Ddraw>, (this,): (ComObject,)) -> Result<Reply, End> {
    const API: &str = "IDirect3DExecuteBuffer::Unlock";
    let state = buffer_mut(ctx.dll_mut(), API, this.0)?;
    if !state.locked {
        return Ok(Reply::Return(D3DERR_EXECUTE_NOT_LOCKED));
    }
    state.locked = false;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DExecuteBuffer::SetExecuteData。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn set_execute_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DExecuteBuffer::SetExecuteData";
    buffer(ctx.dll(), API, this.0)?;
    let words: [u32; 12] = read_words(ctx, API, given.get())?;
    if words.first() != Some(&DATA_SIZE) {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    buffer_mut(ctx.dll_mut(), API, this.0)?.data = words;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DExecuteBuffer::GetExecuteData。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_execute_data(ctx: &mut Ctx<'_, '_, Ddraw>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DExecuteBuffer::GetExecuteData";
    let words = buffer(ctx.dll(), API, this.0)?.data;
    if read_word(ctx, API, out.get())? != DATA_SIZE {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    write_words(ctx, API, out.get(), &words)?;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice::Execute。場面の中で、装置に付けたビューポートに描く。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, ComObject, Flags)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn execute(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given, view, flags): (ComObject, ComObject, ComObject, Flags)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::Execute";
    let core = core_of(ctx.dll(), this.0);
    let state = buffer(ctx.dll(), API, given.0)?;
    let (memory, size, locked, data) = (state.memory, state.size, state.locked, state.data);
    let port = viewport(ctx.dll(), API, view.0)?;
    let (attached, window) = (port.device, port.window);
    let in_scene = any_device7(ctx.dll(), API, core)?.in_scene;
    let Some(window) = window.filter(|_| attached == Some(core) && in_scene && !locked && (flags.0 == CLIPPED || flags.0 == UNCLIPPED)) else {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    };
    let [_, vertex_offset, vertex_count, instruction_offset, instruction_length, ..] = data;
    let bytes = read_in(ctx, API, memory, size)?;
    let at = usize::clamped(instruction_offset);
    let stream = bytes.get(at..at.saturating_add(usize::clamped(instruction_length)));
    let source = bytes.get(usize::clamped(vertex_offset)..);
    let count = u16::try_from(vertex_count);
    let (Some(stream), Some(source), Ok(count)) = (stream, source, count) else { return Err(unsupported(API, DdrawCase::OtherExecuteBuffer)) };
    let done = run(stream, source, count).map_err(|_refusal| unsupported(API, DdrawCase::OtherExecuteBuffer))?;
    let [x, y, width, height] = window.area;
    // ビューポートの外に作った頂点の範囲は、実機の答えを測っていない。
    let inside = |at: &[u32; 2]| {
        let [px, py] = at.map(f32::from_bits);
        px >= small_f32(x) && py >= small_f32(y) && px <= small_f32(x.saturating_add(width)) && py <= small_f32(y.saturating_add(height))
    };
    if !done.made.iter().all(inside) {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    for step in done.steps {
        let answer = match step {
            Step::State(index, value) => set_render_state_early(ctx, (ComObject(core), ValueType(index), Number(value)))?,
            Step::Draw { kind, bytes } => {
                if ready_with(ctx.dll_mut(), API, core, view.0, TLVERTEX, UNTRACKED)?.is_some() {
                    return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
                }
                let count = u32::clamped(bytes.len() / sake_ddraw_core::execute::VERTEX);
                draw_bytes(ctx, API, core, (kind, TLVERTEX, count), (&bytes, &[]))?
            }
        };
        if !matches!(answer, Reply::Return(DD_OK)) {
            return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
        }
    }
    let executed = &mut any_early_mut(ctx.dll_mut(), API, core)?.executed;
    executed.add(&done.made);
    let after = executed.rect([x, y, width, height]);
    let state = buffer_mut(ctx.dll_mut(), API, given.0)?;
    let [.., flag_word, status, left, top, right, bottom] = &mut state.data;
    *flag_word = 0;
    *status = AFTER_STATUS;
    [*left, *top, *right, *bottom] = after;
    Ok(Reply::Return(DD_OK))
}
