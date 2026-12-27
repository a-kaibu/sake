//! 命令の列と、始めの CPU の状態を作る。

use proptest::prelude::*;
use sake_cpu::decode::sse::Mandatory;
use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::{Cpu, Flags, Reg};

/// 命令の並びを置く番地。
pub(super) const CODE: u32 = 0x40_0000;

/// どの番地も読めるメモリ。書いていない番地の中身は番地から決まり、`refused` を超える番地の読み書きは失敗する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct World {
    pub(super) code: Vec<u8>,
    pub(super) written: Vec<(u32, u8)>,
    pub(super) touched: Vec<(Access, u32)>,
    pub(super) refused: bool,
}

impl World {
    pub(super) const fn new(code: Vec<u8>) -> World {
        World { code, written: Vec::new(), touched: Vec::new(), refused: false }
    }

    pub(super) fn byte(&self, addr: u32) -> u8 {
        if let Some((_, byte)) = self.written.iter().rev().find(|(at, _)| *at == addr) {
            return *byte;
        }
        let made = addr.wrapping_mul(0x9E37_79B1).to_be_bytes()[0];
        let Some(at) = addr.checked_sub(CODE) else { return made };
        usize::try_from(at).ok().and_then(|at| self.code.get(at).copied()).unwrap_or(made)
    }

    pub(super) fn touch(&mut self, access: Access, addr: u32, len: usize) -> Result<(), MemFault> {
        self.touched.push((access, addr));
        let end = u64::from(addr).saturating_add(u64::try_from(len).unwrap_or(u64::MAX));
        if self.refused && access != Access::Execute || end > 1 << 32 {
            return Err(MemFault { addr, access, cause: Cause::NotPresent });
        }
        Ok(())
    }

    pub(super) fn read(&self, addr: u32, out: &mut [u8]) {
        for (at, byte) in (addr..=u32::MAX).zip(out) {
            *byte = self.byte(at);
        }
    }
}

impl Bus for World {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.touch(Access::Read, addr, out.len())?;
        self.read(addr, out);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.touch(Access::Execute, addr, out.len())?;
        self.read(addr, out);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.touch(Access::Write, addr, data.len())?;
        self.written.extend((addr..=u32::MAX).zip(data.iter().copied()));
        Ok(())
    }
}

/// よく使う命令の先頭に寄せた、命令の並びのバイト。
pub(super) fn code() -> impl Strategy<Value = Vec<u8>> {
    let byte = prop_oneof![
        4 => any::<u8>(),
        2 => 0x00..0x40u8,
        1 => 0x40..0x60u8,
        2 => 0x80..0x90u8,
        1 => prop::sample::select(&[0x0Fu8, 0x66, 0xF2, 0xF3, 0xA4, 0xA5, 0xA6, 0xAB, 0xAC, 0xAE, 0xD8, 0xD9, 0xDC, 0xDD, 0xDE][..]),
    ];
    prop::collection::vec(byte, 40)
}

/// 二バイトの番号の、読んで書き戻す命令とその仲間に寄せた、命令一つのバイト。
pub(super) fn updating() -> impl Strategy<Value = Vec<u8>> {
    let opcode = prop::sample::select(&[0xA3u8, 0xAB, 0xB3, 0xBB, 0xBA, 0xA4, 0xAC, 0xB0, 0xB1, 0xC0, 0xC1, 0xC7][..]);
    (opcode, 0..8u8, 0..8u8, any::<[u8; 2]>()).prop_map(|(opcode, field, rm, [near, count])| vec![0x0F, opcode, 0x40 | field << 3 | rm, near, count, count])
}

/// 動きだす所の状態。
pub(super) fn start() -> impl Strategy<Value = Cpu> {
    let value = prop_oneof![3 => 0x1000..0x80_0000u32, 1 => 0..8u32, 1 => any::<u32>()];
    (prop::array::uniform8(value), any::<u32>()).prop_map(|(values, flags)| {
        let mut cpu = Cpu::new(CODE);
        for (reg, value) in Reg::ALL.into_iter().zip(values) {
            cpu.set_reg(reg, value);
        }
        cpu.flags = cpu.flags.popped(flags & !Flags::TF);
        cpu
    })
}

/// 接頭辞の無い、番地 `at` のメモリ一つを相手とする命令のバイト列。
pub(super) fn absolute(opcode: &[u8], field: u8, at: u32, rest: [u8; 4]) -> Vec<u8> {
    let mut bytes = opcode.to_vec();
    bytes.push(field << 3 | 5);
    bytes.extend(at.to_le_bytes());
    bytes.extend(rest);
    bytes
}

/// 接頭辞のバイト。
pub(super) const fn prefix_byte(prefix: Mandatory) -> Option<u8> {
    match prefix {
        Mandatory::None => None,
        Mandatory::Op => Some(0x66),
        Mandatory::Rep => Some(0xF3),
        Mandatory::Repne => Some(0xF2),
    }
}

pub(super) fn prefix() -> impl Strategy<Value = Mandatory> {
    prop::sample::select(&[Mandatory::None, Mandatory::Op, Mandatory::Rep, Mandatory::Repne][..])
}
