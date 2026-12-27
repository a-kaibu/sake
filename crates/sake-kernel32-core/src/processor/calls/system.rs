//! システムの情報と処理器の組の問い合わせ。

use sake_cpu::exec::cpuid::leaf;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::portable::SystemInfoOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::{FALSE, TRUE, Word};

use super::Processors;
use crate::counts::Word as Halves;
use crate::memory::pages::PAGE;
use crate::processor::{MASK, features, level_and_revision};

/// 利用者の範囲の番地の上限 (32 ビットのプロセス)。
pub const USER_LIMIT: u32 = 0x7FFE_FFFF;
/// 大きいページの最小の大きさ (x86 の PAE の 2MB。guest/largepage.golden)。
const LARGE_PAGE: u32 = 0x20_0000;
/// 見せる処理器の組の数 (4 つの CPU は 1 つの組に収まる)。
const GROUPS: u32 = 1;
/// 全ての組を指す番号 (ALL_PROCESSOR_GROUPS)。
const ALL_GROUPS: u32 = 0xFFFF;
/// 組と CPU の数を尋ねて答えた後の最後のエラー (ERROR_INSUFFICIENT_BUFFER)。Windows はどれも中で CPU の並びを
/// 短い入れ物で問い直すので、成功しても残る (guest/procgroups.golden)。
const QUERIED: WinError = WinError::INSUFFICIENT_BUFFER;
/// 確保の単位 (VirtualAlloc が予約の先頭を揃える境)。
const GRANULARITY: u32 = 0x1_0000;
/// 利用者の範囲の最初のアドレス。
const MINIMUM_ADDRESS: u32 = 0x1_0000;
/// PROCESSOR_INTEL_PENTIUM (x86 の dwProcessorType)。
const PROCESSOR_INTEL_PENTIUM: u32 = 586;
/// PROCESSOR_AMD_X8664 (x64 の dwProcessorType)。
const PROCESSOR_AMD_X8664: u32 = 8664;
/// PROCESSOR_ARCHITECTURE_INTEL。
const ARCHITECTURE_INTEL: u16 = 0;
/// PROCESSOR_ARCHITECTURE_AMD64。
const ARCHITECTURE_AMD64: u16 = 9;
/// 64 ビットの OS から見た 32 ビットのプロセスの番地の上限 (Windows 実機 guest/nativeinfo.golden の native.maximum)。
const NATIVE_USER_LIMIT: u32 = 0xFFFE_FFFF;
/// x64 のプログラムの番地の上限 (guest/x64text.golden の info.maximum)。
const WIDE_USER_LIMIT: u64 = 0x7FFF_FFFE_FFFF;

/// `GetLargePageMinimum`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 最後のエラーを変えずに 2MB を返す @test(sake::guests largepage::the_default_host_matches_windows)
pub const fn large_page_minimum(_: Processors<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(LARGE_PAGE))
}

/// 組 `group` の CPU の数。無い組は `None`。
///
/// # 契約
/// - 後: 組 0 と全ての組 (下位 16 ビットで見る) はマスクのビットの数、他は `None` @test(sake::guests procgroups::the_default_host_matches_windows) @kani(processor_group_count_of)
pub(super) const fn count_in(group: u32) -> Option<u32> {
    match Halves(group).low() {
        0 | ALL_GROUPS => Some(MASK.count_ones()),
        _ => None,
    }
}

/// `GetActiveProcessorGroupCount`・`GetMaximumProcessorGroupCount`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 最後のエラーを ERROR_INSUFFICIENT_BUFFER にして 1 を返す @test(sake::guests procgroups::the_default_host_matches_windows)
pub const fn processor_group_count(_: Processors<'_>, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::fail(QUERIED, GROUPS))
}

/// `GetActiveProcessorCount(組)`・`GetMaximumProcessorCount(組)`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 組の CPU の数を返して最後のエラーを ERROR_INSUFFICIENT_BUFFER にする。無い組は ERROR_INVALID_PARAMETER で 0 @test(counts_answer_only_the_one_group) @test(sake::guests procgroups::the_default_host_matches_windows)
pub const fn processors_in_group(_: Processors<'_>, (group,): (Number,)) -> Result<Answer, Halt> {
    Ok(match count_in(group.0) {
        Some(count) => Answer::fail(QUERIED, count),
        None => Answer::fail(WinError::INVALID_PARAMETER, 0),
    })
}

