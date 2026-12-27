//! x86 の CONTEXT (0x2CC バイト): 例外の配送がハンドラに渡すスレッドの状態と、続けるときに読み戻す
//! 状態 (NtContinue)。
//!
//! 並び: ContextFlags、Dr0-Dr3・Dr6・Dr7、FloatSave (FNSAVE の形の 108 バイトと Cr0NpxState)、
//! SegGs・SegFs・SegEs・SegDs、Edi・Esi・Ebx・Edx・Ecx・Eax、Ebp・Eip・SegCs・EFlags・Esp・SegSs、
//! ExtendedRegisters (FXSAVE の形の 512 バイト)。セレクタは 64 ビットの Windows の 32 ビットの
//! プロセス (WOW64) の値 (guest/seh.golden)。FloatSave は FNSAVE の形だが、制御語・状態語・タグ語と
//! データのセレクタの欄の上位 16 ビットは 0 (FNSAVE の予約の 1 ではない)。続けるときは、拡張の部分が
//! あれば FloatSave を読まない (guest/seh.golden の wait: ハンドラが FloatSave の状態語を書き換えても
//! 状態語は変わらない)。

use sake::win::kernel32::seh::context::{CONTROL, EXTENDED, FLOAT_SAVE, INTEGERS, SEGMENTS};

/// ContextFlags の CONTEXT_i386 (x86 の CONTEXT の印)。
pub const CONTEXT_I386: u32 = 0x0001_0000;

const DEBUG: usize = 4;

/// GetThreadContext が書く拡張の部分の終わり (XMM7 の後。FXSAVE の形の残りの予約の欄は書かない、guest/suspend.golden)。
const EXTENDED_WRITTEN: usize = 0x1EC;

/// ContextFlags の一つの部分の旗 `flag` (CONTEXT_i386 を除いたビット) の欄の範囲 (GetThreadContext が書く所)。
///
/// # 契約
/// - 拒む: 制御 1・整数 2・セグメント 4・x87 8・デバッグ 0x10・拡張 0x20 の他は `None`
/// - 後: その部分の始めと終わりの位置 (guest/suspend.golden の written) @kani(context_part_ranges)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[must_use]
pub const fn part(flag: u32) -> Option<(usize, usize)> {
    match flag {
        1 => Some((CONTROL, EXTENDED)),
        2 => Some((INTEGERS, CONTROL)),
        4 => Some((SEGMENTS, INTEGERS)),
        8 => Some((FLOAT_SAVE, SEGMENTS)),
        0x10 => Some((DEBUG, FLOAT_SAVE)),
        0x20 => Some((EXTENDED, EXTENDED_WRITTEN)),
        _ => None,
    }
}
