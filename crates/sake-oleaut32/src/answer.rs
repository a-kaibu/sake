//! oleaut32 の関数の途中の答えと、ゲストのメモリの読み書き。

pub(super) use sake_oleaut32_core::kind::{DISP_E_BADVARTYPE, DISP_E_TYPEMISMATCH};
use sake_oleaut32_core::address::Shifted;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::concluded;
use sake_oleaut32_core::safearray::Fail;
use crate::Oleaut32;

/// S_OK。
pub(super) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(super) const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
pub(super) const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// E_UNEXPECTED (錠の数の端)。
pub(super) const E_UNEXPECTED: u32 = 0x8000_FFFF;
/// DISP_E_OVERFLOW。
pub(super) const DISP_E_OVERFLOW: u32 = 0x8002_000A;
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
pub(super) const fn failed(code: u32) -> Stop {
    Stop::Answer(Reply::Return(code))
}

/// 処理の答え `done` を API の答えにする。
pub(super) fn settled(done: Result<u32, Stop>) -> Result<Reply, End> {
    match done {
        Ok(value) => Ok(Reply::Return(value)),
        Err(Stop::Answer(reply)) => Ok(reply),
        Err(Stop::End(end)) => Err(end),
    }
}

/// 番地 `start` から `offset` バイト後ろ。
pub(super) const fn after(start: u32, offset: u32) -> Va {
    Va::new(Shifted { base: start, by: offset }.address())
}

/// core の途中の終わり `result` を、API `api` の終わり方にする。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、扱わない使い方と kome の失敗なら `End`
/// - 後: 値 @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, &str, Result<T, Fail>) -> Result<T, Stop>)]
pub(super) fn lift<T>(ctx: &mut Ctx<'_, '_, Oleaut32>, api: &'static str, result: Result<T, Fail>) -> Result<T, Stop> {
    match result {
        Ok(value) => Ok(value),
        Err(Fail::Code(code)) => Err(failed(code)),
        Err(Fail::Halt(halt)) => Err(match concluded(ctx, api, Err(halt)) {
            Ok(reply) => Stop::Answer(reply),
            Err(end) => Stop::End(end),
        }),
    }
}

/// `at` へ `bytes` を書く。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 書いた @test(sake::guests sause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, &[u8]) -> Result<(), Stop>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, bytes: &[u8]) -> Result<(), Stop> {
    ctx.write_or_raise(at, bytes)?.map_err(Stop::Answer)
}

/// `at` の `len` バイト。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだバイト @test(sake::guests sause::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, Va, u32) -> Result<Vec<u8>, Stop>)]
pub(super) fn bytes_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: Va, len: u32) -> Result<Vec<u8>, Stop> {
    ctx.read_vec_or_raise(at, host_len(len))?.map_err(Stop::Answer)
}

/// 番地 `at` の語。
///
/// # 契約
/// - 拒む: 触れられなければ access violation の答え、kome の失敗なら `End`
/// - 後: 読んだ値 @test(sake::guests saown::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
#[flux_rs::spec(fn(&mut Ctx<Oleaut32>, u32) -> Result<u32, Stop>)]
pub(super) fn word_at(ctx: &mut Ctx<'_, '_, Oleaut32>, at: u32) -> Result<u32, Stop> {
    ctx.read_or_raise::<u32>(Va::new(at))?.map_err(Stop::Answer)
}
