//! 状態の記憶の x87 の部分 ([`X87`] から終わりまで) と参照実行器の x87 の状態の受け渡し。

use super::{X87, X87_C1, X87_C1_A, X87_C1_B, X87_CONTROL, X87_EMPTY, X87_IP, X87_LEN, X87_STATUS, X87_TOP, long_at, word_at};

/// x87 の部分の中の位置。
///
/// # 契約
/// - 拒む: `offset` が x87 の部分より前なら `None`
/// - 後: 状態の記憶の `offset` の、x87 の部分の初めからの位置
///
/// 篩型で絞らない: 位置はどの値でも (前なら None)
#[flux_rs::spec(fn(u32) -> Option<usize>)]
fn x87_at(offset: u32) -> Option<usize> {
    usize::try_from(offset.checked_sub(X87)?).ok()
}

/// 状態の記憶の x87 の部分 ([`X87`] から終わりまで) の初めの内容。
///
/// # 契約
/// - 後: 物理的なレジスタ (16 バイトごとに仮数と符号・指数)、TOP、空きの印、状態語の持つビット、制御語、FIP を書き、遅延した C1 は 0 (C1 は状態語のビット) @test(x87_state_round_trips_through_the_state_memory)
///
/// 篩型で絞らない: 状態の値はどの値でも (バイト列に並べるだけ)
#[must_use]
#[flux_rs::spec(fn(&sake_cpu::Cpu) -> [u8; _])]
pub fn encode_x87(cpu: &sake_cpu::Cpu) -> [u8; X87_LEN] {
    let mut bytes = [0u8; X87_LEN];
    let parts = cpu.fpu.parts();
    for (slot, value) in bytes.as_chunks_mut::<16>().0.iter_mut().zip(parts.regs) {
        if let Some(target) = slot.get_mut(..8) {
            target.copy_from_slice(&value.significand.to_le_bytes());
        }
        if let Some(target) = slot.get_mut(8..10) {
            target.copy_from_slice(&value.sign_exponent.to_le_bytes());
        }
    }
    let words = [(X87_TOP, u32::from(parts.top)), (X87_EMPTY, u32::from(parts.empty)), (X87_STATUS, u32::from(parts.status)), (X87_CONTROL, u32::from(parts.control)), (X87_IP, parts.last_ip)];
    for (offset, value) in words {
        if let Some(target) = x87_at(offset).and_then(|at| bytes.get_mut(at..at.checked_add(4)?)) {
            target.copy_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// 状態の記憶の x87 の部分を `cpu` へ戻す。遅延した C1 があれば参照実行器の丸めで作る ([`sake_cpu::fpu::LazyC1::up`])。
///
/// # 契約
/// - 拒む: `bytes` が X87_LEN バイトより短いか、遅延した C1 の番号を知らなければ `None` (`cpu` は変えない)
/// - 後: 物理的なレジスタ・TOP・空きの印・状態語 (遅延した C1 は作る)・制御語・FIP を `cpu` へ戻す (FOP・FDP はそのまま) @test(x87_state_round_trips_through_the_state_memory)
/// - 変える: cpu
///
/// 篩型で絞らない: 切れ端はどの長さでも (足りなければ None)
#[flux_rs::spec(fn(&[u8], &mut sake_cpu::Cpu) -> Option<()>)]
pub fn decode_x87(bytes: &[u8], cpu: &mut sake_cpu::Cpu) -> Option<()> {
    let bytes = bytes.get(..X87_LEN)?;
    let word = |offset: u32| word_at(bytes, x87_at(offset)?);
    let long = |offset: u32| long_at(bytes, x87_at(offset)?);
    let mut regs = [sake_cpu::f80::F80::ZERO; 8];
    for (index, value) in (0u32..).zip(regs.iter_mut()) {
        let at = X87.saturating_add(index.saturating_mul(16));
        *value = sake_cpu::f80::F80 { significand: long(at)?, sign_exponent: u16::try_from(word(at.saturating_add(8))? & 0xFFFF).ok()? };
    }
    let mut status = u16::try_from(word(X87_STATUS)? & 0xFFFF).ok()?;
    match word(X87_C1)? {
        0 => {}
        code => {
            let up = sake_cpu::fpu::LazyC1::from_code(code)?.up(long(X87_C1_A)?, long(X87_C1_B)?);
            status = if up { status | sake_cpu::fpu::C1 } else { status & !sake_cpu::fpu::C1 };
        }
    }
    let parts = sake_cpu::fpu::Parts {
        regs,
        empty: u8::try_from(word(X87_EMPTY)? & 0xFF).ok()?,
        top: u8::try_from(word(X87_TOP)? & 7).ok()?,
        status,
        control: u16::try_from(word(X87_CONTROL)? & 0xFFFF).ok()?,
        last_ip: word(X87_IP)?,
    };
    cpu.fpu.set_parts(parts);
    Some(())
}
