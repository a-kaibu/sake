//! 処理器の機能の問い合わせ (kernel32 の `IsProcessorFeaturePresent`・`GetSystemInfo`・`GetNativeSystemInfo`・`IsWow64Process`)。
//! CPU の並び (`GetLogicalProcessorInformation`) は [`topology`]。
//!
//! CPU に結びつく番号の答えは、ゲストが CPUID 命令で読む表 ([`sake_cpu::exec::cpuid::leaf`]) から、Windows 実機と同じ規則で決める (guest/cpufeature.golden は
//! 実機で「答えが同じ処理器の CPUID から決めた値と一致する」ことを測ったもの)。表を二つ持たないので、CPUID が
//! 名乗る機能と答えが食い違うことは書けない。CPU に依らない番号 (OS が決める番号と x86 に無い番号) は実機の値。

pub(crate) mod numa;
pub(crate) mod topology;

use sake::win::kernel32::needs;
use sake::win::word::Word;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, unsupported};
use sake::win::cases::Kernel32Case;
use sake::win::handles::{Handle, Object};
use sake::win::args::Number;
use sake::win::error::WinError;
use sake::win::ctx::{Ctx, FromArg};
use sake::win::kernel32::Kernel32;
use sake_cpu::exec::cpuid::leaf;

/// 処理器の機能の関数。
pub static APIS: [Api; 8] = [
    api!(Kernel32, "IsProcessorFeaturePresent", is_processor_feature_present),
    api!(Kernel32, "GetSystemInfo", get_system_info),
    api!(Kernel32, "GetNativeSystemInfo", get_native_system_info),
    api!(Kernel32, "IsWow64Process", is_wow64_process),
    api!(Kernel32, "GetActiveProcessorGroupCount", processor_group_count),
    api!(Kernel32, "GetMaximumProcessorGroupCount", processor_group_count),
    api!(Kernel32, "GetActiveProcessorCount", processors_in_group),
    api!(Kernel32, "GetMaximumProcessorCount", processors_in_group),
];

/// 見せる処理器の組の数 (4 つの CPU は 1 つの組に収まる)。
const GROUPS: u32 = 1;
/// 全ての組を指す番号 (ALL_PROCESSOR_GROUPS)。
const ALL_GROUPS: u32 = 0xFFFF;

/// 組 `group` の CPU の数。無い組は `None`。
///
/// # 契約
/// - 後: 組 0 と全ての組 (下位 16 ビットで見る) は [`sake::win::kernel32::affinity::PROCESSORS`] のビットの数、他は `None` @test(sake::guests procgroups::the_default_host_matches_windows) @kani(processor_group_count_of)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (無い組は `None`)
const fn count_in(group: u32) -> Option<u32> {
    match group & 0xFFFF {
        0 | ALL_GROUPS => Some(sake::win::kernel32::affinity::PROCESSORS.count_ones()),
        _ => None,
    }
}

/// 組と CPU の数を尋ねて答えた後の最後のエラー (ERROR_INSUFFICIENT_BUFFER)。Windows はどれも中で CPU の並びを
/// 短い入れ物で問い直すので、成功しても残る (guest/procgroups.golden)。
const QUERIED: WinError = WinError::INSUFFICIENT_BUFFER;

/// `GetActiveProcessorGroupCount`・`GetMaximumProcessorGroupCount`。
///
/// # 契約
/// - 後: 最後のエラーを [`QUERIED`] にして [`GROUPS`] を返す @test(sake::guests procgroups::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn processor_group_count(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    ctx.set_last_error(QUERIED)?;
    Ok(Reply::Return(GROUPS))
}

/// `GetActiveProcessorCount(組)`・`GetMaximumProcessorCount(組)`。
///
/// # 契約
/// - 後: [`count_in`] の数を返して最後のエラーを [`QUERIED`] にする。無い組は ERROR_INVALID_PARAMETER で 0 @test(sake::guests procgroups::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn processors_in_group(ctx: &mut Ctx<'_, '_, Kernel32>, (group,): (Number,)) -> Result<Reply, End> {
    match count_in(group.0) {
        Some(count) => {
            ctx.set_last_error(QUERIED)?;
            Ok(Reply::Return(count))
        }
        None => ctx.fail(WinError::INVALID_PARAMETER, 0),
    }
}

