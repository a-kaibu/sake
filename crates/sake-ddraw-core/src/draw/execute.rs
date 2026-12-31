//! Direct3D 2 の実行 (IDirect3DDevice::Execute) と、命令を辿る Pick。
//!
//! 命令の読みは [`crate::execute`]。

use sake_num::Clamped as _;
use sake_raster::soft3d::paint::Fill;
use sake_winapi::args::{ComObject, Flags, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::early::ready_with;
use super::meshed::{Flat, TLVERTEX, gathered_bytes};
use super::{Painting, Shown};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::device7::early::set_render_state_early;
use crate::execute::{Data, Parts, Run, Step, run, vertex_count};
use crate::figures::Asked;
use crate::pick::{At, hits};
use crate::states::fill_of;
use crate::tracking::holds;

/// 実行の後の dsStatus.dwStatus (D3DSTATUS_ZNOTVISIBLE)。
const AFTER_STATUS: u32 = 0x0100_0000;
/// D3DEXECUTE_CLIPPED と D3DEXECUTE_UNCLIPPED。
const CLIPPED: u32 = 1;
const UNCLIPPED: u32 = 2;
/// 描くときに、装置のクリップの状態と範囲を書き換えない旗 (D3DDP_DONOTCLIP と DONOTUPDATEEXTENTS)。
const UNTRACKED: u32 = 0xc;
/// 三角形の列の D3DPRIMITIVETYPE。
const TRIANGLES: u32 = 4;

fn refused() -> Halt {
    Halt::Refused(DdrawCase::OtherExecuteBuffer.into())
}

/// 装置のビューポートで読んだ実行バッファの命令。
struct Program {
    done: Run,
    /// ビューポートの範囲 (x, y, 幅, 高さ)。
    area: [u32; 4],
}

/// Execute と Pick が読む命令。実行バッファ `given` は Unlock してあり、ビューポート `view` は装置 `core` に付いていること。
fn program(state: &mut Surfaces<'_>, core: u32, (given, view): (u32, u32)) -> Result<Program, Halt> {
    let buffer = state.table.execute_buffer(given)?;
    let (memory, size, locked, data) = (buffer.memory, buffer.size, buffer.locked, buffer.data);
    let port = state.table.viewport(view)?;
    let (attached, window) = (port.device, port.window);
    let Some(window) = window.filter(|_| attached == Some(core) && !locked) else { return Err(refused()) };
    let [_, vertex_offset, vertices, instruction_offset, instruction_length, ..] = data;
    let bytes = state.read(Va::new(memory), usize::clamped(size))?;
    let Some(Parts { stream, source, count }) = (Data { vertex_offset, vertex_count: vertices, instruction_offset, instruction_length }).parts(&bytes) else { return Err(refused()) };
    let done = run(stream, source, count).map_err(|_refusal| refused())?;
    // ビューポートの外に作った頂点の範囲は、実機の答えを測っていない。
    if !holds(window.area, &done.made) {
        return Err(refused());
    }
    Ok(Program { done, area: window.area })
}

/// 装置 `core` の状態 `index` を `value` にして、IDirect3DDevice3::SetRenderState の戻り値を返す。
fn set_state(state: &mut Surfaces<'_>, core: u32, (index, value): (u32, u32)) -> Result<u32, Halt> {
    let borrowed = Surfaces { table: &mut *state.table, guest: state.guest.reborrow() };
    Ok(set_render_state_early(borrowed, (ComObject(core), ValueType(index), Number(value)))?.value)
}

/// IDirect3DDevice::Execute。場面の中で、装置に付けたビューポートに描く。
pub struct Execute;

impl Painting for Execute {
    type Args = (ComObject, ComObject, ComObject, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, given, view, flags): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        let core = state.table.core_of(this.0);
        let in_scene = state.table.any_device7(core)?.in_scene;
        if !in_scene || (flags.0 != CLIPPED && flags.0 != UNCLIPPED) {
            return Err(refused());
        }
        let Program { done, area } = program(state, core, (given.0, view.0))?;
        for step in done.steps {
            let answer = match step {
                Step::State(index, value) => set_state(state, core, (index, value))?,
                Step::Draw { kind, bytes, partial, .. } => {
                    // 辺の旗の違う三角形の線と点は、描く辺を測った通りに選べないので受けない。
                    if partial && !matches!(fill_of(&state.table.any_device7(core)?.states), Fill::Solid) {
                        return Err(refused());
                    }
                    if ready_with(state.table, (core, view.0), (TLVERTEX, UNTRACKED))?.is_some() {
                        return Err(refused());
                    }
                    let asked = Asked { kind, count: vertex_count(&bytes) };
                    gathered_bytes(state, core, asked, Flat { fvf: TLVERTEX, bytes: &bytes, unused: &[] }, shown)?
                }
            };
            if answer != DD_OK {
                return Err(refused());
            }
        }
        let executed = &mut state.table.early_mut(core)?.executed;
        executed.add(&done.made);
        let after = executed.rect(area);
        let [.., flag_word, status, left, top, right, bottom] = &mut state.table.execute_buffer_mut(given.0)?.data;
        *flag_word = 0;
        *status = AFTER_STATUS;
        [*left, *top, *right, *bottom] = after;
        Ok(DD_OK)
    }
}

/// IDirect3DDevice::Pick。実行バッファの命令を辿り (状態は装置に残り、頂点は装置の範囲に入る)、矩形の左上の画素を覆う三角形を覚える。
/// 場面の外でも呼べて、描かず、実行バッファの dsStatus は書き換えない (実機: guest/d3d1pick.golden)。
///
/// # Errors
///
/// 旗が 0 でないか、読めない矩形か、扱わない実行バッファなら扱わない使い方。
pub fn pick(mut state: Surfaces<'_>, (this, given, view, flags, rect): (ComObject, ComObject, ComObject, Flags, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    if flags.0 != 0 {
        return Err(refused());
    }
    let [column, row, ..]: [u32; 4] = state.words(rect)?;
    let Program { done, .. } = program(&mut state, core, (given.0, view.0))?;
    let at = At { column: column.cast_signed(), row: row.cast_signed() };
    let mut found = Vec::new();
    for step in done.steps {
        match step {
            Step::State(index, value) => {
                if set_state(&mut state, core, (index, value))? != DD_OK {
                    return Err(refused());
                }
            }
            Step::Draw { kind: TRIANGLES, offset, bytes, partial: false } => {
                found.extend(hits(&bytes, offset, at).map_err(|_uneven| refused())?);
            }
            Step::Draw { kind: TRIANGLES, .. } => return Err(refused()),
            Step::Draw { .. } => {}
        }
    }
    let early = state.table.early_mut(core)?;
    early.executed.add(&done.made);
    early.picked = found;
    Ok(Answer::new(DD_OK))
}