/// `IsProcessorFeaturePresent`。
///
/// # Errors
///
/// 無い。
///
/// # 契約
/// - 後: 番号の答えを TRUE か FALSE で返す。最後のエラーは変えない @test(sake::guests cpufeature::the_default_host_matches_windows) @test(cpu_independent_features_are_fixed)
pub fn is_processor_feature_present(_: Processors<'_>, (feature,): (Number,)) -> Result<Answer, Halt> {
    Ok(Answer::new(if features::present(feature.0) { TRUE } else { FALSE }))
}

/// SYSTEM_INFO を見る側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    /// 32 ビットのプロセス (GetSystemInfo)。
    Wow,
    /// 64 ビットの OS そのもの (GetNativeSystemInfo)。
    Native,
}

/// 見る側 `view` で変わる欄 (wProcessorArchitecture、lpMaximumApplicationAddress、dwProcessorType)。
///
/// # 契約
/// - 後: Wow は (0 (x86)、プロセスの番地の上限 0x7FFEFFFF、586)、Native は (9 (AMD64)、0xFFFEFFFF、8664) (guest/sysmisc.golden の info.*、guest/nativeinfo.golden の native.*) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests nativeinfo::the_default_host_matches_windows) @kani(processor_view_fields)
pub(super) const fn view_fields(view: View) -> (u16, u32, u32) {
    match view {
        View::Wow => (ARCHITECTURE_INTEL, USER_LIMIT, PROCESSOR_INTEL_PENTIUM),
        View::Native => (ARCHITECTURE_AMD64, NATIVE_USER_LIMIT, PROCESSOR_AMD_X8664),
    }
}

/// 32 ビットのプログラムの SYSTEM_INFO (36 バイト)。
fn narrow_info(view: View) -> Vec<u8> {
    let (level, revision) = level_and_revision(leaf(1)[0]);
    let (architecture, maximum, processor_type) = view_fields(view);
    let mut bytes = Vec::with_capacity(36);
    bytes.extend_from_slice(&architecture.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    for word in [PAGE, MINIMUM_ADDRESS, maximum, MASK, MASK.count_ones(), processor_type, GRANULARITY] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&level.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes
}

/// x64 のプログラムの SYSTEM_INFO (48 バイト)。番地と親和性のマスクは 8 バイト。
fn wide_info() -> Vec<u8> {
    let (level, revision) = level_and_revision(leaf(1)[0]);
    let mut bytes = Vec::with_capacity(48);
    bytes.extend_from_slice(&ARCHITECTURE_AMD64.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&PAGE.to_le_bytes());
    for address in [u64::from(MINIMUM_ADDRESS), WIDE_USER_LIMIT, u64::from(MASK)] {
        bytes.extend_from_slice(&address.to_le_bytes());
    }
    for word in [MASK.count_ones(), PROCESSOR_AMD_X8664, GRANULARITY] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&level.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes
}

/// 見る側 `view` の SYSTEM_INFO を `info` に書く。最後のエラーは変えない。
fn write_info(mut state: Processors<'_>, info: SystemInfoOut, view: View) -> Result<Answer, Halt> {
    let bytes = match state.word {
        Word::Narrow => narrow_info(view),
        Word::Wide => wide_info(),
    };
    state.guest.write(info.at(), &bytes)?;
    Ok(Answer::new(0))
}

/// `GetSystemInfo`: プロセスから見たシステムの情報を書く。
///
/// # Errors
///
/// 書けない出力先は [`Halt::Fault`]。
///
/// # 契約
/// - 後: 32 ビットのプロセスには 32 ビットから見た欄、x64 には 48 バイトの形 @test(the_system_information_depends_on_width_and_view) @test(sake::guests sysmisc::the_default_host_matches_windows)
pub fn get_system_info(state: Processors<'_>, (info,): (SystemInfoOut,)) -> Result<Answer, Halt> {
    write_info(state, info, View::Wow)
}

/// `GetNativeSystemInfo`: 64 ビットの Windows の OS そのもののシステムの情報を書く。
///
/// # Errors
///
/// 書けない出力先は [`Halt::Fault`]。
///
/// # 契約
/// - 後: 32 ビットのプログラムには OS そのものの欄 (他の欄は GetSystemInfo と同じ)、x64 のプログラムには GetSystemInfo と同じ形 @test(the_system_information_depends_on_width_and_view) @test(sake::guests nativeinfo::the_default_host_matches_windows) @test(sake::guests x64gui::the_default_host_matches_windows)
pub fn get_native_system_info(state: Processors<'_>, (info,): (SystemInfoOut,)) -> Result<Answer, Halt> {
    write_info(state, info, View::Native)
}

