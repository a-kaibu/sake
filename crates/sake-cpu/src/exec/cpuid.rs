//! CPUID の表。
//!
//! sake-cpu は実機の CPU を真似ず、実装した命令だけを機能として名乗る決まった表を返す。番号 0 は
//! 最大の番号 1 と製造者の名前 "sake-cpu x86"、番号 1 は family 6・model 0・stepping 0 と CLFLUSH の
//! 行の大きさ (EBX のビット 8 から 15、8 語 = 64 バイト)、機能の FPU (x87、EDX のビット 0)・TSC (4)・CX8 (8)・CMOV (15)・
//! CLFSH (19)・MMX (23)・FXSR (24)・SSE (25)・SSE2 (26)。拡張の範囲は全ての x86 の CPU と同じく持ち、番号
//! 0x80000000 は拡張の最大の番号 0x80000004、番号 0x80000001 は拡張の機能を何も名乗らない (LAHF・SYSCALL・NX・
//! 64 ビットなどは実装していない)、番号 0x80000002 から 0x80000004 は CPU の名前 [`NAME`]。他の番号は Intel の CPU と同じく、基本の最大の番号 (1) の表を返す。
//! 拡張の範囲を持たないと、BGI (体験版 47d8) の CPU の調べは製造者が Intel でないときに番号 0x80000000 の最大の
//! 番号を確かめて止まる。
/// 製造者の名前 (EBX・EDX・ECX の順の 12 バイト)。
const VENDOR: [u8; 12] = *b"sake-cpu x86";
/// 拡張の最大の番号。
const EXTENDED_MAX: u32 = 0x8000_0004;
/// CPU の名前 (番号 0x80000002 から 0x80000004 の答えの順の 48 バイト、後ろは 0)。
pub const NAME: [u8; 48] = *b"sake-cpu x86\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
/// 番号 1 の EAX: family 6、model 0、stepping 0。
const SIGNATURE: u32 = 0x0000_0600;
/// 番号 1 の EBX: CLFLUSH の行の大きさ (8 語)。
const CLFLUSH_LINE: u32 = 8 << 8;
/// 番号 1 の EDX: FPU・TSC・CX8・CMOV・CLFSH・MMX・FXSR・SSE・SSE2。
const FEATURES: u32 = 1 | 1 << 4 | 1 << 8 | 1 << 15 | 1 << 19 | 1 << 23 | 1 << 24 | 1 << 25 | 1 << 26;

/// 番号 `eax` の表 (EAX・EBX・ECX・EDX)。
///
/// # 契約
/// - 後: 番号 0 なら [1、製造者の名前の 3 語]、0x80000000 なら [0x80000004、0、0、0]、0x80000001 なら全て 0、0x80000002 から 0x80000004 なら [`NAME`] の 16 バイトずつ、他は [family 6 の印、CLFLUSH の行の大きさ、0、FPU・TSC・CX8・CMOV・CLFSH・MMX・FXSR・SSE・SSE2] @test(cpuid_reports_only_the_implemented_features)
///
/// 篩型で絞らない: 番号は全ての値を受け付け (0 と拡張の五つの他は 1 の表)、表は決まった定数のビットの並び
#[must_use]
#[flux_rs::spec(fn(u32) -> [u32; 4])]
pub const fn leaf(eax: u32) -> [u32; 4] {
    match eax {
        0 => {
            let [a, b, c, d, e, f, g, h, i, j, k, l] = VENDOR;
            [1, u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([i, j, k, l]), u32::from_le_bytes([e, f, g, h])]
        }
        0x8000_0000 => [EXTENDED_MAX, 0, 0, 0],
        0x8000_0001 => [0, 0, 0, 0],
        0x8000_0002 => named(0),
        0x8000_0003 => named(1),
        EXTENDED_MAX => named(2),
        _ => [SIGNATURE, CLFLUSH_LINE, 0, FEATURES],
    }
}

/// 名前 [`NAME`] の `at` 番目の 16 バイトの 4 語。
///
/// # 契約
/// - 後: 小さい桁からの語。名前の外は 0 @test(cpuid_reports_only_the_implemented_features)
///
/// 篩型で絞らない: 番号はどの値でも (外は 0)
#[flux_rs::spec(fn(usize) -> [u32; 4])]
const fn named(at: usize) -> [u32; 4] {
    let (rows, _) = NAME.as_chunks::<16>();
    let rest = rows.split_at_checked(at);
    match rest {
        Some((_, [[a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p], ..])) => {
            [u32::from_le_bytes([*a, *b, *c, *d]), u32::from_le_bytes([*e, *f, *g, *h]), u32::from_le_bytes([*i, *j, *k, *l]), u32::from_le_bytes([*m, *n, *o, *p])]
        }
        _ => [0; 4],
    }
}
