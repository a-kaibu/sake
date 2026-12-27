//! 処理器の番号と NUMA のノード。

use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::Processors;
use super::wow64::put;
use crate::processor::MASK;

/// NUMA のノード `node` の処理器のマスク。ノードは 0 の 1 個だけ。
///
/// # 契約
/// - 後: ノード 0 はシステムの親和性のマスク、他は `None` (guest/numaspin.golden の node) @test(sake::guests numaspin::the_default_host_matches_windows) @kani(processor_node_mask)
pub(super) const fn node_mask(node: u16) -> Option<u32> {
    if node == 0 { Some(MASK) } else { None }
}

/// GROUP_AFFINITY のバイト列: マスク (番地の幅)、組 0、予約 3 語の 0。
///
/// # 契約
/// - 後: 32 ビットは 12 バイト、64 ビットは 16 バイトで、先頭がマスク、残りは 0 @kani(processor_group_affinity)
pub(super) fn group_affinity(word: Word, mask: u32) -> Vec<u8> {
    let mut bytes = u64::from(mask).to_le_bytes().to_vec();
    let (address, total) = match word {
        Word::Narrow => (4, 12),
        Word::Wide => (8, 16),
    };
    bytes.truncate(address);
    bytes.resize(total, 0);
    bytes
}

/// `GetCurrentProcessorNumber` と `FlushProcessWriteBuffers`。処理器の番号は 0 で、sake のスレッドは順に走るので書き込みは
/// 既に全てのスレッドから見える (FlushProcessWriteBuffers は値を返さない)。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 0 を返し、何も変えない (最後のエラーも) @test(sake::guests numaspin::the_default_host_matches_windows)
pub const fn zero_without_changes(_: Processors<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(0))
}

/// `GetCurrentProcessorNumberEx`: PROCESSOR_NUMBER (組、番号、予約) を書く。
///
/// # Errors
///
/// 書けない出力先は扱わない。
///
/// # 契約
/// - 後: 4 バイトの 0 (組 0 の処理器 0)。最後のエラーは変えない @test(sake::guests numaspin::the_default_host_matches_windows)
pub fn current_processor_number_ex(mut state: Processors<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    put(&mut state, out, &[0; 4])?;
    Ok(Answer::new(0))
}

/// `GetNumaHighestNodeNumber`。
///
/// # Errors
///
/// 書けない出力先は扱わない。
///
/// # 契約
/// - 後: 0 を書いて TRUE。最後のエラーは変えない (guest/numaspin.golden の highest) @test(sake::guests numaspin::the_default_host_matches_windows)
pub fn highest_node_number(mut state: Processors<'_>, (out,): (Va,)) -> Result<Answer, Halt> {
    put(&mut state, out, &0u32.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `GetNumaNodeProcessorMask(ノード, ULONGLONG の出力先)`。ノードは UCHAR。
///
/// # Errors
///
/// 書けない出力先は扱わない。
///
/// # 契約
/// - 後: ノード 0 はマスクを 64 ビットで書いて TRUE、他は何も書かず FALSE と ERROR_INVALID_PARAMETER @test(only_node_zero_has_processors) @test(sake::guests numaspin::the_default_host_matches_windows)
pub fn node_processor_mask(mut state: Processors<'_>, (node, out): (Number, Va)) -> Result<Answer, Halt> {
    let [low, ..] = node.0.to_le_bytes();
    let Some(mask) = node_mask(u16::from(low)) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    put(&mut state, out, &u64::from(mask).to_le_bytes())?;
    Ok(Answer::new(TRUE))
}

/// `GetNumaNodeProcessorMaskEx(ノード, GROUP_AFFINITY の出力先)`。ノードは USHORT。
///
/// # Errors
///
/// 書けない出力先は扱わない。
///
/// # 契約
/// - 後: ノード 0 は組の親和性を書いて TRUE、他は何も書かず FALSE と ERROR_INVALID_PARAMETER @test(only_node_zero_has_processors) @test(sake::guests numaspin::the_default_host_matches_windows)
pub fn node_processor_mask_ex(mut state: Processors<'_>, (node, out): (Number, Va)) -> Result<Answer, Halt> {
    let [low, high, ..] = node.0.to_le_bytes();
    let Some(mask) = node_mask(u16::from_le_bytes([low, high])) else {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, FALSE));
    };
    let bytes = group_affinity(state.word, mask);
    put(&mut state, out, &bytes)?;
    Ok(Answer::new(TRUE))
}
