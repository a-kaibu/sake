//! IDirect3DVertexBuffer8・IDirect3DIndexBuffer8 の状態と、Lock と形の方法。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): Lock は範囲も旗も重ねた Lock も確かめず、いつも先頭から `offset` バイト先の番地を書く。
//! Unlock はいつも D3D_OK。

use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags, Offset};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::address::Past;
use super::cases::D3d8Case;
use super::resource::Resourcing;
use super::words::write_words;
use crate::common::D3D_OK;
use crate::common::table::Table;

#[cfg(test)]
mod tests;

/// D3DFMT_VERTEXDATA。
const VERTEXDATA: u32 = 100;
/// 頂点バッファの D3DRESOURCETYPE。
pub const VERTEX_BUFFER: u32 = 6;
/// 番号のバッファの D3DRESOURCETYPE。
pub const INDEX_BUFFER: u32 = 7;

/// 頂点か番号のバッファの状態。
#[derive(Debug, Save)]
pub struct Buffer {
    /// 使い道 (D3DUSAGE_*)。
    pub usage: u32,
    /// 置き場所 (D3DPOOL)。
    pub pool: u32,
    /// バイト数。
    pub length: u32,
    /// 頂点の形 (D3DFVF_*) か、番号の形式 (D3DFORMAT)。
    pub form: u32,
    /// 中身の先頭。
    pub base: Va,
}

/// バッファの方法が種類に尋ねること。
pub trait Buffered: Sized {
    /// 頂点か番号のバッファならその状態。
    fn buffer(&self) -> Option<&Buffer>;
}

/// バッファ `this`。
///
/// # 契約
/// - 拒む: バッファでなければ止まる
/// - 後: バッファの状態 @test(tests::a_buffer_is_locked_at_the_offset)
fn buffer<K: Buffered>(objects: &Table<K>, this: ComObject) -> Result<&Buffer, Halt> {
    objects.get(&this.0).and_then(|object| object.kind.buffer()).ok_or(Halt::Refused(D3d8Case::NotDirect3dObject.into()))
}

/// IDirect3DVertexBuffer8::Lock — 番号のバッファも同じ。
///
/// # 契約
/// - 拒む: バッファでないか、書けない出力先なら止まる
/// - 後: 先頭から `offset` バイト先の番地を書いて D3D_OK @test(tests::a_buffer_is_locked_at_the_offset)
pub fn lock<K: Buffered>(state: Resourcing<'_, K>, (this, offset, _size, out, _flags): (ComObject, Offset, DataLength, Va, Flags)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let base = buffer(objects, this)?.base;
    write_words(&mut guest, out, &[Past { base: base.get(), skip: offset.0 }.wrapped()])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVertexBuffer8::Unlock — 番号のバッファも同じ。
///
/// # 契約
/// - 拒む: バッファでなければ止まる
/// - 後: D3D_OK (Lock していなくても) @test(tests::a_buffer_is_locked_at_the_offset)
pub fn unlock<K: Buffered>(state: Resourcing<'_, K>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    buffer(state.objects, this)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVertexBuffer8::GetDesc。
///
/// # 契約
/// - 拒む: バッファでないか、書けない出力先なら止まる
/// - 後: D3DVERTEXBUFFER_DESC (形式 D3DFMT_VERTEXDATA、種類 6、使い道、置き場所、バイト数、頂点の形) を書いて D3D_OK @test(tests::a_buffer_describes_itself)
pub fn vertex_desc<K: Buffered>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let buffer = buffer(objects, this)?;
    write_words(&mut guest, out, &[VERTEXDATA, VERTEX_BUFFER, buffer.usage, buffer.pool, buffer.length, buffer.form])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DIndexBuffer8::GetDesc。
///
/// # 契約
/// - 拒む: バッファでないか、書けない出力先なら止まる
/// - 後: D3DINDEXBUFFER_DESC (形式、種類 7、使い道、置き場所、バイト数) を書いて D3D_OK @test(tests::a_buffer_describes_itself)
pub fn index_desc<K: Buffered>(state: Resourcing<'_, K>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let buffer = buffer(objects, this)?;
    write_words(&mut guest, out, &[buffer.form, INDEX_BUFFER, buffer.usage, buffer.pool, buffer.length])?;
    Ok(Answer::new(D3D_OK))
}
