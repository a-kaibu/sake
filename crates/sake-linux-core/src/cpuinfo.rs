//! `/proc/cpuinfo` の内容 (Linux 6.8 の `arch/x86/kernel/cpu/proc.c` と `arch/arm64/kernel/cpuinfo.c`)。CPU は一つ。

use sake_num::{Absent, OrAbsent as _};

/// 時計の 1 秒の刻み。RDTSC と Arm の汎用タイマーは、どちらもナノ秒を数える。
const TICKS: u64 = 1_000_000_000;
/// CPUID の番号 1 の EDX のビットの、Linux の呼び名 (空の欄は名前の無いビット)。
const X86_FLAGS: [&str; 32] = [
    "fpu", "vme", "de", "pse", "tsc", "msr", "pae", "mce", "cx8", "apic", "", "sep", "mtrr", "pge", "mca", "cmov", "pat", "pse36", "pn", "clflush", "", "dts", "acpi", "mmx", "fxsr", "sse",
    "sse2", "ss", "ht", "tm", "ia64", "pbe",
];
/// CPU の機能の語 (AT_HWCAP) のビットの、arm64 の Linux の呼び名。
pub const ARM_FEATURES: [&str; 12] = ["fp", "asimd", "evtstrm", "aes", "pmull", "sha1", "sha2", "crc32", "atomics", "fphp", "asimdhp", "cpuid"];

/// 動かしている CPU。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Processor {
    /// 32 ビットの x86。CPUID の表の値。
    X86 {
        /// 番号 0 の EAX・EBX・ECX・EDX。
        maker: [u32; 4],
        /// 番号 1 の EAX・EBX・ECX・EDX。
        version: [u32; 4],
        /// CPU の名前 (番号 0x80000002 から)。
        name: [u8; 48],
    },
    /// x86-64 の CPU。CPUID の表の値。
    X64 {
        /// 番号 0 の EAX・EBX・ECX・EDX。
        maker: [u32; 4],
        /// 番号 1 の EAX・EBX・ECX・EDX。
        version: [u32; 4],
        /// 番号 0x80000001 の EAX・EBX・ECX・EDX。
        extended: [u32; 4],
        /// 番号 7 の副番号 0 の EAX・EBX・ECX・EDX。
        structured: [u32; 4],
        /// CPU の名前 (番号 0x80000002 から)。
        name: [u8; 48],
    },
    /// Arm64。識別のレジスタは全て 0 の CPU。
    Arm {
        /// 機能の語 (AT_HWCAP)。
        features: u64,
    },
}

/// 立っているビットの名前を、前に空きを置いて並べる。
fn listed(out: &mut Vec<u8>, bits: u64, names: &[&str]) {
    for (bit, name) in (0_u32..).zip(names) {
        if !name.is_empty() && bits.checked_shr(bit).is_some_and(|rest| rest & 1 != 0) {
            out.push(b' ');
            out.extend_from_slice(name.as_bytes());
        }
    }
}

/// 0 で終わる文字列の、0 より前。
fn text(bytes: &[u8]) -> &[u8] {
    bytes.split(|byte| *byte == 0).next().absent_default(Absent::Empty)
}

/// CPUID の表の、x86 の 2 つの幅で同じ欄。
struct Named {
    vendor: [[u8; 4]; 3],
    family: u32,
    model: u32,
    stepping: u32,
    line: u32,
}

/// 番号 0 と番号 1 の表を読む。
const fn named(maker: [u32; 4], version: [u32; 4]) -> Named {
    let [_, b, c, d] = maker;
    // (製造者の名前は EBX・EDX・ECX の順)
    let vendor = [b.to_le_bytes(), d.to_le_bytes(), c.to_le_bytes()];
    let [signature, brand, ..] = version;
    let base = signature >> 8 & 0xF;
    let family = if base == 0xF { base.saturating_add(signature >> 20 & 0xFF) } else { base };
    let model = if base == 6 || base == 0xF { (signature >> 4 & 0xF) | (signature >> 16 & 0xF) << 4 } else { signature >> 4 & 0xF };
    Named { vendor, family, model, stepping: signature & 0xF, line: (brand >> 8 & 0xFF).saturating_mul(8) }
}

/// 32 ビットの x86 の内容。
fn x86(maker: [u32; 4], version: [u32; 4], name: &[u8]) -> Vec<u8> {
    let Named { vendor, family, model, stepping, line } = named(maker, version);
    let [level, ..] = maker;
    let [.., features] = version;
    let fpu = if features & 1 != 0 { "yes" } else { "no" };
    let megahertz = TICKS / 1_000_000;
    let mut out = b"processor\t: 0\nvendor_id\t: ".to_vec();
    out.extend_from_slice(text(vendor.as_flattened()));
    out.extend_from_slice(format!("\ncpu family\t: {family}\nmodel\t\t: {model}\nmodel name\t: ").as_bytes());
    out.extend_from_slice(text(name));
    out.extend_from_slice(
        format!(
            "\nstepping\t: {stepping}\ncpu MHz\t\t: {megahertz}.000\nphysical id\t: 0\nsiblings\t: 1\ncore id\t\t: 0\ncpu cores\t: 1\napicid\t\t: 0\ninitial apicid\t: 0\n\
             fdiv_bug\t: no\nf00f_bug\t: no\ncoma_bug\t: no\nfpu\t\t: {fpu}\nfpu_exception\t: {fpu}\ncpuid level\t: {level}\nwp\t\t: yes\nflags\t\t:"
        )
        .as_bytes(),
    );
    listed(&mut out, features.into(), &X86_FLAGS);
    // (Linux の BogoMIPS は、刻みの速さの 2 倍を MHz で)
    let bogomips = megahertz.saturating_mul(2);
    out.extend_from_slice(format!("\nbugs\t\t:\nbogomips\t: {bogomips}.00\nclflush size\t: {line}\ncache_alignment\t: {line}\naddress sizes\t: 32 bits physical, 32 bits virtual\npower management:\n\n").as_bytes());
    out
}