/// CPUID の表のどこのビットか。
#[derive(Clone, Copy, Debug)]
enum Register {
    /// 番号 1 の ECX。
    BasicEcx,
    /// 番号 1 の EDX。
    BasicEdx,
    /// 番号 7 の EBX (最大の番号が 7 以上のときだけ)。
    StructuredEbx,
    /// 番号 7 の ECX (最大の番号が 7 以上のときだけ)。
    StructuredEcx,
    /// 番号 0x80000001 の EDX (拡張の最大の番号が足りるときだけ)。
    ExtendedEdx,
}

/// 番号ごとの答えの決め方。
#[derive(Clone, Copy, Debug)]
enum Rule {
    /// CPU に依らない値 (TRUE か FALSE)。
    Fixed(bool),
    /// CPUID の一つのビット。
    Bit(Register, u32),
    /// XSAVE (番号 1 の ECX 26) と OS が XSAVE を使う印 (OSXSAVE、ECX 27)。
    Xsave,
    /// AVX (OSXSAVE と ECX 28 と XCR0 の 6 のビット)。
    Avx,
    /// AVX2 (AVX と番号 7 の EBX 5)。
    Avx2,
    /// AVX512F (OSXSAVE と番号 7 の EBX 16 と XCR0 の 0xE6 のビット)。
    Avx512,
}

/// 番号 0 から 63 の決め方 (PF_* の番号の順)。64 以上は FALSE。
const RULES: [Rule; 64] = {
    let mut rules = [Rule::Fixed(false); 64];
    rules[2] = Rule::Bit(Register::BasicEdx, 8);
    rules[3] = Rule::Bit(Register::BasicEdx, 23);
    rules[6] = Rule::Bit(Register::BasicEdx, 25);
    rules[7] = Rule::Bit(Register::ExtendedEdx, 31);
    rules[8] = Rule::Bit(Register::BasicEdx, 4);
    rules[9] = Rule::Fixed(true);
    rules[10] = Rule::Bit(Register::BasicEdx, 26);
    // 11 (DAZ): CPU が DAZ を持っても実機は 0 (guest/cpufeature.golden)。
    rules[12] = Rule::Fixed(true);
    rules[13] = Rule::Bit(Register::BasicEcx, 0);
    rules[14] = Rule::Bit(Register::BasicEcx, 13);
    rules[17] = Rule::Xsave;
    // 21 (VIRT_FIRMWARE_ENABLED): 実機で 0 と 1 に分かれ CPUID とも揃わない (OS とファームウェアの設定)。808 と同じ 0。
    rules[22] = Rule::Bit(Register::StructuredEbx, 0);
    rules[23] = Rule::Fixed(true);
    rules[28] = Rule::Bit(Register::BasicEcx, 30);
    rules[32] = Rule::Bit(Register::ExtendedEdx, 27);
    rules[33] = Rule::Bit(Register::StructuredEcx, 22);
    rules[36] = Rule::Bit(Register::BasicEcx, 9);
    rules[37] = Rule::Bit(Register::BasicEcx, 19);
    rules[38] = Rule::Bit(Register::BasicEcx, 20);
    rules[39] = Rule::Avx;
    rules[40] = Rule::Avx2;
    rules[41] = Rule::Avx512;
    rules[42] = Rule::Bit(Register::StructuredEbx, 9);
    rules[60] = Rule::Bit(Register::StructuredEbx, 8);
    rules[61] = Rule::Bit(Register::StructuredEcx, 28);
    rules
};

/// CPUID の表の一つの語。
const fn register(which: Register) -> u32 {
    let [max, _, _, _] = leaf(0);
    let [max_extended, _, _, _] = leaf(0x8000_0000);
    match which {
        Register::BasicEcx => leaf(1)[2],
        Register::BasicEdx => leaf(1)[3],
        Register::StructuredEbx => if max >= 7 { leaf(7)[1] } else { 0 },
        Register::StructuredEcx => if max >= 7 { leaf(7)[2] } else { 0 },
        Register::ExtendedEdx => if max_extended >= 0x8000_0001 && max_extended < 0x9000_0000 { leaf(0x8000_0001)[3] } else { 0 },
    }
}

