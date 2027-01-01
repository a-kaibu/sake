//! CPUID の表。
//!
//! 実機の CPU の型は真似ず、実装した命令だけを機能として名乗る決まった表を返す。製造者の名前だけは実在のもの ("GenuineIntel")
//! を名乗る。64 ビットの glibc は Intel・AMD などの知っている製造者でなければ番号 1 の機能を読まず、x86-64 の基本の命令が
//! 無いとみなして共有ライブラリを読み込まない。番号 0 は最大の番号 1 と製造者の名前、番号 1 は family 6 と CLFLUSH の行の大きさの他に、機能の FPU・TSC・CX8・CMOV・CLFSH・MMX・FXSR・SSE・SSE2 (EDX のビット 0・4・8・15・19・23 から 26) と
//! SSE3・PCLMULQDQ・SSSE3・CX16・POPCNT・AES (ECX のビット 0・1・9・13・23・25)。拡張の番号 0x80000001 は LAHF (ECX のビット 0) と SYSCALL・64 ビット (EDX の
//! ビット 11・29)、0x80000008 は番地の幅 (物理も線形も 48 ビット)。他の番号は Intel の CPU と同じく、基本の最大の番号
//! (1) の表を返す。

/// 番号 0 の EBX・ECX・EDX ("GenuineIntel" を EBX・EDX・ECX の順に並べたもの)。
const VENDOR: [u32; 3] = [u32::from_le_bytes(*b"Genu"), u32::from_le_bytes(*b"ntel"), u32::from_le_bytes(*b"ineI")];
/// 拡張の最大の番号。
const EXTENDED_MAX: u32 = 0x8000_0008;
/// 番号 1 の EAX: family 6、model 0、stepping 0。
const SIGNATURE: u32 = 0x0000_0600;
/// 番号 1 の EBX: CLFLUSH の行の大きさ (8 語)。
const CLFLUSH_LINE: u32 = 8 << 8;
/// 番号 1 の ECX: SSE3・PCLMULQDQ・SSSE3・CX16・POPCNT・AES。
const FEATURES_C: u32 = 1 | 1 << 1 | 1 << 9 | 1 << 13 | 1 << 23 | 1 << 25;
/// 番号 1 の EDX: FPU・TSC・CX8・CMOV・CLFSH・MMX・FXSR・SSE・SSE2。
const FEATURES_D: u32 = 1 | 1 << 4 | 1 << 8 | 1 << 15 | 1 << 19 | 0xF << 23;
/// 番号 0x80000001 の ECX: 64 ビットモードの LAHF・SAHF。
const EXTENDED_C: u32 = 1;
/// 番号 0x80000001 の EDX: SYSCALL・64 ビット。
const EXTENDED_D: u32 = 1 << 11 | 1 << 29;
/// 番号 0x80000008 の EAX: 物理の番地 48 ビット、線形の番地 48 ビット。
const ADDRESS_BITS: u32 = 0x3030;

/// 番号 `eax` の表 (EAX・EBX・ECX・EDX)。
///
/// # 契約
/// - 後: 番号 0 は [1、製造者の名前の 3 語]、1 は実装した機能、0x80000000 から 0x80000008 は拡張の表、他は番号 1 の表 @test(only_implemented_features_are_named)
#[must_use]
pub const fn leaf(eax: u32) -> [u32; 4] {
    match eax {
        0 => {
            let [b, c, d] = VENDOR;
            [1, b, c, d]
        }
        0x8000_0000 => [EXTENDED_MAX, 0, 0, 0],
        0x8000_0001 => [0, 0, EXTENDED_C, EXTENDED_D],
        0x8000_0002..=0x8000_0007 => [0, 0, 0, 0],
        EXTENDED_MAX => [ADDRESS_BITS, 0, 0, 0],
        _ => [SIGNATURE, CLFLUSH_LINE, FEATURES_C, FEATURES_D],
    }
}

#[cfg(test)]
mod tests {
    use super::leaf;

    #[test]
    fn only_implemented_features_are_named() {
        // EBX・EDX・ECX の順に読むと製造者の名前になる。
        let word = |name: &[u8; 4]| u32::from_le_bytes(*name);
        assert_eq!(leaf(0), [1, word(b"Genu"), word(b"ntel"), word(b"ineI")]);
        assert_eq!(leaf(1), [0x600, 0x800, 0x0280_2203, 0x0788_8111]);
        assert_eq!(leaf(2), leaf(1));
        assert_eq!(leaf(0x7FFF_FFFF), leaf(1));
        assert_eq!(leaf(0x8000_0000), [0x8000_0008, 0, 0, 0]);
        assert_eq!(leaf(0x8000_0001), [0, 0, 1, 0x2000_0800]);
        assert_eq!(leaf(0x8000_0007), [0; 4]);
        assert_eq!(leaf(0x8000_0008), [0x3030, 0, 0, 0]);
        assert_eq!(leaf(0x8000_0009), leaf(1));
    }
}
