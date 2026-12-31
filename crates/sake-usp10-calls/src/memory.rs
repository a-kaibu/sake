//! ゲストのメモリの、語の並びの読み書き。usp10 の関数は、読めない引数と書けない出力先を測っていないので断る。

use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::Halt;
use sake_winapi::step::refuse_fault;
use crate::cases::Usp10Case;
use crate::Uniscribe;
use crate::refused;
use crate::missing;
use sake_usp10_core::places::array_len;

/// `at` からの `count` 個の `N` バイトの値。
///
/// # 契約
/// - 拒む: 大きさが溢れるか、読めなければ `Refused` (測っていない)
/// - 後: 番地の順の値 @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる。ゲストの状態は変えない
fn read_values<const N: usize>(view: &mut dyn Uniscribe, at: u32, count: u32) -> Result<Vec<[u8; N]>, Halt> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let len = array_len::<N>(count).ok_or(refused(Usp10Case::UnreadableArgs))?;
    let bytes = refuse_fault(view.guest().read_vec(Va::new(at), len), Usp10Case::UnreadableArgs)?;
    Ok(bytes.as_chunks::<N>().0.to_vec())
}

/// `at` からの `count` バイト。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: 番地の順のバイト @test(sake::guests uspstr::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn read_text_bytes(view: &mut dyn Uniscribe, at: u32, count: u32) -> Result<Vec<u8>, Halt> {
    Ok(read_values::<1>(view, at, count)?.concat())
}

/// `at` からの `count` 個の 16 ビットの語。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: 番地の順の語 @test(sake::guests uspitem::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn read_units(view: &mut dyn Uniscribe, at: u32, count: u32) -> Result<Vec<u16>, Halt> {
    Ok(read_values::<2>(view, at, count)?.into_iter().map(u16::from_le_bytes).collect())
}

/// `at` の 16 ビットの値。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: その番地の値 @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn read_unit(view: &mut dyn Uniscribe, at: u32) -> Result<u16, Halt> {
    let units = read_units(view, at, 1)?;
    Ok(*units.first().ok_or(missing("読んだ 16 ビットの値"))?)
}

/// `at` からの `count` 個の、符号の付いた 32 ビットの値。
///
/// # 契約
/// - 拒む: [`read_values`] の拒むもの
/// - 後: 番地の順の値 @test(sake::guests uspmath::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn read_steps(view: &mut dyn Uniscribe, at: u32, count: u32) -> Result<Vec<i32>, Halt> {
    Ok(read_values::<4>(view, at, count)?.into_iter().map(i32::from_le_bytes).collect())
}

/// `at` の 32 ビットの語。
///
/// # 契約
/// - 拒む: 読めなければ `Refused` (測っていない)
/// - 後: `at` の一語 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn read_word(view: &mut dyn Uniscribe, at: u32) -> Result<u32, Halt> {
    refuse_fault(view.guest().read(Va::new(at)), Usp10Case::UnreadableArgs).map(u32::from_le_bytes)
}

/// 番地の幅の値の置き場 `slot` の値 (SCRIPT_CACHE と SCRIPT_STRING_ANALYSIS。sake の渡す値は 32 ビットに収まる)。
///
/// # 契約
/// - 拒む: 読めないか、32 ビットに収まらない値なら `Refused`
/// - 後: `slot` の値 @test(sake::guests x64uniscribe::the_default_host_matches_windows)
/// - 失敗: 変えうる view — 読むために借りる
pub(crate) fn read_slot(view: &mut dyn Uniscribe, slot: WordOut) -> Result<u32, Halt> {
    let at = slot.at().get();
    if slot.is_narrow() {
        return read_word(view, at);
    }
    let value = read_values::<8>(view, at, 1)?.first().copied().map(u64::from_le_bytes).ok_or(missing("読んだ番地の幅の値"))?;
    u32::try_from(value).map_err(|_| refused(Usp10Case::UnreadableArgs))
}

/// 番地の幅の値の置き場 `slot` へ `value` を書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `slot` の値が `value` @test(sake::guests x64uniscribe::the_default_host_matches_windows)
pub(crate) fn write_slot(view: &mut dyn Uniscribe, slot: WordOut, value: u32) -> Result<(), Halt> {
    store_bytes(view, slot.at().get(), &slot.encoded(value))
}

/// `bytes` を `out` へ書く。
///
/// # 契約
/// - 拒む: 書けなければ `Refused` (測っていない)
/// - 後: `out` からのバイトが `bytes`。空なら何もしない @test(sake::guests uspitem::the_default_host_matches_windows)
pub(crate) fn store_bytes(view: &mut dyn Uniscribe, out: u32, bytes: &[u8]) -> Result<(), Halt> {
    if bytes.is_empty() {
        return Ok(());
    }
    refuse_fault(view.guest().write(Va::new(out), bytes), Usp10Case::UnwritableOut)
}

/// 16 ビットの語の並びを `out` へ書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `out` からの語が `words` @test(sake::guests uspitem::the_default_host_matches_windows)
pub(crate) fn write_units(view: &mut dyn Uniscribe, out: u32, words: &[u16]) -> Result<(), Halt> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    store_bytes(view, out, &bytes)
}

/// 32 ビットの語の並びを `out` へ書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `out` からの語が `words` @test(sake::guests dxfont::the_default_host_matches_windows)
pub(crate) fn write_words(view: &mut dyn Uniscribe, out: u32, words: &[u32]) -> Result<(), Halt> {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    store_bytes(view, out, &bytes)
}

/// 符号の付いた 32 ビットの値の並びを `out` へ書く。
///
/// # 契約
/// - 拒む: [`store_bytes`] の拒むもの
/// - 後: `out` からの値が `steps` @test(sake::guests uspmath::the_default_host_matches_windows)
pub(crate) fn write_steps(view: &mut dyn Uniscribe, out: u32, steps: &[i32]) -> Result<(), Halt> {
    let words: Vec<u32> = steps.iter().map(|step| step.cast_unsigned()).collect();
    write_words(view, out, &words)
}