/// 一つのビット。
const fn bit(value: u32, at: u32) -> bool {
    match value.checked_shr(at) {
        Some(shifted) => shifted & 1 == 1,
        None => false,
    }
}

/// IsProcessorFeaturePresent の機能の番号。
#[derive(Clone, Copy)]
pub(crate) struct Feature(u32);


impl FromArg for Feature {
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる (64 以上は偽)
    fn from_arg(raw: u32) -> Self {
        Feature(raw)
    }
}

/// 番号の答え。
///
/// # 契約
/// - 後: 番号の決め方に従った答え (64 以上は偽) @test(sake::guests cpufeature::the_default_host_matches_windows) @kani(processor_feature_rules)
fn present(Feature(feature): Feature) -> bool {
    let Some(rule) = usize::try_from(feature).ok().and_then(|index| RULES.get(index).copied()) else {
        return false;
    };
    // sake-cpu は OSXSAVE を名乗らず XGETBV を持たないので、XCR0 は 0 として読む (OSXSAVE が無ければ実機も読まない)。
    let osxsave = bit(register(Register::BasicEcx), 27);
    let xcr0: u32 = 0;
    let avx = osxsave && bit(register(Register::BasicEcx), 28) && xcr0 & 6 == 6;
    match rule {
        Rule::Fixed(value) => value,
        Rule::Bit(which, at) => bit(register(which), at),
        Rule::Xsave => bit(register(Register::BasicEcx), 26) && osxsave,
        Rule::Avx => avx,
        Rule::Avx2 => avx && bit(register(Register::StructuredEbx), 5),
        Rule::Avx512 => osxsave && bit(register(Register::StructuredEbx), 16) && xcr0 & 0xE6 == 0xE6,
    }
}

/// `IsProcessorFeaturePresent`。
///
/// # 契約
/// - 拒む: なし
/// - 後: 番号の答えを TRUE か FALSE で返す。最後のエラーは変えない @test(sake::guests cpufeature::the_default_host_matches_windows)
/// - 変える: なし
fn is_processor_feature_present(_ctx: &mut Ctx<'_, '_, Kernel32>, (feature,): (Feature,)) -> Result<Reply, End> {
    Ok(Reply::Return(if present(feature) { TRUE } else { FALSE }))
}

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

/// SYSTEM_INFO を見る側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum View {
    /// 32 ビットのプロセス (GetSystemInfo)。
    Wow,
    /// 64 ビットの OS そのもの (GetNativeSystemInfo)。
    Native,
}

/// 見る側 `view` で変わる欄 (wProcessorArchitecture、lpMaximumApplicationAddress、dwProcessorType)。
///
/// # 契約
/// - 後: Wow は (0 (x86)、プロセスの番地の上限 0x7FFEFFFF、586)、Native は (9 (AMD64)、0xFFFEFFFF、8664) (guest/sysmisc.golden の info.*、guest/nativeinfo.golden の native.*) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests nativeinfo::the_default_host_matches_windows) @kani(processor_view_fields)
///
/// 篩型で絞らない: 見る側を受け取るだけ
pub(crate) const fn view_fields(view: View) -> (u16, u32, u32) {
    match view {
        View::Wow => (ARCHITECTURE_INTEL, sake::win::kernel32::vm::USER_LIMIT, PROCESSOR_INTEL_PENTIUM),
        View::Native => (ARCHITECTURE_AMD64, NATIVE_USER_LIMIT, PROCESSOR_AMD_X8664),
    }
}

/// CPUID の番号 1 の EAX から、SYSTEM_INFO の wProcessorLevel (表示の系列) と wProcessorRevision
/// (表示のモデル << 8 | ステッピング)。系列 6 と 15 はモデルに拡張のモデルを足し、15 は系列に拡張の系列を足す。
///
/// # 契約
/// - 後: (系列, モデル << 8 | ステッピング) を 16 ビットに収めた組 @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(processor_level_revision)
///
/// 篩型で絞らない: CPUID の署名はビットの集まりで、u32 の全ての値をとる
const fn level_and_revision(signature: u32) -> (u16, u16) {
    // EAX の並び: ステッピング 0..4、モデル 4..8、系列 8..12、拡張のモデル 16..20、拡張の系列 20..28。
    let [low, family_byte, high, top] = signature.to_le_bytes();
    let base_family = family_byte & 0xF;
    let extended = if base_family == 0xF { ((top & 0xF) << 4) | (high >> 4) } else { 0 };
    let high_model = if base_family == 6 || base_family == 0xF { (high & 0xF) << 4 } else { 0 };
    let model = (low >> 4) | high_model;
    // 系列は 0xF + 0xFF まで、リビジョンは (モデル, ステッピング) の 2 バイトで、どちらも 16 ビットに収まる。
    (u16::from_le_bytes([base_family, 0]).saturating_add(u16::from_le_bytes([extended, 0])), u16::from_le_bytes([low & 0xF, model]))
}