/// CPUID の番号 0x80000001 の EDX のビットのうち、番号 1 と重ならないものの呼び名 (Linux の機能の語 1)。
const EXTENDED_FLAGS: [&str; 32] = [
    "", "", "", "", "", "", "", "", "", "", "", "syscall", "", "", "", "", "", "", "", "mp", "nx", "", "mmxext", "", "", "fxsr_opt", "pdpe1gb", "rdtscp", "", "lm", "3dnowext", "3dnow",
];
/// 番号 1 の ECX のビットの呼び名 (機能の語 4)。
const COUNT_FLAGS: [&str; 32] = [
    "pni", "pclmulqdq", "dtes64", "monitor", "ds_cpl", "vmx", "smx", "est", "tm2", "ssse3", "cid", "sdbg", "fma", "cx16", "xtpr", "pdcm", "", "pcid", "dca", "sse4_1", "sse4_2", "x2apic",
    "movbe", "popcnt", "tsc_deadline_timer", "aes", "xsave", "", "avx", "f16c", "rdrand", "hypervisor",
];
/// 番号 0x80000001 の ECX のビットの呼び名 (機能の語 6)。
const LONG_FLAGS: [&str; 6] = ["lahf_lm", "cmp_legacy", "svm", "extapic", "cr8_legacy", "abm"];
/// 番号 7 の副番号 0 の EBX のビットの呼び名 (機能の語 9)。
const STRUCTURED_FLAGS: [&str; 9] = ["fsgsbase", "tsc_adjust", "sgx", "bmi1", "hle", "avx2", "", "smep", "bmi2"];

/// x86-64 の内容。64 ビットのカーネルは、FPU の不具合の欄を出さない。
fn x64(maker: [u32; 4], version: [u32; 4], [extended, structured]: [[u32; 4]; 2], name: &[u8]) -> Vec<u8> {
    let Named { vendor, family, model, stepping, line } = named(maker, version);
    let [level, ..] = maker;
    let [_, _, counts, features] = version;
    let [_, _, long, added] = extended;
    let megahertz = TICKS / 1_000_000;
    let mut out = b"processor\t: 0\nvendor_id\t: ".to_vec();
    out.extend_from_slice(text(vendor.as_flattened()));
    out.extend_from_slice(format!("\ncpu family\t: {family}\nmodel\t\t: {model}\nmodel name\t: ").as_bytes());
    // (名前を返さない CPU は、Linux が unknown と書く)
    let name = text(name);
    out.extend_from_slice(if name.is_empty() { b"unknown" } else { name });
    out.extend_from_slice(
        format!(
            "\nstepping\t: {stepping}\ncpu MHz\t\t: {megahertz}.000\nphysical id\t: 0\nsiblings\t: 1\ncore id\t\t: 0\ncpu cores\t: 1\napicid\t\t: 0\ninitial apicid\t: 0\n\
             fpu\t\t: yes\nfpu_exception\t: yes\ncpuid level\t: {level}\nwp\t\t: yes\nflags\t\t:"
        )
        .as_bytes(),
    );
    listed(&mut out, features.into(), &X86_FLAGS);
    // (番号 1 と同じ機能を示すビットは、番号 1 の側で名前を付ける)
    listed(&mut out, (added & !features).into(), &EXTENDED_FLAGS);
    listed(&mut out, counts.into(), &COUNT_FLAGS);
    listed(&mut out, long.into(), &LONG_FLAGS);
    let [_, words, ..] = structured;
    listed(&mut out, words.into(), &STRUCTURED_FLAGS);
    let bogomips = megahertz.saturating_mul(2);
    out.extend_from_slice(format!("\nbugs\t\t:\nbogomips\t: {bogomips}.00\nclflush size\t: {line}\ncache_alignment\t: {line}\naddress sizes\t: 48 bits physical, 48 bits virtual\npower management:\n\n").as_bytes());
    out
}

/// Arm64 の内容。
fn arm(features: u64) -> Vec<u8> {
    let bogomips = TICKS / 500_000;
    let mut out = format!("processor\t: 0\nBogoMIPS\t: {bogomips}.00\nFeatures\t:").into_bytes();
    listed(&mut out, features, &ARM_FEATURES);
    out.extend_from_slice(b"\nCPU implementer\t: 0x00\nCPU architecture: 8\nCPU variant\t: 0x0\nCPU part\t: 0x000\nCPU revision\t: 0\n\n");
    out
}

/// `processor` の `/proc/cpuinfo`。
///
/// # 契約
/// - 後: Linux の欄の並びで CPU 一つ分。機能は立っているビットだけ @test(processes_behave_like_linux) @test(sake-linux-core cpuinfo::tests::an_x86_table_is_decoded) @test(sake-linux-core cpuinfo::tests::an_x86_64_table_is_decoded) @test(sake-linux-core cpuinfo::tests::an_arm_word_is_decoded)
#[must_use]
pub fn cpuinfo(processor: &Processor) -> Vec<u8> {
    match *processor {
        Processor::X86 { maker, version, name } => x86(maker, version, &name),
        Processor::X64 { maker, version, extended, structured, name } => x64(maker, version, [extended, structured], &name),
        Processor::Arm { features } => arm(features),
    }
}

#[cfg(test)]
mod tests;
