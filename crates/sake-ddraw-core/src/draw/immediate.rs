//! IDirect3DDevice2・3 の Begin から End までの描画。

use sake_num::{Clamped as _, low_half};
use sake_raster::fixed3d::fvf_stride;
use sake_winapi::args::{ComObject, DataLength, Flags, Number, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::arrays::read_run;
use super::early::{counted, fvf_of, ready};
use super::meshed::{Flat, gathered_bytes};
use super::{Painting, Shown};
use crate::borrow::Surfaces;
use crate::buffers::{Run, gathered};
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, E_INVALIDARG};
use crate::figures::{Asked, Reading, Topology};
use crate::held::Early;
use crate::objects::Table;
use crate::scene::Batch;
use crate::vertices::unpicked;

fn refused(case: DdrawCase) -> Halt {
    Halt::Refused(case.into())
}

/// 組を始める。End の前の二度目は、頂点を足した後でも DD_OK で始め直す (guest/d3d6pair.golden の scene、guest/d3d6guard.golden の again)。
/// 索引を足した後の二度目は測っていない。旗はどれでも受け付ける (guest/d3d6draw.golden の begin flags)。
fn start(table: &mut Table, core: u32, batch: Batch) -> Result<Answer, Halt> {
    let early = table.early_mut(core)?;
    let filled = early.batch.as_ref().and_then(|open| open.picks.as_ref()).is_some_and(|picks| !picks.is_empty());
    if filled {
        return Err(refused(DdrawCase::OtherEarlyState));
    }
    early.batch = Some(batch);
    Ok(Answer::new(DD_OK))
}

/// 開いている組に、頂点一つ分のバイト `bytes` を足す。
fn gather(early: &mut Early, bytes: &[u8]) {
    if let Some(batch) = &mut early.batch {
        batch.count = batch.count.saturating_add(1);
        batch.bytes.extend_from_slice(bytes);
    }
}

/// IDirect3DDevice2・3::Begin。
///
/// # Errors
///
/// Direct3D 6 までの装置でないか、知らない頂点の形か、測っていない二度目の組なら扱わない使い方。
pub fn begin(state: Surfaces<'_>, (this, kind, form, flags): (ComObject, ValueType, Flags, Flags)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let fvf = fvf_of(state.table, core, form.0)?;
    start(state.table, core, Batch { kind: kind.0, fvf, count: 0, bytes: Vec::new(), picks: None, flags: flags.0 })
}

/// IDirect3DDevice2・3::BeginIndexed。頂点はこの時に読み、索引を Index で集める。
///
/// # Errors
///
/// [`begin`] の訳に加え、読めない頂点なら扱わない使い方。
pub fn begin_indexed(mut state: Surfaces<'_>, (this, kind, form, vertices, count, flags): (ComObject, ValueType, Flags, Va, DataLength, Flags)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let fvf = fvf_of(state.table, core, form.0)?;
    let bytes = read_run(&mut state, vertices.get(), Run { count: count.0, stride: fvf_stride(fvf) })?;
    start(state.table, core, Batch { kind: kind.0, fvf, count: count.0, bytes, picks: Some(Vec::new()), flags: flags.0 })
}

/// IDirect3DDevice2・3::Vertex。組の外では E_INVALIDARG (guest/d3d6pair.golden の vertex)。
///
/// # Errors
///
/// Direct3D 6 までの装置でないか、索引の組か、読めない頂点なら扱わない使い方。
pub fn vertex(mut state: Surfaces<'_>, (this, given): (ComObject, Va)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let Some(batch) = &state.table.early_of(core)?.batch else { return Ok(Answer::new(E_INVALIDARG)) };
    if batch.picks.is_some() {
        return Err(refused(DdrawCase::OtherEarlyState));
    }
    let size = fvf_stride(batch.fvf);
    let bytes = state.read(given, usize::clamped(size))?;
    gather(state.table.early_mut(core)?, &bytes);
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::Index。索引は WORD。組の外では E_INVALIDARG。
///
/// # Errors
///
/// Direct3D 6 までの装置でないか、索引の組でないなら扱わない使い方。
pub fn index(state: Surfaces<'_>, (this, value): (ComObject, Number)) -> Result<Answer, Halt> {
    let core = state.table.core_of(this.0);
    let Some(batch) = &mut state.table.early_mut(core)?.batch else { return Ok(Answer::new(E_INVALIDARG)) };
    let Some(picks) = &mut batch.picks else { return Err(refused(DdrawCase::OtherEarlyState)) };
    picks.push(low_half(value.0));
    Ok(Answer::new(DD_OK))
}

/// IDirect3DDevice2・3::End。集めた頂点を DrawPrimitive と同じに描く。組の外、何も集めていない組、三角形に足りない索引の組は
/// E_INVALIDARG。旗は見ない (guest/d3d6guard.golden)。
pub struct End;

impl Painting for End {
    type Args = (ComObject, Flags);

    fn paint(state: &mut Surfaces<'_>, (this, _flags): Self::Args, shown: &mut Shown) -> Result<u32, Halt> {
        let core = state.table.core_of(this.0);
        let taken = state.table.early_mut(core)?.batch.take();
        let Some(Batch { kind, fvf, mut count, mut bytes, picks, flags: begun }) = taken else { return Ok(E_INVALIDARG) };
        let submitted = count;
        let mut unused = Vec::new();
        // 索引の点の並びは、DD_OK で何も描かない (guest/d3d6guard.golden の end points)。
        let mut silent = false;
        if let Some(picks) = picks {
            // 索引の並びは、索引の指す頂点を並べた描画と同じ。
            let Some(topology) = Topology::of(kind) else { return Err(refused(DdrawCase::OtherEarlyState)) };
            count = u32::clamped(picks.len());
            if topology == Topology::Triangles && count < 3 {
                return Ok(E_INVALIDARG);
            }
            silent = topology == Topology::Points;
            if Reading::drawn(topology, count) > count {
                return Err(refused(DdrawCase::OtherEarlyState));
            }
            let stride = usize::clamped(fvf_stride(fvf));
            let named: Vec<u8> = picks.iter().flat_map(|pick| pick.to_le_bytes()).collect();
            let whole: Vec<&[u8]> = bytes.chunks_exact(stride.max(1)).collect();
            unused = unpicked(&whole, &named).concat();
            bytes = gathered((&bytes, &picks), stride).ok_or(refused(DdrawCase::IndexBeyondVertices))?;
        }
        if count == 0 {
            return Ok(E_INVALIDARG);
        }
        if let Some(error) = ready(state.table, core, (fvf, begun))? {
            return Ok(error);
        }
        let drawn = if silent { DD_OK } else { gathered_bytes(state, core, Asked { kind, count }, Flat { fvf, bytes: &bytes, unused: &unused }, shown)? };
        counted(state.table, core, submitted, drawn)
    }
}

#[cfg(test)]
mod tests;