/// `GetSystemInfo`: 32 ビットのプロセスから見たシステムの情報を書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の例外
/// - 後: [`write_system_info`] の [`View::Wow`] の欄 @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_system_info(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (Va,)) -> Result<Reply, End> {
    match needs::word(ctx) {
        Word::Narrow => write_system_info(ctx, info, View::Wow),
        Word::Wide => write_wide_system_info(ctx, info),
    }
}

/// x64 のプログラムの番地の上限 (guest/x64text.golden の info.maximum)。
const WIDE_USER_LIMIT: u64 = 0x7FFF_FFFE_FFFF;

/// x64 のプログラムの SYSTEM_INFO (48 バイト) を `info` に書く。番地と親和性のマスクは 8 バイト。
fn write_wide_system_info(ctx: &mut Ctx<'_, '_, Kernel32>, info: Va) -> Result<Reply, End> {
    let mask = sake::win::kernel32::affinity::PROCESSORS;
    let (level, revision) = level_and_revision(leaf(1)[0]);
    let mut bytes = Vec::with_capacity(48);
    bytes.extend_from_slice(&ARCHITECTURE_AMD64.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    bytes.extend_from_slice(&sake_guestmem::PAGE.to_le_bytes());
    for address in [u64::from(MINIMUM_ADDRESS), WIDE_USER_LIMIT, u64::from(mask)] {
        bytes.extend_from_slice(&address.to_le_bytes());
    }
    for word in [mask.count_ones(), PROCESSOR_AMD_X8664, GRANULARITY] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&level.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    sake::win::kernel32::process::write_record(ctx, info, &bytes)
}

/// `GetNativeSystemInfo`: 64 ビットの Windows の 32 ビットのプロセス (WOW64) から、OS そのもののシステムの情報を書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の例外
/// - 後: 32 ビットのプログラムには [`write_system_info`] の [`View::Native`] の欄 (他の欄は GetSystemInfo と同じ。最後のエラーは変えない)、x64 のプログラムには GetSystemInfo と同じ [`write_wide_system_info`] @test(sake::guests nativeinfo::the_default_host_matches_windows) @test(sake::guests x64gui::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_native_system_info(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (Va,)) -> Result<Reply, End> {
    match needs::word(ctx) {
        Word::Narrow => write_system_info(ctx, info, View::Native),
        Word::Wide => write_wide_system_info(ctx, info),
    }
}

/// 見る側 `view` の SYSTEM_INFO を `info` に書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の例外
/// - 後: wProcessorArchitecture・lpMaximumApplicationAddress・dwProcessorType は [`view_fields`]、予約 0、ページ 0x1000、下限 0x10000、プロセッサーのマスクはシステムの親和性のマスク、数はそのビットの数、確保の単位 0x10000、系列とリビジョンは sake-cpu の CPUID の番号 1 から。最後のエラーは変えない @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests nativeinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn write_system_info(ctx: &mut Ctx<'_, '_, Kernel32>, info: Va, view: View) -> Result<Reply, End> {
    let mask = sake::win::kernel32::affinity::PROCESSORS;
    let (level, revision) = level_and_revision(leaf(1)[0]);
    let (architecture, maximum, processor_type) = view_fields(view);
    let mut bytes = Vec::with_capacity(36);
    bytes.extend_from_slice(&architecture.to_le_bytes());
    bytes.extend_from_slice(&[0, 0]);
    for word in [sake_guestmem::PAGE, MINIMUM_ADDRESS, maximum, mask, mask.count_ones(), processor_type, GRANULARITY] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&level.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    sake::win::kernel32::process::write_record(ctx, info, &bytes)
}

