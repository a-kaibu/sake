//! OS が例外の CONTEXT に書く x87 の像: FNSAVE の 32 ビットの形 (FloatSave) と FXSAVE の形
//! (ExtendedRegisters の 512 バイト)。
//!
//! FXSAVE の形は FXSAVE の命令と同じ並び (制御語、状態語、縮めたタグ、FOP、FIP、FCS、FDP、FDS、MXCSR、
//! MXCSR_MASK、16 バイトごとの ST(0) から ST(7)、16 バイトごとの XMM0 から XMM7)。

use crate::exec::x87::env::{IMAGE_BYTES, image, load_image};
use crate::fpu::Fpu;
use crate::inst::x87::Layout;

/// FNSAVE の 32 ビットの形の像のバイト数。
pub const SAVE_BYTES: usize = IMAGE_BYTES;
/// FXSAVE の形の像のバイト数。
pub const FX_BYTES: usize = 512;
pub use crate::sse::{MXCSR_INIT as MXCSR, MXCSR_MASK};
use crate::sse::Sse;
/// 32 ビットのコードの FXSAVE が書くバイト数 (XMM7 の欄の終わりまで。64 ビットモードだけの XMM8 から XMM15 の欄と、
/// 予約・ソフトウェアの使う欄は書かない)。
pub const FX_WRITTEN: usize = FX_XMM + 8 * FX_REG;
/// FXSAVE の形の欄の位置。
const FX_CONTROL: usize = 0;
const FX_STATUS: usize = 2;
const FX_TAGS: usize = 4;
const FX_OPCODE: usize = 6;
const FX_IP: usize = 8;
const FX_DATA: usize = 16;
const FX_MXCSR: usize = 24;
const FX_MXCSR_MASK: usize = 28;
const FX_REGS: usize = 32;
/// FXSAVE の形の一つのレジスタの欄の幅。
const FX_REG: usize = 16;

/// XMM0 の欄。
const FX_XMM: usize = 160;
// FXSAVE の形の ST(7) の欄は XMM の欄の前で終わる。
const _: () = assert!(FX_REGS + 8 * FX_REG == FX_XMM);

/// FNSAVE の 32 ビットの形の像 (環境の 28 バイトと ST(0) から ST(7) の 80 バイト)。
///
/// # 契約
/// - 後: FNSAVE が書くのと同じ 108 バイト (予約の上位 16 ビットは 1、FCS・FDS は 0) @test(a_saved_context_restores_the_same_fpu)
///
/// 篩型で絞らない: x87 のどの状態も 108 バイトの像に写すだけで、入力にも出力の長さにも更に絞る整数は無い
#[must_use]
#[flux_rs::spec(fn(&Fpu) -> [u8; _])]
pub fn saved(fpu: &Fpu) -> [u8; SAVE_BYTES] {
    image(fpu, Layout::Bits32).0
}

/// FNSAVE の 32 ビットの形の像を読み込む (FRSTOR)。
///
/// # 契約
/// - 後: 像の環境と ST(0) から ST(7) を読み込んだ x87 @test(a_saved_context_restores_the_same_fpu)
/// - 変える: fpu
///
/// 篩型で絞らない: FNSAVE の像の 108 バイトはどの並びも読み込む
#[flux_rs::spec(fn(&mut Fpu, &[u8; _]))]
pub fn restore(fpu: &mut Fpu, bytes: &[u8; SAVE_BYTES]) {
    load_image(fpu, bytes, Layout::Bits32);
}

/// `bytes` の `at` バイト目に `value` を書く。
///
/// # 契約
/// - 前: `at` から `value` の終わりまでが `bytes` の中 @flux
/// - 後: `at` から `value` のバイトを書いた
/// - 変える: bytes
#[flux_rs::spec(fn(bytes: &mut [u8][@len], at: usize[@pos], value: &[u8][@n]) requires pos + n <= len)]
fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    if let Some(slot) = bytes.get_mut(at..at.saturating_add(value.len())) {
        slot.copy_from_slice(value);
    }
}

/// `bytes` の `at` バイト目から `N` バイト (範囲の外は 0)。
///
/// # 契約
/// - 前: `at` から `N` バイトが `bytes` の中 @flux
/// - 後: `at` からの `N` バイト
#[flux_rs::spec(fn(bytes: &[u8][@len], at: usize[@pos]) -> [u8; N] requires pos + N <= len)]
fn take<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes.get(at..at.saturating_add(N)).and_then(|slice| <[u8; N]>::try_from(slice).ok()).unwrap_or([0; N])
}

