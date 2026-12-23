//! oleaut32 の関数の途中の答えと、ゲストのメモリの読み書き。

use crate::end::End;
use crate::guest::{Va, host_len};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::ctx::Ctx;
use crate::win::oleaut32::Oleaut32;

/// S_OK。
pub(super) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
pub(super) const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_POINTER。
pub(super) const E_POINTER: u32 = 0x8000_4003;
/// E_UNEXPECTED (錠の数の端)。
pub(super) const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// DISP_E_TYPEMISMATCH。
pub(super) const DISP_E_TYPEMISMATCH: u32 = 0x8002_0005;
/// DISP_E_BADVARTYPE。
pub(super) const DISP_E_BADVARTYPE: u32 = 0x8002_0008;
/// DISP_E_OVERFLOW。
pub(super) const DISP_E_OVERFLOW: u32 = 0x8002_000A;
/// DISP_E_BADINDEX。
pub(super) const DISP_E_BADINDEX: u32 = 0x8002_000B;
/// DISP_E_DIVBYZERO。
pub(super) const DISP_E_DIVBYZERO: u32 = 0x8002_0012;
/// DISP_E_ARRAYISLOCKED。
pub(super) const DISP_E_ARRAYISLOCKED: u32 = 0x8002_000D;

/// 処理の途中で決まった終わり方。
pub(super) enum Stop {
    /// ゲストへの答え (失敗の HRESULT か access violation)。
    Answer(Reply),
    /// 実行の終わり。
    End(End),
}

impl From<End> for Stop {
    fn from(end: End) -> Self {
        Stop::End(end)
    }
}

/// 失敗の HRESULT `code` で終わる。
///
/// # 契約
/// - 後: `code` を返す答え
///
/// 篩型で絞らない: 値はどの値でも (返すだけ)
#[flux_rs::spec(fn(u32) -> Stop)]
pub(super) const fn failed(code: u32) -> Stop {
    Stop::Answer(Reply::Return(code))
}

/// 処理の答え `done` を API の答えにする。
///
/// # 契約
/// - 拒む: 実行の終わりなら `End`
/// - 後: 値か、途中で決まった答え
///
/// 篩型で絞らない: 値はどの値でも (返すだけ)
#[flux_rs::spec(fn(Result<u32, Stop>) -> Result<Reply, End>)]
pub(super) fn settled(done: Result<u32, Stop>) -> Result<Reply, End> {
    match done {
        Ok(value) => Ok(Reply::Return(value)),
        Err(Stop::Answer(reply)) => Ok(reply),
        Err(Stop::End(end)) => Err(end),
    }
}

/// 番地 `start` から `offset` バイト後ろ。
///
/// # 契約
/// - 後: 32 ビットで回る和
///
/// 篩型で絞らない: 番地はどの値でも (ゲストの足し算と同じに回る)
#[flux_rs::spec(fn(u32, u32) -> Va)]
pub(super) const fn after(start: u32, offset: u32) -> Va {
    Va::new(start.wrapping_add(offset))
}

/// `at` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いた @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地とバイト列はどの値でも (ゲストのメモリに書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, &[u8]) -> Result<(), Stop>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, bytes: &[u8]) -> Result<(), Stop> {
    ctx.write_or_raise(at, bytes)?.map_err(Stop::Answer)
}

/// `at` の `len` バイト。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだバイト @test(sake::guests sause::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地と長さはどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, u32) -> Result<Vec<u8>, Stop>)]
pub(super) fn bytes_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, len: u32) -> Result<Vec<u8>, Stop> {
    let call = ctx.at();
    abi::read_vec(ctx.process(), ctx.env(), at, host_len(len)).or_raise(call)?.map_err(Stop::Answer)
}

/// 番地 `at` の語。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだ値 @test(sake::guests saown::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
pub(super) fn word_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32) -> Result<u32, Stop> {
    ctx.read_or_raise::<u32>(Va::new(at))?.map_err(Stop::Answer)
}
