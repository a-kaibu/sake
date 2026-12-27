//! シェーダーの入れ物 (DXBC) をゲストのメモリから読むときの、d3dcompiler_47.dll の確かめ方。
//!
//! 入れ物は 8 語の頭 (印・検査和 4 語・版 1・全体の大きさ・区画の数)、区画の位置の表、位置の表の直後から隙間なく並ぶ区画
//! (印・中身の大きさ・中身) からなる。Windows は番地の計算を 32 ビットのまま行い、最後の区画の終わりが全体の大きさを 1 だけ
//! 超えるのと、大きさがあふれて区画の頭の中に戻るのを断らない (guest/d3dbox.golden)。検査和は構造の後で確かめる。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use crate::d3dcompiler::cases::D3dcompilerCase;
use sake::win::ctx::Ctx;
use sake_shader::dxbc::intact;

use sake_d3d12_core::compiler::{HEAD, Placed, Span, Total, chunk_end, head, head_fits};

use super::D3dcompiler;
use super::api::{E_FAIL, INVALID_CALL};
use sake_shader::container::{Chunk, Container};

/// ゲストの `size` バイトの入れ物 `data` を確かめて読む。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: 構造の壊れた入れ物と NULL は D3DERR_INVALIDCALL、検査和の違う入れ物は E_FAIL の答え、読めなければ access violation、正しければ区画の並び。頭・位置・区画の頭・検査和の順に、要る所だけを読む @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, u32) -> Result<Result<Container, Reply>, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, D3dcompiler>, data: Va, size: u32) -> Result<Result<Container, Reply>, End> {
    const BROKEN: Reply = Reply::Return(INVALID_CALL);
    if data.get() == 0 || size < HEAD {
        return Ok(Err(BROKEN));
    }
    let words = match ctx.read_or_raise::<[u32; 8]>(data)? {
        Ok(words) => words,
        Err(reply) => return Ok(Err(reply)),
    };
    let Some((count, mut next)) = head(&words, size) else { return Ok(Err(BROKEN)) };
    let mut chunks = Vec::new();
    for entry in 0..count {
        let place = Va::new(Placed { data: data.get() }.entry(entry));
        let at = match ctx.read_or_raise::<u32>(place)? {
            Ok(at) => at,
            Err(reply) => return Ok(Err(reply)),
        };
        if !head_fits(at, Total(size)) {
            return Ok(Err(BROKEN));
        }
        let [tag, length] = match ctx.read_or_raise::<[u32; 2]>(Va::new(Placed { data: data.get() }.at(at)))? {
            Ok(words) => words,
            Err(reply) => return Ok(Err(reply)),
        };
        let end = if at == next { chunk_end(Span { at, size: length }, Total(size)) } else { None };
        let Some(end) = end else { return Ok(Err(BROKEN)) };
        chunks.push(Chunk { tag: tag.to_le_bytes(), body: at.wrapping_add(8), size: length });
        next = end;
    }
    let bytes = match ctx.read_vec_or_raise(data, host_len(size))? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    if !intact(&bytes) {
        return Ok(Err(Reply::Return(E_FAIL)));
    }
    Ok(Ok(Container { data, total: size, chunks, bytes }))
}

/// 区画 `chunk` の中身を、ゲストのメモリから読む。
///
/// # 契約
/// - 拒む: 大きさのあふれる区画なら [`D3dcompilerCase::WrappedChunk`] の `End`
/// - 後: 中身のバイト列。読めなければ (入れ物を 1 バイト超える中身がページの外にあるとき) access violation の答え @test(sake::guests d3dbox::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 区画は確かめた入れ物のもの (大きさのあふれるものだけを拒む)
#[flux_rs::spec(fn(&Container, &mut Ctx<D3dcompiler>, &str, Chunk) -> Result<Result<Vec<u8>, Reply>, End>)]
pub(super) fn content(container: &Container, ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, chunk: Chunk) -> Result<Result<Vec<u8>, Reply>, End> {
    if chunk.size > container.total {
        return Err(unsupported(api, D3dcompilerCase::WrappedChunk));
    }
    ctx.read_vec_or_raise(Va::new(Placed { data: container.data.get() }.at(chunk.body)), host_len(chunk.size))
}
