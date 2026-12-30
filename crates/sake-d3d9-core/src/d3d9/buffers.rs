//! IDirect3DVertexBuffer9 と IDirect3DIndexBuffer9: 作ること、形、Lock。
//!
//! 実機 (guest/d3d9init.golden・guest/d3d9own.golden): 長さ 0 は D3DERR_INVALIDCALL で NULL を書く。Lock はいつも先頭から `offset` バイト先の番地を書き、
//! 長さ 0 (終わりまで) も終わりを越える範囲も D3D_OK。Unlock は Lock していなくても D3D_OK。

use sake_core::end::Broken;
use sake_raster::fixed3d::fvf_stride;
use sake_winapi::args::{ComObject, D3dFormat, D3dPool, DataLength, Flags, Offset};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calling::{Buffered, Calling, NewChild, Wanted, device, kind, refused, write_words};
use super::cases::D3d9Case;
use super::image::{POOL_DEFAULT, POOL_MANAGED, POOL_SYSTEMMEM, USAGE_DYNAMIC};
use super::making::{Making, Outcome};
use super::object::{Buffer, Kind, Private};
use super::sizes::Array;
use crate::common::indices::width;
use crate::common::table::Table;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// D3DUSAGE_WRITEONLY。
const USAGE_WRITEONLY: u32 = 8;
/// D3DUSAGE_DYNAMIC | D3DUSAGE_WRITEONLY。
const DYNAMIC_WRITEONLY: u32 = USAGE_DYNAMIC | USAGE_WRITEONLY;
/// D3DRTYPE_VERTEXBUFFER。
const TYPE_VERTEXBUFFER: u32 = 6;
/// D3DRTYPE_INDEXBUFFER。
const TYPE_INDEXBUFFER: u32 = 7;
/// D3DFMT_VERTEXDATA。
const VERTEXDATA: u32 = 100;

pub(super) fn vertex_of(objects: &Table<Kind, Private>, this: u32) -> Result<&Buffer, Halt> {
    let Kind::VertexBuffer(buffer) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotVertexBuffer));
    };
    Ok(buffer)
}

pub(super) fn index_of(objects: &Table<Kind, Private>, this: u32) -> Result<&Buffer, Halt> {
    let Kind::IndexBuffer(buffer) = kind(objects, this)? else {
        return Err(refused(D3d9Case::NotIndexBuffer));
    };
    Ok(buffer)
}

/// 頂点かインデックスのバッファ `this` (Lock は二つで同じ) と、インデックスのバッファかどうか。
fn either(objects: &Table<Kind, Private>, this: u32) -> Result<(bool, &Buffer), Halt> {
    match kind(objects, this)? {
        Kind::VertexBuffer(buffer) => Ok((false, buffer)),
        Kind::IndexBuffer(buffer) => Ok((true, buffer)),
        Kind::Factory | Kind::Device(_) | Kind::Texture(_) | Kind::Surface(_) | Kind::Declaration(_) | Kind::Shader(_) | Kind::Validator(_) | Kind::StateBlock(_) | Kind::SwapChain(_) | Kind::Query(_) | Kind::Volume(_) => Err(refused(D3d9Case::NotBuffer)),
    }
}

/// IDirect3DDevice9::CreateVertexBuffer の判断。
pub struct VertexBuffer;

impl Making for VertexBuffer {
    type Args = (ComObject, DataLength, Flags, Flags, D3dPool, Va, Va);

    /// IDirect3DDevice9::CreateVertexBuffer。
    ///
    /// # 契約
    /// - 拒む: 装置でない、共有のハンドル、測っていない使い道か置き場所、頂点一つより短い長さ、書けない出力先なら止まる
    /// - 後: 長さ 0 なら INVALIDCALL と NULL、他は中身の全て 0 の新しい頂点バッファを作る @test(tests::a_vertex_buffer_needs_a_vertex)
    fn run(state: Calling<'_>, (this, length, usage, fvf, pool, out, shared): Self::Args) -> Result<Outcome, Halt> {
        let Calling { objects, mut guest } = state;
        device(objects, this.0)?;
        if shared.get() != 0 {
            return Err(refused(D3d9Case::SharedHandle));
        }
        if length.0 == 0 {
            write_words(&mut guest, out, &[0])?;
            return Ok(Outcome::Answer(INVALIDCALL));
        }
        if !matches!(usage.0, 0 | USAGE_WRITEONLY) || !matches!(pool.0, POOL_DEFAULT | POOL_MANAGED) {
            return Err(refused(D3d9Case::BufferUsage));
        }
        if length.0 < fvf_stride(fvf.0) {
            return Err(refused(D3d9Case::VertexSize));
        }
        let kind = Wanted::Vertices(Buffered { length: length.0, usage: usage.0, form: fvf.0, pool: pool.0 });
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateVertexBuffer", device: this.0, kind }, out))
    }
}

/// IDirect3DDevice9::CreateIndexBuffer の判断。
pub struct IndexBuffer;

