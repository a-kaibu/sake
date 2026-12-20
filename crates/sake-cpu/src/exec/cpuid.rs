//! CPUID の表。
//!
//! sake-cpu は実機の CPU を真似ず、実装した命令だけを機能として名乗る決まった表を返す。番号 0 は
//! 最大の番号 1 と製造者の名前 "sake-cpu x86"、番号 1 は family 6・model 0・stepping 0 と CLFLUSH の
//! 行の大きさ (EBX のビット 8 から 15、8 語 = 64 バイト)、機能の FPU (x87、EDX のビット 0)・CMOV (15)・
//! CLFSH (19)・MMX (23)・FXSR (24)・SSE (25)・SSE2 (26)。他の番号は Intel の CPU と同じく、最大の番号 (1) の表を
//! 返す。TSC・CX8 は実装していないので名乗らない (SDL 1.2 の SDL_GetCPUFeatures は、名乗った機能の
//! 命令だけを使う)。

/// 製造者の名前 (EBX・EDX・ECX の順の 12 バイト)。
const VENDOR: [u8; 12] = *b"sake-cpu x86";
/// 番号 1 の EAX: family 6、model 0、stepping 0。
const SIGNATURE: u32 = 0x0000_0600;
/// 番号 1 の EBX: CLFLUSH の行の大きさ (8 語)。
const CLFLUSH_LINE: u32 = 8 << 8;
/// 番号 1 の EDX: FPU・CMOV・CLFSH・MMX・FXSR・SSE・SSE2。
const FEATURES: u32 = 1 | 1 << 15 | 1 << 19 | 1 << 23 | 1 << 24 | 1 << 25 | 1 << 26;

/// 番号 `eax` の表 (EAX・EBX・ECX・EDX)。
///
/// # 契約
/// - 後: 番号 0 なら [1、製造者の名前の 3 語]、他は [family 6 の印、CLFLUSH の行の大きさ、0、FPU・CMOV・CLFSH・MMX・FXSR・SSE・SSE2] @test(cpuid_reports_only_the_implemented_features)
///
/// 篩型で絞らない: 番号は全ての値を受け付け (0 でなければ 1 の表)、表は決まった定数のビットの並び
#[must_use]
#[flux_rs::spec(fn(u32) -> [u32; 4])]
pub(crate) const fn leaf(eax: u32) -> [u32; 4] {
    if eax == 0 {
        let [a, b, c, d, e, f, g, h, i, j, k, l] = VENDOR;
        [1, u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([i, j, k, l]), u32::from_le_bytes([e, f, g, h])]
    } else {
        [SIGNATURE, CLFLUSH_LINE, 0, FEATURES]
    }
}
