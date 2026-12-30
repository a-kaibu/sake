//! IDirect3DVertexBuffer と IDirect3DVertexBuffer7 の、ロックと記述と最適化 (guest/d3d7vb.golden・d3d6vb.golden)。

use sake_raster::fixed3d::fvf_stride;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::Run;
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{D3DERR_VERTEXBUFFEROPTIMIZED, DD_OK, DDERR_INVALIDOBJECT, E_INVALIDARG};
use crate::device7::broken;
use crate::held::VertexBuffer7;
use crate::objects::{Kind, Table};

impl Table {
    /// 頂点バッファ `this` の状態。
    ///
    /// # Errors
    ///
    /// 頂点バッファでなければ扱わない使い方。
    pub fn vertex_buffer(&self, this: u32) -> Result<&VertexBuffer7, Halt> {
        match self.objects.get(&this).map(|object| &object.kind) {
            Some(Kind::VertexBuffer7(state)) => Ok(state),
            Some(_) => Err(Halt::Refused(DdrawCase::NotVertexBuffer7.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// [`Table::vertex_buffer`] の書き換える形。
    ///
    /// # Errors
    ///
    /// 頂点バッファでなければ扱わない使い方。
    pub fn vertex_buffer_mut(&mut self, this: u32) -> Result<&mut VertexBuffer7, Halt> {
        match self.objects.get_mut(&this).map(|object| &mut object.kind) {
            Some(Kind::VertexBuffer7(state)) => Ok(state),
            Some(_) => Err(Halt::Refused(DdrawCase::NotVertexBuffer7.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }
}

/// Lock。バッファのメモリの番地と大きさ (頂点の数×大きさ) を書く。実機は重ねてロックしても DD_OK。大きさの出力は省ける
/// (d3d6vb.golden の NULL)。Optimize の後は D3DERR_VERTEXBUFFEROPTIMIZED。
///
/// # Errors
///
/// 頂点バッファでないか、書けない出力先なら扱わない使い方。
pub fn vb_lock(mut state: Surfaces<'_>, (this, _flags, data, size): (ComObject, Flags, Va, Va)) -> Result<Answer, Halt> {
    let buffer = state.table.vertex_buffer(this.0)?;
    if buffer.optimized {
        return Ok(Answer::new(D3DERR_VERTEXBUFFEROPTIMIZED));
    }
    let memory = buffer.memory;
    let total = Run { count: buffer.numverts, stride: fvf_stride(buffer.fvf) }.bytes().ok_or(broken("頂点バッファの大きさ"))?;
    state.put_words(data, &[memory])?;
    if size.get() != 0 {
        state.put_words(size, &[total])?;
    }
    Ok(Answer::new(DD_OK))
}

/// Unlock。実機はロックしていなくても DD_OK (d3d7vb.golden の unlock-bare)。
///
/// # Errors
///
/// 頂点バッファでなければ扱わない使い方。
pub fn vb_unlock(state: Surfaces<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.table.vertex_buffer(this.0)?;
    Ok(Answer::new(DD_OK))
}

/// GetVertexBufferDesc。caps・fvf・頂点の数を書き、大きさの欄は書かない (d3d7vb.golden の getdesc と caps-size)。
///
/// # Errors
///
/// 頂点バッファでないか、書けない出力先なら扱わない使い方。
pub fn vb_get_desc(mut state: Surfaces<'_>, (this, desc): (ComObject, Va)) -> Result<Answer, Halt> {
    let buffer = state.table.vertex_buffer(this.0)?;
    let fields = [buffer.caps, buffer.fvf, buffer.numverts];
    let after = desc.checked_add(4).ok_or(broken("desc の番地"))?;
    state.put_words(after, &fields)?;
    Ok(Answer::new(DD_OK))
}

/// IDirect3DVertexBuffer7::Optimize。装置が NULL なら DDERR_INVALIDOBJECT、旗が 0 でなければ E_INVALIDARG。
///
/// # Errors
///
/// 頂点バッファか装置でなければ扱わない使い方。
pub fn optimize(state: Surfaces<'_>, (this, device, flags): (ComObject, ComObject, Flags)) -> Result<Answer, Halt> {
    state.table.vertex_buffer(this.0)?;
    if device.0 == 0 {
        return Ok(Answer::new(DDERR_INVALIDOBJECT));
    }
    state.table.device7(device.0)?;
    if flags.0 != 0 {
        return Ok(Answer::new(E_INVALIDARG));
    }
    state.table.vertex_buffer_mut(this.0)?.optimized = true;
    Ok(Answer::new(DD_OK))
}

#[cfg(test)]
mod tests;