/// PROCESS_QUERY_LIMITED_INFORMATION (Windows 実機 guest/wow64.golden で開いたハンドルの権利)。
const QUERY_LIMITED_INFORMATION: u32 = 0x1000;

/// IsWow64Process が問われたプロセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wow64Target {
    /// 自分のプロセス (疑似ハンドルか、PROCESS_QUERY_LIMITED_INFORMATION で開いたハンドル)。
    Own,
    /// NULL のハンドル。
    Null,
}

/// IsWow64Process が `*wow64` に書く値。答えはどちらも TRUE で、最後のエラーを変えない。
///
/// # 契約
/// - 後: 自分のプロセスは 1 (64 ビットの Windows の 32 ビットのプロセス)、NULL のハンドルは 0 (guest/wow64.golden の pseudo・opened・null) @test(sake::guests wow64::the_default_host_matches_windows) @kani(processor_wow64_answer)
///
/// 篩型で絞らない: 問われたプロセスを受け取るだけ
pub(crate) const fn wow64_answer(target: Wow64Target) -> u32 {
    match target {
        Wow64Target::Own => TRUE,
        Wow64Target::Null => FALSE,
    }
}

/// ハンドル `handle` の問われたプロセス。
///
/// # 契約
/// - 拒む: PROCESS_QUERY_LIMITED_INFORMATION の無い自分のプロセスのハンドル、子のプロセスのハンドル、プロセスでないハンドル・無いハンドル (測っていない) なら `Unsupported`
/// - 後: 疑似ハンドルと権利のあるハンドルは自分、NULL は NULL @test(sake::guests wow64::the_default_host_matches_windows) @test(sake::guests numaspin::the_default_host_matches_windows)
/// - 変える: なし
fn wow64_target(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle) -> Result<Wow64Target, End> {
    Ok(if handle.0 == CURRENT_PROCESS {
        Wow64Target::Own
    } else if handle.0 == 0 {
        Wow64Target::Null
    } else {
        match ctx.core().handles.get(handle) {
            Some(Object::Process(access)) if access & QUERY_LIMITED_INFORMATION != 0 => Wow64Target::Own,
            Some(Object::Process(_)) => return Err(unsupported(api, Kernel32Case::WithoutQueryLimitedInformation)),
            Some(Object::ChildProcess(_)) => return Err(unsupported(api, Kernel32Case::ChildProcessWow64)),
            Some(
                Object::Null
                | Object::Pipe(_)
                | Object::ConsoleOutput(_)
                | Object::File(_)
                | Object::Event(_)
                | Object::Thread(_)
                | Object::Mutex(_)
                | Object::Semaphore(_)
                | Object::Timer(_)
                | Object::Change(_) | Object::Port(_)
                | Object::ChildThread(_)
                | Object::Token(..)
                | Object::Socket(_)
                | Object::Section(..)
                | Object::Snapshot(_) | Object::Directory(_)
                | Object::Key(..)
                | Object::Desktop
                | Object::Station,
            )
            | None => return Err(unsupported(api, Kernel32Case::Wow64NotProcess)),
        }
    })
}

/// `IsWow64Process(プロセスのハンドル, 答えの出力先)`。
///
/// # 契約
/// - 拒む: PROCESS_QUERY_LIMITED_INFORMATION の無い自分のプロセスのハンドル、子のプロセスのハンドル、プロセスでないハンドル・無いハンドル (測っていない) なら `Unsupported`。書けない出力先なら `Unsupported`
/// - 後: 自分のプロセスの疑似ハンドルか開いたハンドルと NULL のハンドルなら [`wow64_answer`] を書いて TRUE で、最後のエラーを変えない (guest/wow64.golden) @test(sake::guests wow64::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Handle, Va)) -> Result<Reply, End>)]
fn is_wow64_process(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, wow64_out): (Handle, Va)) -> Result<Reply, End> {
    const API: &str = "IsWow64Process";
    let target = wow64_target(ctx, API, handle)?;
    abi::write_u32(ctx.process(), ctx.env(), wow64_out, wow64_answer(target)).or_unsupported(API, Kernel32Case::UnwritableOut)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(kani)]
mod proofs;
