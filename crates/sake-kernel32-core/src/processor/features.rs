//! IsProcessorFeaturePresent の番号の答え。
//!
//! CPU に結びつく番号の答えは、ゲストが CPUID 命令で読む表 ([`sake_cpu::exec::cpuid::leaf`]) から、Windows 実機と同じ規則で決める (guest/cpufeature.golden は
//! 実機で「答えが同じ処理器の CPUID から決めた値と一致する」ことを測ったもの)。表を二つ持たないので、CPUID が
//! 名乗る機能と答えが食い違うことは書けない。CPU に依らない番号 (OS が決める番号と x86 に無い番号) は実機の値。

use sake_cpu::exec::cpuid::leaf;

use crate::counts::Shifted;

#[cfg(kani)]
mod proofs;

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
    match (Shifted { value, by: at }).right() {
        Some(shifted) => shifted & 1 == 1,
        None => false,
    }
}

/// 番号の答え。
///
/// # 契約
/// - 後: 番号の決め方に従った答え (64 以上は偽) @test(sake::guests cpufeature::the_default_host_matches_windows) @kani(processor_feature_rules) @test(cpu_independent_features_are_fixed)
pub(super) fn present(feature: u32) -> bool {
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

