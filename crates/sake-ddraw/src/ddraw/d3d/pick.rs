//! IDirect3DDevice の Pick と GetPickRecords。計算は [`sake_ddraw_core::pick`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Flags, Number, ValueType};
use sake::win::ctx::Ctx;
use sake_ddraw_core::execute::{Data, Parts, Step, run};
use sake_ddraw_core::pick::{At, answer, hits};
use sake_ddraw_core::tracking::holds;

use super::early::{any_early, any_early_mut, set_render_state_early};
use super::execute::buffer;
use super::view::viewport;
use crate::ddraw::Ddraw;
use crate::ddraw::api::{DD_OK, read_in, read_word, read_words, write_out, write_words};
use crate::ddraw::cases::DdrawCase;
use crate::ddraw::refs::core_of;

/// 三角形の列の D3DPRIMITIVETYPE。
const TRIANGLES: u32 = 4;

/// IDirect3DDevice::Pick。実行バッファの命令を辿り (状態は装置に残り、頂点は装置の範囲に入る)、矩形の左上の画素を覆う三角形を覚える。
/// 場面の外でも呼べて、描かず、実行バッファの dsStatus は書き換えない (実機: guest/d3d1pick.golden)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, ComObject, ComObject, Flags, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn pick(ctx: &mut Ctx<'_, '_, Ddraw>, (this, given, view, flags, rect): (ComObject, ComObject, ComObject, Flags, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::Pick";
    let core = core_of(ctx.dll(), this.0);
    let state = buffer(ctx.dll(), API, given.0)?;
    let (memory, size, locked, data) = (state.memory, state.size, state.locked, state.data);
    let port = viewport(ctx.dll(), API, view.0)?;
    let (attached, window) = (port.device, port.window);
    let Some(window) = window.filter(|_| attached == Some(core) && !locked && flags.0 == 0) else {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    };
    let [column, row, ..]: [u32; 4] = read_words(ctx, API, rect.get())?;
    let [_, vertex_offset, vertices, instruction_offset, instruction_length, ..] = data;
    let bytes = read_in(ctx, API, memory, size)?;
    let Some(Parts { stream, source, count }) = (Data { vertex_offset, vertex_count: vertices, instruction_offset, instruction_length }).parts(&bytes) else { return Err(unsupported(API, DdrawCase::OtherExecuteBuffer)) };
    let done = run(stream, source, count).map_err(|_refusal| unsupported(API, DdrawCase::OtherExecuteBuffer))?;
    if !holds(window.area, &done.made) {
        return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
    }
    let at = At { column: column.cast_signed(), row: row.cast_signed() };
    let mut found = Vec::new();
    for step in done.steps {
        match step {
            Step::State(index, value) => {
                if !matches!(set_render_state_early(ctx, (ComObject(core), ValueType(index), Number(value)))?, Reply::Return(DD_OK)) {
                    return Err(unsupported(API, DdrawCase::OtherExecuteBuffer));
                }
            }
            Step::Draw { kind: TRIANGLES, offset, bytes } => {
                found.extend(hits(&bytes, offset, at).map_err(|_uneven| unsupported(API, DdrawCase::OtherExecuteBuffer))?);
            }
            Step::Draw { .. } => {}
        }
    }
    let early = any_early_mut(ctx.dll_mut(), API, core)?;
    early.executed.add(&done.made);
    early.picked = found;
    Ok(Reply::Return(DD_OK))
}

/// IDirect3DDevice::GetPickRecords。数を返し、呼び手の数が足りるときだけ記録を書く (実機: guest/d3d1pick.golden の given の行)。
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::ddraw) fn get_pick_records(ctx: &mut Ctx<'_, '_, Ddraw>, (this, count, records): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice::GetPickRecords";
    let core = core_of(ctx.dll(), this.0);
    let found = any_early(ctx.dll(), API, core)?.picked.clone();
    let room = read_word(ctx, API, count.get())?;
    let (total, bytes) = answer(&found, room);
    write_words(ctx, API, count.get(), &[total])?;
    if records.get() != 0 && !bytes.is_empty() {
        write_out(ctx, API, records.get(), &bytes)?;
    }
    Ok(Reply::Return(DD_OK))
}
