//! シェーダーの入れ物 (DXBC) をゲストのメモリから読むときの、d3dcompiler_47.dll の確かめ方。
//!
//! 入れ物は 8 語の頭 (印・検査和 4 語・版 1・全体の大きさ・区画の数)、区画の位置の表、位置の表の直後から隙間なく並ぶ区画
//! (印・中身の大きさ・中身) からなる。Windows は番地の計算を 32 ビットのまま行い、最後の区画の終わりが全体の大きさを 1 だけ
//! 超えるのと、大きさがあふれて区画の頭の中に戻るのを断らない (guest/d3dbox.golden)。検査和は構造の後で確かめる。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest as _};
use crate::win::api::unsupported;
use crate::win::cases::D3dcompilerCase;
use crate::win::ctx::Ctx;
use crate::win::dxbc::intact;

use super::D3dcompiler;
use super::api::{E_FAIL, INVALID_CALL};
use super::body::Body;
use super::part::Tag;

/// 頭のバイト数。
const HEAD: u32 = 32;

/// 入れ物の中の区画。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Chunk {
    /// 印。
    pub(super) tag: Tag,
    /// 中身の始まり (入れ物の先頭から)。
    body: u32,
    /// 中身のバイト数。
    size: u32,
}

/// 確かめた入れ物。
#[derive(Debug)]
pub(super) struct Container {
    /// ゲストのメモリの中の先頭。
    data: Va,
    /// 全体のバイト数。
    total: u32,
    /// 位置の表の順の区画。
    pub(super) chunks: Vec<Chunk>,
    /// 全体のバイト列。
    pub(super) bytes: Vec<u8>,
}

/// 頭の 8 語 `head` を持つ、`size` バイトと言われた入れ物の区画の数と、位置の表の終わり (32 ビットの計算のまま)。
///
/// # 契約
/// - 拒む: 印が DXBC でない、版が 1 でない、全体の大きさが `size` と違う、位置の表が入れ物に収まらなければ `None`
/// - 後: 区画の数と、最初の区画があるはずの位置 @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_heads)
///
/// 篩型で絞らない: 頭の語はどの値でも (壊れた入れ物を拒むのが仕事)
#[flux_rs::spec(fn(&[u32; _], u32) -> Option<(u32, u32)>)]
pub(super) const fn head(head: &[u32; 8], size: u32) -> Option<(u32, u32)> {
    let &[magic, _, _, _, _, version, total, count] = head;
    let first = HEAD.wrapping_add(count.wrapping_mul(4));
    if magic == u32::from_le_bytes(*b"DXBC") && version == 1 && total == size && first <= total { Some((count, first)) } else { None }
}

/// 位置 `at` の区画の頭 (8 バイト) が `total` バイトの入れ物に収まるか。
///
/// # 契約
/// - 後: 頭の終わりが全体の大きさを超えないときだけ真 @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_chunk_ends)
///
/// 篩型で絞らない: 位置はどの値でも (外を拒むのが仕事)
#[flux_rs::spec(fn(u32, u32) -> bool)]
pub(super) const fn head_fits(at: u32, total: u32) -> bool {
    match at.checked_add(8) {
        Some(end) => end <= total,
        None => false,
    }
}

/// 位置 `at` の、中身が `size` バイトの区画の終わり (次の区画の位置)。
///
/// # 契約
/// - 拒む: 32 ビットで足した終わりが区画の先頭より前か、全体の大きさ `total` を 2 バイト以上超えれば `None`
/// - 後: 32 ビットで足した終わり @test(sake::guests d3dbox::the_default_host_matches_windows) @kani(d3dcompiler_chunk_ends)
///
/// 篩型で絞らない: 大きさはどの値でも (外を拒むのが仕事)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
pub(super) const fn chunk_end(at: u32, size: u32, total: u32) -> Option<u32> {
    let end = at.wrapping_add(8).wrapping_add(size);
    if end >= at && end.saturating_sub(1) <= total { Some(end) } else { None }
}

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
        let place = data.wrapping_add(HEAD).wrapping_add(entry.wrapping_mul(4));
        let at = match ctx.read_or_raise::<u32>(place)? {
            Ok(at) => at,
            Err(reply) => return Ok(Err(reply)),
        };
        if !head_fits(at, size) {
            return Ok(Err(BROKEN));
        }
        let [tag, length] = match ctx.read_or_raise::<[u32; 2]>(data.wrapping_add(at))? {
            Ok(words) => words,
            Err(reply) => return Ok(Err(reply)),
        };
        let end = if at == next { chunk_end(at, length, size) } else { None };
        let Some(end) = end else { return Ok(Err(BROKEN)) };
        chunks.push(Chunk { tag: tag.to_le_bytes(), body: at.wrapping_add(8), size: length });
        next = end;
    }
    let bytes = match abi::read_vec(ctx.process(), ctx.env(), data, host_len(size)).or_raise(ctx.at())? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    if !intact(&bytes) {
        return Ok(Err(Reply::Return(E_FAIL)));
    }
    Ok(Ok(Container { data, total: size, chunks, bytes }))
}

impl Container {
    /// 印が `wanted` のどれかの区画。前の印ほど優先し、同じ印は位置の表の順で最初のもの。
    ///
    /// # 契約
    /// - 拒む: どの印の区画も無ければ `None`
    /// - 後: 優先の高い印の、最初の区画 @test(sake::guests d3dparts::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 印はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &[[u8; _]]) -> Option<Chunk>)]
    pub(super) fn find(&self, wanted: &[Tag]) -> Option<Chunk> {
        wanted.iter().find_map(|tag| self.chunks.iter().find(|chunk| chunk.tag == *tag)).copied()
    }

    /// 区画 `chunk` の中身のうち、入れ物に収まる所。
    ///
    /// # 契約
    /// - 後: 入れ物の終わりで切った中身 @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 区画は確かめた入れ物のもの (はみ出す所は切る)
    #[flux_rs::spec(fn(&Self, Chunk) -> Body)]
    pub(super) fn body(&self, chunk: Chunk) -> Body<'_> {
        let rest = self.bytes.get(host_len(chunk.body)..).unwrap_or_default();
        Body::new(rest.get(..host_len(chunk.size)).unwrap_or(rest), chunk.body)
    }

    /// 区画 `chunk` の中身の先頭から、入れ物の終わりまで。
    ///
    /// # 契約
    /// - 後: 後ろの区画も含む残り @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 区画は確かめた入れ物のもの (はみ出す所は切る)
    #[flux_rs::spec(fn(&Self, Chunk) -> Body)]
    pub(super) fn onward(&self, chunk: Chunk) -> Body<'_> {
        Body::new(self.bytes.get(host_len(chunk.body)..).unwrap_or_default(), chunk.body)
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
    #[flux_rs::spec(fn(&Self, &mut Ctx<D3dcompiler>, &str, Chunk) -> Result<Result<Vec<u8>, Reply>, End>)]
    pub(super) fn content(&self, ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, chunk: Chunk) -> Result<Result<Vec<u8>, Reply>, End> {
        if chunk.size > self.total {
            return Err(unsupported(api, D3dcompilerCase::WrappedChunk));
        }
        abi::read_vec(ctx.process(), ctx.env(), self.data.wrapping_add(chunk.body), host_len(chunk.size)).or_raise(ctx.at())
    }
}