/// 欄 `slot` の先頭から `value` のバイトを書く (欄より長い分は書かない)。
///
/// # 契約
/// - 後: `slot` の先頭から、`slot` と `value` の短い方の長さだけ `value` のバイトを写した
/// - 変える: slot
///
/// 篩型で絞らない: 短い方の長さだけ写すので、どの長さの組でも受け付ける
#[flux_rs::spec(fn(&mut [u8], &[u8]))]
fn fill(slot: &mut [u8], value: &[u8]) {
    for (byte, from) in slot.iter_mut().zip(value) {
        *byte = *from;
    }
}

/// 欄 `slot` の先頭の `N` バイト (欄が短ければ残りは 0)。
///
/// # 契約
/// - 後: `slot` の先頭の `N` バイト (足りない分は 0)
///
/// 篩型で絞らない: 欄はどの長さでも読む (足りない分を 0 にするので長さの前提は無い)
#[flux_rs::spec(fn(&[u8]) -> [u8; N])]
fn leading<const N: usize>(slot: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    fill(&mut out, slot);
    out
}

/// FXSAVE の形の像。
///
/// # 契約
/// - 後: x87 の制御語・状態語・縮めたタグ (空きでない物理的なレジスタのビットが 1)・FOP・FIP・FDP、MXCSR と MXCSR_MASK、ST(0) から ST(7)、XMM0 から XMM7 を置き、他は 0 @test(a_saved_context_restores_the_same_fpu)
///
/// 篩型で絞らない: x87・SSE のどの状態も 512 バイトの像に写すだけで、入力にも出力の長さにも更に絞る整数は無い
#[must_use]
#[flux_rs::spec(fn(&Fpu, &Sse) -> [u8; _])]
pub fn fx_saved(fpu: &Fpu, sse: &Sse) -> [u8; FX_BYTES] {
    let mut out = [0u8; FX_BYTES];
    put(&mut out, FX_CONTROL, &fpu.control().to_le_bytes());
    put(&mut out, FX_STATUS, &fpu.status().to_le_bytes());
    let tags = fpu.tags();
    let mut abridged = 0u8;
    for at in 0u8..8 {
        if tags.wrapping_shr(u32::from(at).wrapping_mul(2)) & 3 != 3 {
            abridged |= 1u8.wrapping_shl(u32::from(at));
        }
    }
    put(&mut out, FX_TAGS, &[abridged]);
    put(&mut out, FX_OPCODE, &(fpu.last_opcode & 0x7FF).to_le_bytes());
    put(&mut out, FX_IP, &fpu.last_ip.to_le_bytes());
    put(&mut out, FX_DATA, &fpu.last_data.to_le_bytes());
    put(&mut out, FX_MXCSR, &sse.mxcsr().to_le_bytes());
    put(&mut out, FX_MXCSR_MASK, &MXCSR_MASK.to_le_bytes());
    // ST(0) から ST(7) の欄 (16 バイトずつ、下位 10 バイトに値) と XMM0 から XMM7 の欄 (16 バイトずつ)。
    if let Some(area) = out.get_mut(FX_REGS..FX_XMM) {
        for (slot, value) in area.as_chunks_mut::<FX_REG>().0.iter_mut().zip(fpu.stack()) {
            fill(slot, &value.to_bytes());
        }
    }
    if let Some(area) = out.get_mut(FX_XMM..FX_WRITTEN) {
        for (slot, value) in area.as_chunks_mut::<FX_REG>().0.iter_mut().zip(sse.xmm) {
            fill(slot, &value.to_le_bytes());
        }
    }
    out
}

