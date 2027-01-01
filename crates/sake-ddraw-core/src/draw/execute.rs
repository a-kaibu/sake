//! Direct3D 2 の実行 (IDirect3DDevice::Execute) と、命令を辿る Pick。
//!
//! 命令の読みは [`crate::execute`]、命令を順に実行するのは [`walk`]。

use sake_num::Clamped as _;
use sake_raster::soft3d::paint::Fill;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::early::ready_with;
use super::meshed::{Flat, TLVERTEX, gathered_bytes};
use super::render::{Drawing, render};
use super::{Painting, Shown};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::DD_OK;
use crate::execute::slots::Gathered;
use crate::execute::{Data, Parts, vertex_count};
use crate::figures::{Asked, Figures, Reading};
use crate::pick::{At, Hit, hits};
use crate::states::fill_of;

mod process;
mod walk;

use walk::{Drawn, Event, Mode, Program, Walk};

/// D3DEXECUTE_CLIPPED と D3DEXECUTE_UNCLIPPED。
const CLIPPED: u32 = 1;
const UNCLIPPED: u32 = 2;
/// 描くときに、装置のクリップの状態と範囲を書き換えない旗 (D3DDP_DONOTCLIP と DONOTUPDATEEXTENTS)。
pub(super) const UNTRACKED: u32 = 0xc;
/// 三角形の列の D3DPRIMITIVETYPE。
const TRIANGLES: u32 = 4;

fn refused() -> Halt {
    Halt::Refused(DdrawCase::OtherExecuteBuffer.into())
}

/// 実行バッファ `given` の命令と源の頂点。バッファは Unlock してあり、ビューポート `view` は装置 `core` に付いていること。
fn program(state: &mut Surfaces<'_>, core: u32, (given, view): (u32, u32)) -> Result<Program, Halt> {
    let buffer = state.table.execute_buffer(given)?;
    let (memory, size, locked, data) = (buffer.memory, buffer.size, buffer.locked, buffer.data);
    let port = state.table.viewport(view)?;
    let (attached, window) = (port.device, port.window);
    let Some(window) = window.filter(|_| attached == Some(core) && !locked) else { return Err(refused()) };
    let [_, vertex_offset, vertices, instruction_offset, instruction_length, ..] = data;
    let bytes = state.read(Va::new(memory), usize::clamped(size))?;
    let Some(Parts { stream, source, count }) = (Data { vertex_offset, vertex_count: vertices, instruction_offset, instruction_length }).parts(&bytes) else { return Err(refused()) };
    Ok(Program { stream: stream.to_vec(), source: source.to_vec(), count, view, area: window.area })
}

/// 描く命令一つを描く。
fn draw(state: &mut Surfaces<'_>, core: u32, drawn: Drawn, shown: &mut Shown) -> Result<(), Halt> {
    let Drawn { kind, gathered, partial, view, .. } = drawn;
    // 辺の旗の違う三角形の線と点は、描く辺を測った通りに選べないので受けない。
    if partial && !matches!(fill_of(&state.table.any_device7(core)?.states), Fill::Solid) {
        return Err(refused());
    }
    if ready_with(state.table, (core, view), (TLVERTEX, UNTRACKED))?.is_some() {
        return Err(refused());
    }
    let answer = match gathered {
        Gathered::Screen(bytes) => gathered_bytes(state, core, Asked { kind, count: vertex_count(&bytes) }, Flat { fvf: TLVERTEX, bytes: &bytes, unused: &[] }, shown)?,
        Gathered::Clip(vertices) => {
            let count = u32::clamped(vertices.len());
            let Some(read) = Reading::of(Asked { kind, count }, None) else { return Ok(()) };
            render(state, core, Drawing::Projected(Figures::of(read.topology, &vertices), Vec::new()), shown)?
        }
    };
    if answer != DD_OK {
        return Err(refused());
    }
    Ok(())
}

/// 描く命令のうち、点 `at` を覆う三角形。
fn covered(drawn: Drawn, at: At) -> Result<Vec<Hit>, Halt> {
    if drawn.kind != TRIANGLES {
        return Ok(Vec::new());
    }
    let Gathered::Screen(bytes) = drawn.gathered else { return Err(refused()) };
    if drawn.partial {
        return Err(refused());
    }
    hits(&bytes, drawn.offset, at).map_err(|_uneven| refused())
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
        let program = program(state, core, (given.0, view.0))?;
        let mode = Mode::Execute { clipped: flags.0 == CLIPPED };
        let area = program.area;
        let mut walk = Walk::new(core, &program, mode);
        loop {
            match walk.next(state)? {
                Event::Draw(drawn) => draw(state, core, drawn, shown)?,
                Event::Exit => break,
                // MATRIXLOAD は写した後に実行を打ち切って E_FAIL を返し (guest/d3d1xf.golden の load)、写せない TEXTURELOAD も打ち切る。
                // どちらも dsStatus は書かない。
                Event::Failed(answer) => return Ok(answer),
            }
        }
        let executed = state.table.early_of(core)?.executed;
        let [.., flag_word, status, left, top, right, bottom] = &mut state.table.execute_buffer_mut(given.0)?.data;
        *flag_word = 0;
        *status = executed.status();
        [*left, *top, *right, *bottom] = executed.rect(area);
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
    let program = program(&mut state, core, (given.0, view.0))?;
    let at = At { column: column.cast_signed(), row: row.cast_signed() };
    let mut found = Vec::new();
    let mut walk = Walk::new(core, &program, Mode::Pick);
    loop {
        match walk.next(&mut state)? {
            Event::Draw(drawn) => found.extend(covered(drawn, at)?),
            Event::Exit => break,
            Event::Failed(_) => return Err(refused()),
        }
    }
    state.table.early_mut(core)?.picked = found;
    Ok(Answer::new(DD_OK))
}
