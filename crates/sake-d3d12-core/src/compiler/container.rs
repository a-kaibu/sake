//! シェーダーの入れ物 (DXBC) をゲストのメモリから読むときの、d3dcompiler_47.dll の確かめ方。
//!
//! 入れ物は 8 語の頭 (印・検査和 4 語・版 1・全体の大きさ・区画の数)、区画の位置の表、位置の表の直後から隙間なく並ぶ区画
//! (印・中身の大きさ・中身) からなる。Windows は番地の計算を 32 ビットのまま行い、最後の区画の終わりが全体の大きさを 1 だけ
//! 超えるのと、大きさがあふれて区画の頭の中に戻るのを断らない (guest/d3dbox.golden)。検査和は構造の後で確かめる。

use sake_num::host_len;
use sake_shader::container::{Chunk, Container};
use sake_shader::dxbc::intact;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::cases::D3dcompilerCase;
use super::{HEAD, INVALID_CALL, Placed, Span, Total, chunk_end, head, head_fits};

#[cfg(test)]
mod tests;

/// E_FAIL。
pub(crate) const E_FAIL: u32 = 0x8000_4005;

/// ゲストの `size` バイトの入れ物 `data` を確かめて読む。内側の失敗は、答える HRESULT。
///
/// # 契約
/// - 後: 構造の壊れた入れ物と NULL は D3DERR_INVALIDCALL、検査和の違う入れ物は E_FAIL、正しければ区画の並び。頭・位置・区画の頭・検査和の順に、要る所だけを読む @test(a_broken_head_is_refused_without_reading_further) @test(sake::guests d3dbox::the_default_host_matches_windows)
///
/// # Errors
/// 読む所を読めない (呼んだ位置の access violation になる)。
pub fn open(guest: &mut Guest<'_>, data: Va, size: u32) -> Result<Result<Container, u32>, Halt> {
    if data.get() == 0 || size < HEAD {
        return Ok(Err(INVALID_CALL));
    }
    let Some((count, mut next)) = head(&guest.words::<8>(data)?, size) else { return Ok(Err(INVALID_CALL)) };
    let mut chunks = Vec::new();
    for entry in 0..count {
        let [at] = guest.words(Va::new(Placed { data: data.get() }.entry(entry)))?;
        if !head_fits(at, Total(size)) {
            return Ok(Err(INVALID_CALL));
        }
        let [tag, length] = guest.words(Va::new(Placed { data: data.get() }.at(at)))?;
        let end = if at == next { chunk_end(Span { at, size: length }, Total(size)) } else { None };
        let Some(end) = end else { return Ok(Err(INVALID_CALL)) };
        chunks.push(Chunk { tag: tag.to_le_bytes(), body: at.wrapping_add(8), size: length });
        next = end;
    }
    let bytes = guest.read_vec(data, host_len(size))?;
    if !intact(&bytes) {
        return Ok(Err(E_FAIL));
    }
    Ok(Ok(Container { data, total: size, chunks, bytes }))
}

/// 区画 `chunk` の中身を、ゲストのメモリから読む。
///
/// # 契約
/// - 後: 中身のバイト列 (入れ物を 1 バイト超える中身がページの外にあれば読めない) @test(sake::guests d3dbox::the_default_host_matches_windows)
///
/// # Errors
/// 大きさのあふれる区画 ([`D3dcompilerCase::WrappedChunk`])。中身を読めない。
pub fn content(container: &Container, guest: &mut Guest<'_>, chunk: Chunk) -> Result<Vec<u8>, Halt> {
    if chunk.size > container.total {
        return Err(Halt::Refused(D3dcompilerCase::WrappedChunk.into()));
    }
    guest.read_vec(Va::new(Placed { data: container.data.get() }.at(chunk.body)), host_len(chunk.size))
}
