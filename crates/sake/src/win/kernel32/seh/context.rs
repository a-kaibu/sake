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

use sake_cpu::context::{FX_BYTES, SAVE_BYTES, fx_saved, restore, saved};
use sake_cpu::{Cpu, Flags, Reg};

/// CONTEXT のバイト数。
pub(super) const CONTEXT_BYTES: u32 = 0x2CC;
/// 例外の配送が書く ContextFlags (CONTEXT_i386 に制御・整数・セグメント・x87・デバッグ・拡張の全て)。
pub(super) const CONTEXT_FLAGS: u32 = 0x0001_007F;
/// ContextFlags の CONTEXT_i386 (x86 の CONTEXT の印)。
pub(in crate::win::kernel32) const CONTEXT_I386: u32 = 0x0001_0000;
/// ContextFlags の部分。
const CONTEXT_CONTROL: u32 = 0x0001_0001;
const CONTEXT_INTEGER: u32 = 0x0001_0002;
const CONTEXT_FLOATING_POINT: u32 = 0x0001_0008;
const CONTEXT_EXTENDED_REGISTERS: u32 = 0x0001_0020;
/// セレクタ (WOW64): CS、SS・DS・ES・GS、FS。
const SEG_CS: u32 = 0x23;
const SEG_DATA: u32 = 0x2B;
const SEG_FS: u32 = 0x53;
/// 欄の位置。
const FLOAT_SAVE: usize = 0x1C;
/// FloatSave の中で、上位 16 ビットを 0 にする欄 (制御語、状態語、タグ語、データのセレクタ)。
const FLOAT_WORDS: [usize; 4] = [0, 4, 8, 24];
const CR0_NPX: usize = 0x88;
const DEBUG: usize = 4;
const SEGMENTS: usize = 0x8C;
const INTEGERS: usize = 0x9C;
const CONTROL: usize = 0xB4;
pub(super) const EXTENDED: usize = 0xCC;
/// GetThreadContext が書く拡張の部分の終わり (XMM7 の後。FXSAVE の形の残りの予約の欄は書かない、guest/suspend.golden)。
const EXTENDED_WRITTEN: usize = 0x1EC;
/// ゲストが書ける EFLAGS のビット (Windows の EFLAGS_USER_SANITIZE)。割り込みの許しは常に立てる。
const USER_FLAGS: u32 = 0x003F_4DD7;
const INTERRUPTS: u32 = 0x200;

// 欄の並びが CONTEXT の大きさで終わる。
const _: () = assert!(FLOAT_SAVE + SAVE_BYTES == CR0_NPX);
const _: () = assert!(EXTENDED + FX_BYTES == 0x2CC);

/// 整数のレジスタの CONTEXT の並び (Edi から Eax)。
const INTEGER_ORDER: [Reg; 6] = [Reg::Edi, Reg::Esi, Reg::Ebx, Reg::Edx, Reg::Ecx, Reg::Eax];

