use proptest::prelude::*;

use super::*;

#[test]
fn an_x86_table_is_decoded() {
    let mut name = [0; 48];
    name.iter_mut().zip(*b"some cpu").for_each(|(to, from)| *to = from);
    let word = |text: &[u8; 4]| u32::from_le_bytes(*text);
    let processor = Processor::X86 { maker: [1, word(b"some"), word(b"ndor"), word(b" ve\0")], version: [0x0003_06A9, 8 << 8, 0, 1 | 1 << 26], name };
    let text = String::from_utf8(cpuinfo(&processor)).unwrap();
    assert!(text.starts_with("processor\t: 0\nvendor_id\t: some ve"));
    assert!(text.contains("\ncpu family\t: 6\nmodel\t\t: 58\nmodel name\t: some cpu\nstepping\t: 9\n"));
    assert!(text.contains("\nfpu\t\t: yes\n"));
    assert!(text.contains("\nflags\t\t: fpu sse2\n"));
    assert!(text.contains("\nclflush size\t: 64\n"));
    assert!(text.ends_with("power management:\n\n"));
}

/// x86-64 の表は FPU の不具合の欄が無く、番号 0x80000001 の機能も名付ける。名前を返さない CPU は unknown。
#[test]
fn an_x86_64_table_is_decoded() {
    let word = |text: &[u8; 4]| u32::from_le_bytes(*text);
    let processor = Processor::X64 {
        maker: [7, word(b"some"), word(b"ndor"), word(b" ve\0")],
        version: [0x0003_06A9, 8 << 8, 1, 1 | 1 << 26],
        extended: [0x8000_0008, 0, 1, 1 << 29 | 1],
        structured: [0, 1 << 3 | 1 << 8, 0, 0],
        name: [0; 48],
    };
    let text = String::from_utf8(cpuinfo(&processor)).unwrap();
    assert!(text.contains("\nmodel name\t: unknown\n"));
    assert!(text.contains("\nflags\t\t: fpu sse2 lm pni lahf_lm bmi1 bmi2\n"));
    assert!(text.contains("\naddress sizes\t: 48 bits physical, 48 bits virtual\n"));
    assert!(!text.contains("fdiv_bug"));
}

#[test]
fn an_arm_word_is_decoded() {
    let text = String::from_utf8(cpuinfo(&Processor::Arm { features: 1 | 1 << 1 | 1 << 8 })).unwrap();
    assert_eq!(text, "processor\t: 0\nBogoMIPS\t: 2000.00\nFeatures\t: fp asimd atomics\nCPU implementer\t: 0x00\nCPU architecture: 8\nCPU variant\t: 0x0\nCPU part\t: 0x000\nCPU revision\t: 0\n\n");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 機能の行には、立っているビットの数だけ名前が並ぶ。
    #[test]
    fn every_feature_bit_is_named_once(features in 0_u64..1 << 12) {
        let text = String::from_utf8(cpuinfo(&Processor::Arm { features })).unwrap();
        let line = text.lines().find_map(|line| line.strip_prefix("Features\t:")).unwrap();
        prop_assert_eq!(line.split_whitespace().count(), usize::try_from(features.count_ones()).unwrap());
    }
}
