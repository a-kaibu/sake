//! PROCESSVERTICES: 源の頂点を写すか、変換して (光を当てて) 置き場に作る。

use sake_num::Clamped as _;
use sake_raster::soft3d::clip::{ClipVertex, Screen};
use sake_winapi::step::Halt;

use super::super::early::ready_with;
use super::super::transform::transformed;
use super::walk::{Mode, Walk};
use super::{UNTRACKED, refused};
use crate::borrow::Surfaces;
use crate::execute::slots::{Gathered, Slot};
use crate::execute::{Making, Process, VERTEX};
use crate::tracking::{codes_of, holds};

/// D3DVERTEX の FVF。
const LIT_SOURCE: u32 = 0x112;
/// D3DLVERTEX の FVF (予備の語を持つ)。
const UNLIT_SOURCE: u32 = 0x1e2;

fn codes(at: &ClipVertex) -> u32 {
    codes_of([at.x, at.y, at.z, at.w])
}

/// ビューポートの外の頂点を含むか。
pub(super) fn outside(gathered: &Gathered) -> bool {
    match gathered {
        Gathered::Screen(_) => false,
        Gathered::Clip(vertices) => vertices.iter().any(|at| codes(at) != 0),
    }
}

/// 記録一つの頂点を作る。
pub(super) fn process(state: &mut Surfaces<'_>, walk: &mut Walk<'_>, Process { making, start, dest, count }: Process) -> Result<(), Halt> {
    let program = walk.program;
    let from = usize::from(start).saturating_mul(VERTEX);
    let length = usize::clamped(count).checked_mul(VERTEX).ok_or_else(refused)?;
    let bytes = program.source.get(from..from.saturating_add(length)).ok_or_else(refused)?;
    let fvf = match making {
        Making::Copy => return copy(state, walk, dest, bytes),
        Making::Transform => UNLIT_SOURCE,
        Making::TransformLight => LIT_SOURCE,
    };
    if walk.mode == Mode::Pick {
        return Err(refused());
    }
    let core = walk.core;
    let early = state.table.early_of(core)?;
    let mut bound = Vec::new();
    for (kind, handle) in (1usize..).zip(early.bound) {
        if handle != 0 {
            bound.push((kind, early.matrices.get(handle).map_err(|_refusal| refused())?));
        }
    }
    let device = state.table.any_device7_mut(core)?;
    for (kind, matrix) in bound {
        *device.transforms.get_mut(kind).ok_or_else(refused)? = matrix;
    }
    if ready_with(state.table, (core, program.view), (fvf, UNTRACKED))?.is_some() {
        return Err(refused());
    }
    let device = state.table.device7(core)?;
    let lighting = device.states.get(137) != Some(&0);
    let screen = Screen::early(&device.viewport);
    let vertices = transformed(state.table, core, bytes, (fvf, lighting))?;
    let clipped = walk.mode == (Mode::Execute { clipped: true });
    let mut outer = Vec::new();
    let mut inside = Vec::new();
    for at in &vertices {
        let codes = codes(at);
        outer.push(if clipped { codes } else { 0 });
        // 範囲は、切り取る実行では中の頂点だけ、切り取らない実行では全ての頂点を囲む (guest/d3d1xf.golden の part left)。
        if (codes == 0 || !clipped) && at.w != 0.0 {
            inside.push(screen.placed([at.x, at.y], 1.0 / at.w).map(f32::to_bits));
        }
    }
    let executed = &mut state.table.early_mut(core)?.executed;
    executed.note(&outer);
    executed.transformed(&inside);
    let made: Vec<Slot> = vertices.into_iter().map(Slot::Clip).collect();
    walk.slots.put(dest, &made).map_err(|_refusal| refused())
}

/// 源の D3DTLVERTEX をそのまま写す。
fn copy(state: &mut Surfaces<'_>, walk: &mut Walk<'_>, dest: u16, bytes: &[u8]) -> Result<(), Halt> {
    let (vertices, _) = bytes.as_chunks::<VERTEX>();
    let mut places = Vec::new();
    for vertex in vertices {
        let (words, _) = vertex.as_chunks::<4>();
        let [x, y, ..] = words else { return Err(refused()) };
        places.push([u32::from_le_bytes(*x), u32::from_le_bytes(*y)]);
    }
    // ビューポートの外に写した頂点の範囲は、実機の答えを測っていない。
    if !holds(walk.program.area, &places) {
        return Err(refused());
    }
    state.table.early_mut(walk.core)?.executed.add(&places);
    let made: Vec<Slot> = vertices.iter().map(|vertex| Slot::Screen(*vertex)).collect();
    walk.slots.put(dest, &made).map_err(|_refusal| refused())
}
