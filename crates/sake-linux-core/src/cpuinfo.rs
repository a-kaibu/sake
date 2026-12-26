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

/// 32 ビットの x86 の内容。
fn x86(maker: [u32; 4], version: [u32; 4], name: &[u8]) -> Vec<u8> {
    let [level, b, c, d] = maker;
    // (製造者の名前は EBX・EDX・ECX の順)
    let vendor = [b.to_le_bytes(), d.to_le_bytes(), c.to_le_bytes()];
    let [signature, brand, _, features] = version;
    let base = signature >> 8 & 0xF;
    let family = if base == 0xF { base.saturating_add(signature >> 20 & 0xFF) } else { base };
    let model = if base == 6 || base == 0xF { (signature >> 4 & 0xF) | (signature >> 16 & 0xF) << 4 } else { signature >> 4 & 0xF };
    let stepping = signature & 0xF;
    let line = (brand >> 8 & 0xFF).saturating_mul(8);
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
/// - 後: Linux の欄の並びで CPU 一つ分。機能は立っているビットだけ @test(processes_behave_like_linux) @test(sake-linux-core cpuinfo::tests::an_x86_table_is_decoded) @test(sake-linux-core cpuinfo::tests::an_arm_word_is_decoded)
#[must_use]
pub fn cpuinfo(processor: &Processor) -> Vec<u8> {
    match *processor {
        Processor::X86 { maker, version, name } => x86(maker, version, &name),
        Processor::Arm { features } => arm(features),
    }
}

#[cfg(test)]
mod tests;
