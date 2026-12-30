//! ゲストのメモリの、語の並びの読み書き。usp10 の関数は、読めない引数と書けない出力先を測っていないので断る。

use sake::win::state;
use sake_usp10_core::places::array_len;
use super::Usp10;
use sake::end::End;
use sake::guest::Va;
use sake::win::portable::WordOut;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use crate::usp10::cases::Usp10Case;
use sake::win::ctx::Ctx;

/// `at` からの `count` 個の `N` バイトの値。
///
/// # 契約
/// - 拒む: 大きさが溢れるか、読めなければ `Unsupported` (測っていない)
/// - 後: 番地の順の値 @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32) -> Result<Vec<[u8; N]>, End>)]
fn read_values<const N: usize>(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32, count: u32) -> Result<Vec<[u8; N]>, End> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let len = array_len::<N>(count).ok_or(unsupported(api, Usp10Case::UnreadableArgs))?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), Va::new(at), len).or_unsupported(api, Usp10Case::UnreadableArgs)?;
    Ok(bytes.as_chunks::<N>().0.to_vec())
}

/// `at` からの `count` バイト。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: 番地の順のバイト @test(sake::guests uspstr::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32) -> Result<Vec<u8>, End>)]
pub(super) fn read_text_bytes(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32, count: u32) -> Result<Vec<u8>, End> {
    Ok(read_values::<1>(ctx, api, at, count)?.concat())
}

/// `at` からの `count` 個の 16 ビットの語。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: 番地の順の語 @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32) -> Result<Vec<u16>, End>)]
pub(super) fn read_units(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32, count: u32) -> Result<Vec<u16>, End> {
    Ok(read_values::<2>(ctx, api, at, count)?.into_iter().map(u16::from_le_bytes).collect())
}

/// `at` の 16 ビットの値。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: その番地の値 @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32) -> Result<u16, End>)]
pub(super) fn read_unit(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32) -> Result<u16, End> {
    let units = read_units(ctx, api, at, 1)?;
    Ok(*units.first().ok_or(state("読んだ 16 ビットの値"))?)
}

/// `at` からの `count` 個の、符号の付いた 32 ビットの値。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: 番地の順の値 @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, u32) -> Result<Vec<i32>, End>)]
pub(super) fn read_steps(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32, count: u32) -> Result<Vec<i32>, End> {
    Ok(read_values::<4>(ctx, api, at, count)?.into_iter().map(i32::from_le_bytes).collect())
}

/// `at` の 32 ビットの語。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported` (測っていない)
/// - 後: `at` の一語 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32) -> Result<u32, End>)]
pub(super) fn read_word(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, at: u32) -> Result<u32, End> {
    abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(at)).or_unsupported(api, Usp10Case::UnreadableArgs)
}

/// 番地の幅の値の置き場 `slot` の値 (SCRIPT_CACHE と SCRIPT_STRING_ANALYSIS。sake の渡す値は 32 ビットに収まる)。
///
/// # 契約
/// - 拒む: 読めないか、32 ビットに収まらない値なら `Unsupported`
/// - 後: `slot` の値 @test(sake::guests x64uniscribe::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, WordOut) -> Result<u32, End>)]
pub(super) fn read_slot(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, slot: WordOut) -> Result<u32, End> {
    let at = slot.at().get();
    if slot.is_narrow() {
        return read_word(ctx, api, at);
    }
    let value = read_values::<8>(ctx, api, at, 1)?.first().copied().map(u64::from_le_bytes).ok_or(state("読んだ番地の幅の値"))?;
    u32::try_from(value).map_err(|_| unsupported(api, Usp10Case::UnreadableArgs))
}

/// 番地の幅の値の置き場 `slot` へ `value` を書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `slot` の値が `value` @test(sake::guests x64uniscribe::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, WordOut, u32) -> Result<(), End>)]
pub(super) fn write_slot(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, slot: WordOut, value: u32) -> Result<(), End> {
    store_bytes(ctx, api, slot.at().get(), &slot.encoded(value))
}

/// `bytes` を `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported` (測っていない)
/// - 後: `out` からのバイトが `bytes`。空なら何もしない @test(sake::guests uspitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, &[u8]) -> Result<(), End>)]
pub(super) fn store_bytes(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, out: u32, bytes: &[u8]) -> Result<(), End> {
    if bytes.is_empty() {
        return Ok(());
    }
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(out), bytes).or_unsupported(api, Usp10Case::UnwritableOut)
}

/// 16 ビットの語の並びを `out` へ書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `out` からの語が `words` @test(sake::guests uspitem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, &[u16]) -> Result<(), End>)]
pub(super) fn write_units(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, out: u32, words: &[u16]) -> Result<(), End> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    store_bytes(ctx, api, out, &bytes)
}

/// 32 ビットの語の並びを `out` へ書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `out` からの語が `words` @test(sake::guests dxfont::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, &[u32]) -> Result<(), End>)]
pub(super) fn write_words(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, out: u32, words: &[u32]) -> Result<(), End> {
    store_bytes(ctx, api, out, &sake::guest::le_bytes(words))
}

/// 符号の付いた 32 ビットの値の並びを `out` へ書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `out` からの値が `steps` @test(sake::guests uspmath::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Usp10>, &str, u32, &[i32]) -> Result<(), End>)]
pub(super) fn write_steps(ctx: &mut Ctx<'_, '_, Usp10>, api: &'static str, out: u32, steps: &[i32]) -> Result<(), End> {
    let words: Vec<u32> = steps.iter().map(|step| step.cast_unsigned()).collect();
    write_words(ctx, api, out, &words)
}
