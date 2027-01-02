//! CPUID の表。
//!
//! 実機の CPU の型は真似ず、実装した命令だけを機能として名乗る決まった表を返す。製造者の名前だけは実在のもの ("GenuineIntel")
//! を名乗る。64 ビットの glibc は Intel・AMD などの知っている製造者でなければ番号 1 の機能を読まず、x86-64 の基本の命令が
//! 無いとみなして共有ライブラリを読み込まない。番号 0 は最大の番号 7 と製造者の名前、番号 1 は family 6 と CLFLUSH の行の大きさの他に、機能の FPU・TSC・CX8・CMOV・CLFSH・MMX・FXSR・SSE・SSE2 (EDX のビット 0・4・8・15・19・23 から 26) と
//! SSE3・PCLMULQDQ・SSSE3・CX16・POPCNT・AES (ECX のビット 0・1・9・13・23・25)。拡張の番号 0x80000001 は LAHF (ECX のビット 0) と SYSCALL・64 ビット (EDX の
//! ビット 11・29) と LZCNT (ECX のビット 5)、0x80000008 は番地の幅 (物理も線形も 48 ビット)。番号 7 の副番号 0 は BMI1・BMI2 (EBX の
//! ビット 3・8)。番号 2 から 6 は何も持たない。他の番号は Intel の CPU と同じく、基本の最大の番号 (7) の表を返す。

/// 番号 0 の EBX・ECX・EDX ("GenuineIntel" を EBX・EDX・ECX の順に並べたもの)。
const VENDOR: [u32; 3] = [u32::from_le_bytes(*b"Genu"), u32::from_le_bytes(*b"ntel"), u32::from_le_bytes(*b"ineI")];
/// 基本の最大の番号。
const BASIC_MAX: u32 = 7;
/// 番号 7 の副番号 0 の EBX: BMI1・BMI2。
const EXTENDED_FEATURES: u32 = 1 << 3 | 1 << 8;
/// 拡張の最大の番号。
const EXTENDED_MAX: u32 = 0x8000_0008;
/// 番号 1 の EAX: family 6、model 0、stepping 0。
const SIGNATURE: u32 = 0x0000_0600;
/// 番号 1 の EBX: CLFLUSH の行の大きさ (8 語)。
const CLFLUSH_LINE: u32 = 8 << 8;
/// 番号 1 の ECX: SSE3・PCLMULQDQ・SSSE3・CX16・POPCNT・AES。SSE4.1・SSE4.2 の命令は実行できるが、翻訳に載るまで名乗らない。
const FEATURES_C: u32 = 1 | 1 << 1 | 1 << 9 | 1 << 13 | 1 << 23 | 1 << 25;
/// 番号 1 の EDX: FPU・TSC・CX8・CMOV・CLFSH・MMX・FXSR・SSE・SSE2。
const FEATURES_D: u32 = 1 | 1 << 4 | 1 << 8 | 1 << 15 | 1 << 19 | 0xF << 23;
/// 番号 0x80000001 の ECX: 64 ビットモードの LAHF・SAHF と LZCNT。
const EXTENDED_C: u32 = 1 | 1 << 5;
/// 番号 0x80000001 の EDX: SYSCALL・64 ビット。
const EXTENDED_D: u32 = 1 << 11 | 1 << 29;
/// 番号 0x80000008 の EAX: 物理の番地 48 ビット、線形の番地 48 ビット。
const ADDRESS_BITS: u32 = 0x3030;

/// 表の副番号 (ECX)。番号 (EAX) と取り違えないように型を分ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subleaf(pub u32);

/// 番号 `eax` (と副番号 `ecx`) の表 (EAX・EBX・ECX・EDX)。
///
/// # 契約
/// - 後: 番号 0 は [7、製造者の名前の 3 語]、1 と 7 は実装した機能、2 から 6 は 0、0x80000000 から 0x80000008 は拡張の表、他は番号 7 の表 @test(only_implemented_features_are_named)
#[must_use]
pub const fn leaf(eax: u32, ecx: Subleaf) -> [u32; 4] {
    match eax {
        0 => {
            let [b, c, d] = VENDOR;
            [BASIC_MAX, b, c, d]
        }
        1 => [SIGNATURE, CLFLUSH_LINE, FEATURES_C, FEATURES_D],
        0x8000_0000 => [EXTENDED_MAX, 0, 0, 0],
        0x8000_0001 => [0, 0, EXTENDED_C, EXTENDED_D],
        2..BASIC_MAX | 0x8000_0002..=0x8000_0007 => [0, 0, 0, 0],
        EXTENDED_MAX => [ADDRESS_BITS, 0, 0, 0],
        _ => {
            if ecx.0 == 0 {
                [0, EXTENDED_FEATURES, 0, 0]
            } else {
                [0, 0, 0, 0]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Subleaf, leaf};

    #[test]
    fn only_implemented_features_are_named() {
        // EBX・EDX・ECX の順に読むと製造者の名前になる。
        let word = |name: &[u8; 4]| u32::from_le_bytes(*name);
        assert_eq!(leaf(0, Subleaf(0)), [7, word(b"Genu"), word(b"ntel"), word(b"ineI")]);
        assert_eq!(leaf(1, Subleaf(0)), [0x600, 0x800, 0x0280_2203, 0x0788_8111]);
        assert_eq!(leaf(2, Subleaf(0)), [0; 4]);
        assert_eq!(leaf(7, Subleaf(0)), [0, 0x108, 0, 0]);
        assert_eq!(leaf(7, Subleaf(1)), [0; 4]);
        assert_eq!(leaf(0x7FFF_FFFF, Subleaf(0)), leaf(7, Subleaf(0)));
        assert_eq!(leaf(0x8000_0000, Subleaf(0)), [0x8000_0008, 0, 0, 0]);
        assert_eq!(leaf(0x8000_0001, Subleaf(0)), [0, 0, 0x21, 0x2000_0800]);
        assert_eq!(leaf(0x8000_0007, Subleaf(0)), [0; 4]);
        assert_eq!(leaf(0x8000_0008, Subleaf(0)), [0x3030, 0, 0, 0]);
        assert_eq!(leaf(0x8000_0009, Subleaf(0)), leaf(7, Subleaf(0)));
    }
}