/// ContextFlags の一つの部分の旗 `flag` (CONTEXT_i386 を除いたビット) の欄の範囲 (GetThreadContext が書く所)。
///
/// # 契約
/// - 拒む: 制御 1・整数 2・セグメント 4・x87 8・デバッグ 0x10・拡張 0x20 の他は `None`
/// - 後: その部分の始めと終わりの位置 (guest/suspend.golden の written) @kani(context_part_ranges)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<(usize, usize)>)]
pub(in crate::win::kernel32) const fn part(flag: u32) -> Option<(usize, usize)> {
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

/// `bytes` の `at` バイト目に語を書く。
///
/// # 契約
/// - 後: 範囲の中なら `at` からの 4 バイトが `value`
/// - 変える: bytes
///
/// 篩型で絞らない: 位置はどの値でも (範囲の外は書かない — パニックしない)
#[flux_rs::spec(fn(&mut [u8], usize, u32))]
fn put(bytes: &mut [u8], at: usize, value: u32) {
    if let Some(slot) = bytes.get_mut(at..at.saturating_add(4)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

/// `bytes` の `at` バイト目の語 (範囲の外は 0)。
///
/// # 契約
/// - 後: `at` からの 4 バイトの値。範囲の外なら 0
///
/// 篩型で絞らない: 位置はどの値でも (範囲の外は 0 — パニックしない)
#[flux_rs::spec(fn(&[u8], usize) -> u32)]
fn word(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at.saturating_add(4)).and_then(|slice| <[u8; 4]>::try_from(slice).ok()).map_or(0, u32::from_le_bytes)
}

/// スレッドの状態 `cpu` を、EIP を `eip` にした CONTEXT。
///
/// # 契約
/// - 後: ContextFlags が CONTEXT_FLAGS、デバッグレジスタが 0、x87 が FNSAVE (語の欄の上位 16 ビットは 0) と FXSAVE の形、セレクタが WOW64 の値、汎用レジスタと EFLAGS が `cpu`、EIP が `eip` の CONTEXT @test(sake::guests seh::the_default_host_matches_windows) @test(a_context_round_trips_the_thread_state)
///
/// 篩型で絞らない: 番地はどの値でも (状態を並べるだけ)
#[flux_rs::spec(fn(&Cpu, u32) -> [u8; 716])]
pub(in crate::win::kernel32) fn encode(cpu: &Cpu, eip: u32) -> [u8; 716] {
    let mut out = [0u8; 0x2CC];
    put(&mut out, 0, CONTEXT_FLAGS);
    if let Some(slot) = out.get_mut(FLOAT_SAVE..CR0_NPX) {
        slot.copy_from_slice(&saved(&cpu.fpu));
    }
    for at in FLOAT_WORDS {
        let field = FLOAT_SAVE.saturating_add(at);
        let low = word(&out, field) & 0xFFFF;
        put(&mut out, field, low);
    }
    for (at, value) in [SEG_DATA, SEG_FS, SEG_DATA, SEG_DATA].into_iter().enumerate() {
        put(&mut out, SEGMENTS.saturating_add(at.saturating_mul(4)), value);
    }
    for (at, reg) in INTEGER_ORDER.into_iter().enumerate() {
        put(&mut out, INTEGERS.saturating_add(at.saturating_mul(4)), cpu.reg(reg));
    }
    let control = [cpu.reg(Reg::Ebp), eip, SEG_CS, cpu.flags.bits(), cpu.reg(Reg::Esp), SEG_DATA];
    for (at, value) in control.into_iter().enumerate() {
        put(&mut out, CONTROL.saturating_add(at.saturating_mul(4)), value);
    }
    if let Some(slot) = out.get_mut(EXTENDED..) {
        slot.copy_from_slice(&fx_saved(&cpu.fpu, &cpu.sse));
    }
    out
}

/// CONTEXT `bytes` を、その ContextFlags の部分だけスレッドの状態 `cpu` へ読み戻す (NtContinue)。
/// 拡張の部分の MXCSR に予約のビットが立っていれば、拡張の部分 (x87・MXCSR・XMM) は読まずに `None` を返す
/// (Windows 実機は、その CONTEXT のまま読みのアクセス違反を上げる。guest/sse.golden の xm.resume_reserved)。
///
/// # 契約
/// - 拒む: 拡張の部分の MXCSR に予約のビットが立っていれば、拡張の部分を読まずに `None` (制御と整数の部分は読み戻す)
/// - 後: 制御の部分 (EBP・EIP・EFLAGS をゲストが書けるビットに割り込みの許しを立てて・ESP)、整数の部分、拡張の部分 (FXSAVE の形の x87・MXCSR・XMM)、拡張の部分が無ければ x87 の部分 (FNSAVE の形) を読み戻す。セグメントとデバッグの部分は読まない @test(sake::guests seh::the_default_host_matches_windows) @test(a_context_round_trips_the_thread_state) @test(sake::guests sse::the_default_host_matches_windows)
/// - 変える: cpu
/// - 失敗: 変えうる cpu — 制御と整数の部分は読み戻したまま
#[must_use]
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&mut Cpu, &[u8; 716]) -> Option<()>)]
pub(super) fn decode(cpu: &mut Cpu, bytes: &[u8; 716]) -> Option<()> {
    let flags = word(bytes, 0);
    if flags & CONTEXT_CONTROL == CONTEXT_CONTROL {
        cpu.set_reg(Reg::Ebp, word(bytes, CONTROL));
        cpu.eip = word(bytes, CONTROL.saturating_add(4));
        cpu.flags = Flags::from_bits(word(bytes, CONTROL.saturating_add(12)) & USER_FLAGS | INTERRUPTS);
        cpu.set_reg(Reg::Esp, word(bytes, CONTROL.saturating_add(16)));
    }
    if flags & CONTEXT_INTEGER == CONTEXT_INTEGER {
        for (at, reg) in INTEGER_ORDER.into_iter().enumerate() {
            cpu.set_reg(reg, word(bytes, INTEGERS.saturating_add(at.saturating_mul(4))));
        }
    }
    if flags & CONTEXT_EXTENDED_REGISTERS == CONTEXT_EXTENDED_REGISTERS {
        if let Some(Ok(image)) = bytes.get(EXTENDED..).map(<[u8; FX_BYTES]>::try_from) {
            match cpu.fx_restore(&image) {
                Ok(()) => {}
                Err(_) => return None,
            }
        }
    } else if flags & CONTEXT_FLOATING_POINT == CONTEXT_FLOATING_POINT
        && let Some(Ok(image)) = bytes.get(FLOAT_SAVE..CR0_NPX).map(<[u8; SAVE_BYTES]>::try_from)
    {
        restore(&mut cpu.fpu, &image);
    }
    Some(())
}
