//! 処理器の機能の問い合わせ (kernel32 の `IsProcessorFeaturePresent`)。
//!
//! CPU に結びつく番号の答えは、ゲストが CPUID 命令で読む表 ([`sake_cpu::exec::cpuid::leaf`]) から、Windows 実機と同じ規則で決める (guest/cpufeature.golden は
//! 実機で「答えが同じ処理器の CPUID から決めた値と一致する」ことを測ったもの)。表を二つ持たないので、CPUID が
//! 名乗る機能と答えが食い違うことは書けない。CPU に依らない番号 (OS が決める番号と x86 に無い番号) は実機の値。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::{Ctx, FromArg};
use crate::win::kernel32::Kernel32;
use sake_cpu::exec::cpuid::leaf;

/// 処理器の機能の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "IsProcessorFeaturePresent", is_processor_feature_present),
    api!(Kernel32, "GetSystemInfo", get_system_info),
];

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
    rules
};

/// CPUID の表の一つの語。
///
/// # 契約
/// - 後: その語 (番号 7 と拡張の番号は、最大の番号が足りなければ 0)
///
/// 篩型で絞らない: CPUID の語はビットの集まりで、u32 の全ての値をとる
#[flux_rs::sig(fn(Register) -> u32)]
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
///
/// # 契約
/// - 後: `value` の `at` ビット目が 1 か (32 以上の位置は偽)
///
/// 篩型で絞らない: 語はビットの集まりで全ての値をとり、位置は表の値 (32 以上は偽として読む)
#[flux_rs::sig(fn(u32, u32) -> bool)]
const fn bit(value: u32, at: u32) -> bool {
    match value.checked_shr(at) {
        Some(shifted) => shifted & 1 == 1,
        None => false,
    }
}

/// IsProcessorFeaturePresent の機能の番号。
#[derive(Clone, Copy)]
pub(super) struct Feature(u32);

impl FromArg for Feature {
    /// 篩型で絞らない: 番号はゲストの値で、u32 の全ての値をとる (64 以上は偽)
    #[flux_rs::sig(fn(u32) -> Feature)]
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

/// CPUID の番号 1 の EAX から、SYSTEM_INFO の wProcessorLevel (表示の系列) と wProcessorRevision
/// (表示のモデル << 8 | ステッピング)。系列 6 と 15 はモデルに拡張のモデルを足し、15 は系列に拡張の系列を足す。
///
/// # 契約
/// - 後: (系列, モデル << 8 | ステッピング) を 16 ビットに収めた組 @test(sake::guests sysmisc::the_default_host_matches_windows) @kani(processor_level_revision)
///
/// 篩型で絞らない: CPUID の署名はビットの集まりで、u32 の全ての値をとる
#[flux_rs::sig(fn(u32) -> (u16, u16))]
const fn level_and_revision(signature: u32) -> (u16, u16) {
    let base_family = (signature >> 8) & 0xF;
    let extended = if base_family == 0xF { (signature >> 20) & 0xFF } else { 0 };
    let family = base_family.saturating_add(extended);
    let high_model = if base_family == 6 || base_family == 0xF { ((signature >> 16) & 0xF) << 4 } else { 0 };
    let model = ((signature >> 4) & 0xF) | high_model;
    let revision = (model << 8) | (signature & 0xF);
    // 系列は 0xF + 0xFF まで、リビジョンは 0xFF << 8 | 0xF までで、どちらも 16 ビットに収まる。
    (low_half(family), low_half(revision))
}

/// 16 ビットに収まる数の下半分。
///
/// # 契約
/// - 後: `value` の下位 16 ビット
///
/// 篩型で絞らない: 呼び手が 16 ビットに収まる数だけを渡す
#[flux_rs::sig(fn(u32) -> u16)]
const fn low_half(value: u32) -> u16 {
    let [low, high, _, _] = value.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// `GetSystemInfo`: 32 ビットのプロセスから見たシステムの情報を書く。
///
/// # 契約
/// - 拒む: 書けなければアクセス違反の例外
/// - 後: wProcessorArchitecture 0 (x86)、予約 0、ページ 0x1000、範囲 0x10000 から 0x7FFEFFFF、プロセッサーのマスクはシステムの親和性のマスク、数はそのビットの数、型 586、確保の単位 0x10000、系列とリビジョンは sake-cpu の CPUID の番号 1 から。最後のエラーは変えない @test(sake::guests sysmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn get_system_info(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (Va,)) -> Result<Reply, End> {
    let mask = super::affinity::PROCESSORS;
    let (level, revision) = level_and_revision(leaf(1)[0]);
    let mut bytes = Vec::with_capacity(36);
    bytes.extend_from_slice(&[0, 0, 0, 0]);
    for word in [sake_guestmem::PAGE, MINIMUM_ADDRESS, super::vm::USER_LIMIT, mask, mask.count_ones(), PROCESSOR_INTEL_PENTIUM, GRANULARITY] {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.extend_from_slice(&level.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    super::process::write_record(ctx, info, &bytes)
}

#[cfg(kani)]
mod proofs;
