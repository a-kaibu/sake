//! 64 ビットモードの FXSAVE の 512 バイトの像 (OS が例外の文脈に書く形も同じ)。
//!
//! 並びは sake-cpu の 32 ビットの像と同じで、XMM7 の後に XMM8 から XMM15 が続く。REX.W つきの形は、FIP と FDP を、
//! セグメントの欄を使わずに 64 ビットで持つ。

pub use sake_cpu::context::FX_BYTES;
use sake_num::{Absent, OrAbsent as _};
use sake_cpu::context::{fx_restore, fx_saved};
use sake_cpu::sse::{Mxcsr, ReservedMxcsr, Sse};

use crate::state::{Cpu, High, XmmReg, high32, Vector};

/// 書くバイト数 (XMM15 の欄の終わりまで。予約とソフトウェアの使う欄は書かない)。
pub const WRITTEN: usize = XMM + 16 * 16;
/// 64 ビットの FIP の欄。
const IP: usize = 8;
/// 64 ビットの FDP の欄。
const DATA: usize = 16;
/// XMM0 の欄。
const XMM: usize = 160;

/// XMM0 から XMM7 と MXCSR を持つ 32 ビットの SSE の状態。
fn low_half(cpu: &Cpu) -> Sse {
    let mut sse = Sse::INIT;
    for (number, value) in (0u8..8).zip(&mut sse.xmm) {
        *value = cpu.xmm(XmmReg::from_bits(number));
    }
    sse.set_mxcsr_bits(cpu.mxcsr.bits());
    sse
}

/// FXSAVE の像。
///
/// # 契約
/// - 後: x87・MXCSR・XMM0 から XMM15 の像。`wide` なら FIP・FDP は 64 ビット、でなければ下の 32 ビットだけ。他は 0 @test(a_saved_context_restores_the_same_state)
#[must_use]
pub fn saved(cpu: &Cpu, wide: bool) -> [u8; FX_BYTES] {
    let mut image = fx_saved(&cpu.fpu, &low_half(cpu));
    if let Some(area) = image.get_mut(XMM..WRITTEN) {
        for (number, slot) in (0u8..16).zip(area.as_chunks_mut::<16>().0) {
            *slot = cpu.xmm(XmmReg::from_bits(number)).to_le_bytes();
        }
    }
    if wide {
        for (at, half) in [(IP, cpu.fpu_high.ip), (DATA, cpu.fpu_high.data)] {
            if let Some(slot) = image.get_mut(at..).and_then(|rest| rest.get_mut(4..8)) {
                slot.copy_from_slice(&half.to_le_bytes());
            }
        }
    }
    image
}

/// FXSAVE の像を読み込む (FXRSTOR)。
///
/// # 契約
/// - 拒む: MXCSR の予約のビットが立っていれば、その値の `ReservedMxcsr`
/// - 後: x87・MXCSR・XMM0 から XMM15 を像の値にした。`wide` なら FIP はビット 47 を上へ広げた値、FDP は像のまま、でなければ上の 32 ビットは 0 @test(a_saved_context_restores_the_same_state)
/// - 失敗: 何も変えない @test(a_saved_context_restores_the_same_state)
#[flux_rs::spec(fn(&mut Cpu, &[u8; _], bool) -> Result<(), ReservedMxcsr>)]
pub fn restore(cpu: &mut Cpu, image: &[u8; FX_BYTES], wide: bool) -> Result<(), ReservedMxcsr> {
    let mut vector = cpu.vector();
    restore_vector(&mut vector, image, wide)?;
    cpu.adopt_vector(&vector);
    Ok(())
}

/// [`restore`] を、ベクトルと x87 の状態の写しへ行う。
pub(crate) fn restore_vector(cpu: &mut Vector, image: &[u8; FX_BYTES], wide: bool) -> Result<(), ReservedMxcsr> {
    let (mut fpu, mut sse) = (cpu.fpu, Sse::INIT);
    match fx_restore(&mut fpu, &mut sse, image) {
        Ok(()) => {}
        Err(reserved) => return Err(reserved),
    }
    (cpu.fpu, cpu.mxcsr) = (fpu, Mxcsr::from_bits(sse.mxcsr_bits()));
    if let Some(area) = image.get(XMM..WRITTEN) {
        for (number, slot) in (0u8..16).zip(area.as_chunks::<16>().0) {
            cpu.set_xmm(XmmReg::from_bits(number), u128::from_le_bytes(*slot));
        }
    }
    let field = |at: usize| {
        let value = image.get(at..).and_then(|rest| rest.first_chunk::<8>()).map(|bytes| i64::from_le_bytes(*bytes)).absent(Absent::PastEnd, 0);
        if wide { value } else { 0 }
    };
    // CPU は、載せる FIP を正準にする (番地の最も上のビット 47 を上へ広げる)。FDP はそのまま載せる (Intel の CPU で確かめた)。
    cpu.fpu_high = High { ip: high32((field(IP) << 16 >> 16).cast_unsigned()), data: high32(field(DATA).cast_unsigned()) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_cpu::alu::low32;
    use proptest::prelude::*;

    proptest! {
        /// 像を読み戻せば同じ状態になり、REX.W の無い形だけが FIP・FDP の上の半分を失う。
        #[test]
        fn a_saved_context_restores_the_same_state(xmm: [u128; 16], mxcsr: u16, reserved in 1u16.., ip: u64, data: u64, wide: bool) {
            let mut cpu = Cpu::new(0);
            for (number, value) in (0u8..16).zip(xmm) {
                cpu.set_xmm(XmmReg::from_bits(number), value);
            }
            cpu.mxcsr = Mxcsr::from_bits(mxcsr);
            let ip = (ip.cast_signed() << 16 >> 16).cast_unsigned();
            (cpu.fpu.last_ip, cpu.fpu.last_data) = (low32(ip), low32(data));
            cpu.fpu_high = High { ip: high32(ip), data: high32(data) };
            let image = saved(&cpu, wide);
            prop_assert!(image.get(WRITTEN..).is_some_and(|rest| rest.iter().all(|byte| *byte == 0)));
            let mut back = Cpu::new(0);
            prop_assert_eq!(restore(&mut back, &image, wide), Ok(()));
            if !wide {
                cpu.fpu_high = High::ZERO;
            }
            prop_assert_eq!(back, cpu);
            // MXCSR の予約のビットが立った像は読まない (何も変えない)。
            let mut bad = image;
            if let Some(field) = bad.get_mut(26..28) {
                field.copy_from_slice(&reserved.to_le_bytes());
            }
            prop_assert!(restore(&mut back, &bad, wide).is_err());
            prop_assert_eq!(back, cpu);
        }
    }
}