/// FXSAVE の形の像を読み込む (FXRSTOR)。
///
/// # 契約
/// - 拒む: MXCSR の予約のビットが立っていれば、その値の `ReservedMxcsr` (#GP。何も変えない)
/// - 後: 制御語・状態語・FOP・FIP・FDP と ST(0) から ST(7) を読み、縮めたタグのビットが 0 の物理的なレジスタを空きにし、MXCSR と XMM0 から XMM7 を読む @test(a_saved_context_restores_the_same_fpu)
/// - 変える: fpu, sse
/// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_fpu)
///
/// 篩型で絞らない: 512 バイトの像のどの並びも読もうとし、予約の MXCSR だけを結果で拒む (バイトの中身は篩型に出せない)
#[flux_rs::spec(fn(&mut Fpu, &mut Sse, &[u8; _]) -> Result<(), crate::sse::ReservedMxcsr>)]
pub fn fx_restore(fpu: &mut Fpu, sse: &mut Sse, bytes: &[u8; FX_BYTES]) -> Result<(), crate::sse::ReservedMxcsr> {
    let mut restored = *sse;
    restored.set_mxcsr(u32::from_le_bytes(take(bytes, FX_MXCSR)))?;
    if let Some(area) = bytes.get(FX_XMM..FX_WRITTEN) {
        for (value, slot) in restored.xmm.iter_mut().zip(area.as_chunks::<FX_REG>().0) {
            *value = u128::from_le_bytes(*slot);
        }
    }
    *sse = restored;
    fpu.set_control(u16::from_le_bytes(take(bytes, FX_CONTROL)));
    fpu.set_status(u16::from_le_bytes(take(bytes, FX_STATUS)));
    fpu.last_opcode = u16::from_le_bytes(take(bytes, FX_OPCODE)) & 0x7FF;
    fpu.last_ip = u32::from_le_bytes(take(bytes, FX_IP));
    fpu.last_data = u32::from_le_bytes(take(bytes, FX_DATA));
    if let Some(area) = bytes.get(FX_REGS..FX_XMM) {
        let mut stack = fpu.stack();
        for (value, slot) in stack.iter_mut().zip(area.as_chunks::<FX_REG>().0) {
            *value = crate::f80::F80::from_bytes(leading(slot));
        }
        fpu.set_stack(stack);
    }
    let [abridged] = take::<1>(bytes, FX_TAGS);
    let mut tags = 0u16;
    for at in 0u8..8 {
        if abridged & 1u8.wrapping_shl(u32::from(at)) == 0 {
            tags |= 3u16.wrapping_shl(u32::from(at).wrapping_mul(2));
        }
    }
    fpu.set_tags(tags);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::f80::F80;
    use proptest::prelude::*;

    prop_compose! {
        /// 制御語・状態語・空きの印・8 つのレジスタの中身・FIP・FOP・FDP を選んだ x87。
        fn any_fpu()(control: u16, status: u16, empty: u8, regs: [[u8; 10]; 8], ip: u32, opcode: u16, data: u32) -> Fpu {
            let mut fpu = Fpu::INIT;
            fpu.set_status(status);
            for (i, bytes) in (0u8..8).zip(regs) {
                fpu.set_st(i, F80::from_bytes(bytes));
            }
            let mut tags = 0u16;
            for at in 0u8..8 {
                if empty & 1u8.wrapping_shl(u32::from(at)) != 0 {
                    tags |= 3u16.wrapping_shl(u32::from(at).wrapping_mul(2));
                }
            }
            fpu.set_tags(tags);
            fpu.set_control(control);
            fpu.last_ip = ip;
            fpu.last_opcode = opcode & 0x7FF;
            fpu.last_data = data;
            fpu
        }
    }

    proptest! {
        /// FNSAVE の形の像も FXSAVE の形の像も、読み戻せば同じ x87 になる。FXSAVE の形は MXCSR の電源投入の
        /// 値と書けるビットを置き、縮めたタグは空きでない物理的なレジスタのビットが 1。
        #[test]
        fn a_saved_context_restores_the_same_fpu(fpu in any_fpu(), xmm: [u128; 8], mxcsr in 0u32..0x1_0000, reserved in 1u32..0x1_0000) {
            let mut back = Fpu::INIT;
            restore(&mut back, &saved(&fpu));
            prop_assert_eq!(back, fpu);
            let mut sse = Sse::INIT;
            sse.xmm = xmm;
            prop_assert_eq!(sse.set_mxcsr(mxcsr), Ok(()));
            let image = fx_saved(&fpu, &sse);
            let mut back = Fpu::INIT;
            let mut sse_back = Sse::INIT;
            prop_assert_eq!(fx_restore(&mut back, &mut sse_back, &image), Ok(()));
            prop_assert_eq!(back, fpu);
            prop_assert_eq!(sse_back, sse);
            prop_assert_eq!(take::<4>(&image, FX_MXCSR), mxcsr.to_le_bytes());
            // MXCSR の予約のビットが立った像は読まない (何も変えない)。
            let mut bad = image;
            if let Some(field) = bad.get_mut(FX_MXCSR..FX_MXCSR + 4) {
                field.copy_from_slice(&(mxcsr | reserved << 16).to_le_bytes());
            }
            let mut untouched = Fpu::INIT;
            let mut sse_untouched = Sse::INIT;
            prop_assert_eq!(fx_restore(&mut untouched, &mut sse_untouched, &bad), Err(crate::sse::ReservedMxcsr(mxcsr | reserved << 16)));
            prop_assert_eq!((untouched, sse_untouched), (Fpu::INIT, Sse::INIT));
            prop_assert_eq!(take::<4>(&image, FX_MXCSR_MASK), MXCSR_MASK.to_le_bytes());
            let [abridged] = take::<1>(&image, FX_TAGS);
            for at in 0u8..8 {
                let empty = fpu.tags().wrapping_shr(u32::from(at).wrapping_mul(2)) & 3 == 3;
                prop_assert_eq!(abridged & 1u8.wrapping_shl(u32::from(at)) == 0, empty);
            }
            prop_assert!(image.get(FX_WRITTEN..).is_some_and(|rest| rest.iter().all(|byte| *byte == 0)));
        }
    }
}