impl Making for IndexBuffer {
    type Args = (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va, Va);

    /// IDirect3DDevice9::CreateIndexBuffer。
    ///
    /// # 契約
    /// - 拒む: 装置でない、共有のハンドル、測っていない使い道か置き場所なら止まる
    /// - 後: 長さ 0・インデックスでない形式・MANAGED の動的なバッファは `out` に NULL を書いて INVALIDCALL、他は `length` バイトのインデックスのバッファを作る @test(tests::an_index_buffer_needs_an_index_format)
    fn run(state: Calling<'_>, (this, length, usage, format, pool, out, shared): Self::Args) -> Result<Outcome, Halt> {
        let Calling { objects, mut guest } = state;
        device(objects, this.0)?;
        if shared.get() != 0 {
            return Err(refused(D3d9Case::SharedHandle));
        }
        if length.0 == 0 || width(format.0).is_none() || (usage.0, pool.0) == (USAGE_DYNAMIC, POOL_MANAGED) {
            write_words(&mut guest, out, &[0])?;
            return Ok(Outcome::Answer(INVALIDCALL));
        }
        if !matches!((usage.0, pool.0), (0, POOL_DEFAULT | POOL_MANAGED | POOL_SYSTEMMEM) | (USAGE_WRITEONLY | DYNAMIC_WRITEONLY, POOL_DEFAULT)) {
            return Err(refused(D3d9Case::BufferUsage));
        }
        let kind = Wanted::Indices(Buffered { length: length.0, usage: usage.0, form: format.0, pool: pool.0 });
        Ok(Outcome::Make(NewChild { api: "IDirect3DDevice9::CreateIndexBuffer", device: this.0, kind }, out))
    }
}

/// IDirect3DVertexBuffer9::GetType と IDirect3DIndexBuffer9::GetType — D3DRTYPE_VERTEXBUFFER か D3DRTYPE_INDEXBUFFER。
///
/// # 契約
/// - 拒む: 頂点かインデックスのバッファでなければ止まる
/// - 後: 頂点バッファなら 6、インデックスのバッファなら 7 @test(tests::a_buffer_says_what_it_is)
pub fn buffer_type(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let (indices, _) = either(state.objects, this.0)?;
    Ok(Answer::new(if indices { TYPE_INDEXBUFFER } else { TYPE_VERTEXBUFFER }))
}

/// IDirect3DIndexBuffer9::GetDesc。
///
/// # 契約
/// - 拒む: インデックスのバッファでないか、書けない出力先なら止まる
/// - 後: 形式、D3DRTYPE_INDEXBUFFER、使い道、置き場所、長さを書いて D3D_OK @test(tests::a_buffer_says_what_it_is)
pub fn index_buffer_desc(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let buffer = index_of(objects, this.0)?;
    let desc = [buffer.form, TYPE_INDEXBUFFER, buffer.usage, buffer.pool, buffer.length];
    write_words(&mut guest, out, &desc)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVertexBuffer9::GetDesc。
///
/// # 契約
/// - 拒む: 頂点バッファでないか、書けない出力先なら止まる
/// - 後: `out` に D3DVERTEXBUFFER_DESC (D3DFMT_VERTEXDATA、種類、使い道、置き場所、長さ、FVF) @test(tests::a_buffer_says_what_it_is)
pub fn buffer_desc(state: Calling<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let buffer = vertex_of(objects, this.0)?;
    let desc = [VERTEXDATA, TYPE_VERTEXBUFFER, buffer.usage, buffer.pool, buffer.length, buffer.form];
    write_words(&mut guest, out, &desc)?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVertexBuffer9::Lock と IDirect3DIndexBuffer9::Lock。
///
/// # 契約
/// - 拒む: 頂点かインデックスのバッファでない、測っていない旗、32 ビットに収まらない番地、書けない出力先なら止まる
/// - 後: `out` に先頭から `offset` バイト先の番地 @test(tests::a_buffer_lock_hands_out_the_offset)
pub fn lock_buffer(state: Calling<'_>, (this, offset, _size, out, flags): (ComObject, Offset, DataLength, Va, Flags)) -> Result<Answer, Halt> {
    let Calling { objects, mut guest } = state;
    let base = either(objects, this.0)?.1.base;
    if flags.0 != 0 {
        return Err(refused(D3d9Case::LockFlags));
    }
    let bits = Array { base: base.get(), stride: 1 }.at(offset.0).ok_or(Halt::Broken(Broken::State("Lock したバッファの番地")))?;
    write_words(&mut guest, out, &[bits])?;
    Ok(Answer::new(D3D_OK))
}

/// IDirect3DVertexBuffer9::Unlock と IDirect3DIndexBuffer9::Unlock。
///
/// # 契約
/// - 拒む: 頂点かインデックスのバッファでなければ止まる
/// - 後: D3D_OK @test(tests::a_buffer_lock_hands_out_the_offset)
pub fn unlock_buffer(state: Calling<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    either(state.objects, this.0)?;
    Ok(Answer::new(D3D_OK))
}
