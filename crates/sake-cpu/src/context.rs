//! OS が例外の CONTEXT に書く x87 の像: FNSAVE の 32 ビットの形 (FloatSave) と FXSAVE の形
//! (ExtendedRegisters の 512 バイト)。
//!
//! この CPU は SSE を持たない (CPUID に FXSR・SSE の印が無い) ので、FXSAVE の形の MXCSR は電源投入の
//! 値のまま (0x1F80) で、XMM レジスタは 0。x87 の部分は FXSAVE と同じ並び (制御語、状態語、縮めたタグ、
//! FOP、FIP、FCS、FDP、FDS、MXCSR、MXCSR_MASK、16 バイトごとの ST(0) から ST(7))。

use crate::exec::x87::env::{IMAGE_BYTES, image, load_image};
use crate::fpu::Fpu;
use crate::inst::x87::Layout;

/// FNSAVE の 32 ビットの形の像のバイト数。
pub const SAVE_BYTES: usize = IMAGE_BYTES;
/// FXSAVE の形の像のバイト数。
pub const FX_BYTES: usize = 512;
/// SSE の制御と状態のレジスタの電源投入の値 (全ての例外を隠し、近い方へ丸める)。
pub const MXCSR: u32 = 0x1F80;
/// MXCSR の書けるビット (FXSAVE が書く MXCSR_MASK)。
pub const MXCSR_MASK: u32 = 0xFFFF;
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

// FXSAVE の形の ST(7) の欄は XMM の欄 (160 バイト目) の前で終わる。
const _: () = assert!(FX_REGS + 8 * FX_REG == 160);

/// FNSAVE の 32 ビットの形の像 (環境の 28 バイトと ST(0) から ST(7) の 80 バイト)。
///
/// # 契約
/// - 前: なし
/// - 後: FNSAVE が書くのと同じ 108 バイト (予約の上位 16 ビットは 1、FCS・FDS は 0) @test(a_saved_context_restores_the_same_fpu)
#[must_use]
pub fn saved(fpu: &Fpu) -> [u8; SAVE_BYTES] {
    image(fpu, Layout::Bits32).0
}

/// FNSAVE の 32 ビットの形の像を読み込む (FRSTOR)。
///
/// # 契約
/// - 前: なし
/// - 後: 像の環境と ST(0) から ST(7) を読み込んだ x87 @test(a_saved_context_restores_the_same_fpu)
/// - 変える: fpu
pub fn restore(fpu: &mut Fpu, bytes: &[u8; SAVE_BYTES]) {
    load_image(fpu, bytes, Layout::Bits32);
}

/// `bytes` の `at` バイト目に `value` を書く。
///
/// # 契約
/// - 前: なし
/// - 後: 範囲の中なら `at` から `value` のバイトを書いた (外なら何もしない)
/// - 変える: bytes
fn put(bytes: &mut [u8], at: usize, value: &[u8]) {
    if let Some(slot) = bytes.get_mut(at..at.saturating_add(value.len())) {
        slot.copy_from_slice(value);
    }
}

/// `bytes` の `at` バイト目から `N` バイト (範囲の外は 0)。
///
/// # 契約
/// - 前: なし
/// - 後: `at` からの `N` バイト。範囲の外なら全て 0
fn take<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes.get(at..at.saturating_add(N)).and_then(|slice| <[u8; N]>::try_from(slice).ok()).unwrap_or([0; N])
}

/// FXSAVE の形の像。
///
/// # 契約
/// - 前: なし
/// - 後: x87 の制御語・状態語・縮めたタグ (空きでない物理的なレジスタのビットが 1)・FOP・FIP・FDP、MXCSR と MXCSR_MASK、ST(0) から ST(7) を置き、他は 0 @test(a_saved_context_restores_the_same_fpu)
#[must_use]
pub fn fx_saved(fpu: &Fpu) -> [u8; FX_BYTES] {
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
    put(&mut out, FX_MXCSR, &MXCSR.to_le_bytes());
    put(&mut out, FX_MXCSR_MASK, &MXCSR_MASK.to_le_bytes());
    for i in 0u8..8 {
        put(&mut out, FX_REGS.saturating_add(usize::from(i).saturating_mul(FX_REG)), &fpu.raw(i).to_bytes());
    }
    out
}

/// FXSAVE の形の像の x87 の部分を読み込む (FXRSTOR)。MXCSR と XMM は持たないので読まない。
///
/// # 契約
/// - 前: なし
/// - 後: 制御語・状態語・FOP・FIP・FDP と ST(0) から ST(7) を読み、縮めたタグのビットが 0 の物理的なレジスタを空きにする @test(a_saved_context_restores_the_same_fpu)
/// - 変える: fpu
pub fn fx_restore(fpu: &mut Fpu, bytes: &[u8; FX_BYTES]) {
    fpu.set_control(u16::from_le_bytes(take(bytes, FX_CONTROL)));
    fpu.set_status(u16::from_le_bytes(take(bytes, FX_STATUS)));
    fpu.last_opcode = u16::from_le_bytes(take(bytes, FX_OPCODE)) & 0x7FF;
    fpu.last_ip = u32::from_le_bytes(take(bytes, FX_IP));
    fpu.last_data = u32::from_le_bytes(take(bytes, FX_DATA));
    for i in 0u8..8 {
        let value: [u8; 10] = take(bytes, FX_REGS.saturating_add(usize::from(i).saturating_mul(FX_REG)));
        fpu.set_st(i, crate::f80::F80::from_bytes(value));
    }
    let [abridged] = take::<1>(bytes, FX_TAGS);
    let mut tags = 0u16;
    for at in 0u8..8 {
        if abridged & 1u8.wrapping_shl(u32::from(at)) == 0 {
            tags |= 3u16.wrapping_shl(u32::from(at).wrapping_mul(2));
        }
    }
    fpu.set_tags(tags);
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
        fn a_saved_context_restores_the_same_fpu(fpu in any_fpu()) {
            let mut back = Fpu::INIT;
            restore(&mut back, &saved(&fpu));
            prop_assert_eq!(back, fpu);
            let image = fx_saved(&fpu);
            let mut back = Fpu::INIT;
            fx_restore(&mut back, &image);
            prop_assert_eq!(back, fpu);
            prop_assert_eq!(take::<4>(&image, FX_MXCSR), MXCSR.to_le_bytes());
            prop_assert_eq!(take::<4>(&image, FX_MXCSR_MASK), MXCSR_MASK.to_le_bytes());
            let [abridged] = take::<1>(&image, FX_TAGS);
            for at in 0u8..8 {
                let empty = fpu.tags().wrapping_shr(u32::from(at).wrapping_mul(2)) & 3 == 3;
                prop_assert_eq!(abridged & 1u8.wrapping_shl(u32::from(at)) == 0, empty);
            }
            prop_assert!(image.get(FX_REGS.saturating_add(8 * FX_REG)..).is_some_and(|rest| rest.iter().all(|byte| *byte == 0)));
        }
    }
}
