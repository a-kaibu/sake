//! 試験のメモリ・記述子・口。

use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::inst::AddrSize;
use sake_cpu::segmented::{Exception, Mode, Rights, SegReg, Segment, World, select_real};
use sake_cpu::Width;

/// 線形番地 0 から 0x4_0000 のメモリ。0x3_0000 から先は書けない。
pub struct Machine {
    /// 中身。
    pub bytes: Vec<u8>,
    /// CPU の動く形。
    pub mode: Mode,
    /// 口への読み書き (口、値、書いたか)。
    pub ports: Vec<(u16, u32, bool)>,
}

pub const READ_ONLY: usize = 0x3_0000;
/// コードのセレクター。
pub const CODE: u16 = 0x1000;
/// スタックのセレクター。
pub const STACK: u16 = 0x2000;

/// 利用者のコードの試験の記述子: 16 ビットのコード、32 ビットのコード、短いデータ、不在のセグメント。
pub const CODE16: u16 = 0x0F;
pub const CODE32: u16 = 0x17;
pub const SHORT_DATA: u16 = 0x1F;
pub const ABSENT: u16 = 0x27;

impl Machine {
    /// `code` をコードのセレクターの先頭に置いたメモリ。
    pub fn new(mode: Mode, code: &[u8]) -> Machine {
        let mut bytes = vec![0; 0x4_0000];
        bytes[0x1_0000..0x1_0000 + code.len()].copy_from_slice(code);
        Machine { bytes, mode, ports: Vec::new() }
    }

    fn range(&self, addr: u32, len: usize, access: Access) -> Result<core::ops::Range<usize>, MemFault> {
        let start = usize::try_from(addr).unwrap();
        if start + len > self.bytes.len() {
            return Err(MemFault { addr, access, cause: Cause::NotPresent });
        }
        if access == Access::Write && start + len > READ_ONLY {
            return Err(MemFault { addr, access, cause: Cause::Protection });
        }
        Ok(start..start + len)
    }

    /// 番地 `addr` の 16 ビット。
    pub fn word(&self, addr: usize) -> u16 {
        u16::from_le_bytes([self.bytes[addr], self.bytes[addr + 1]])
    }
}

impl Bus for Machine {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(&self.bytes[self.range(addr, out.len(), Access::Read)?]);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(&self.bytes[self.range(addr, out.len(), Access::Execute)?]);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = self.range(addr, data.len(), Access::Write)?;
        self.bytes[range].copy_from_slice(data);
        Ok(())
    }
}

impl World for Machine {
    fn mode(&self) -> Mode {
        self.mode
    }

    fn select(&mut self, _: SegReg, selector: u16, now: Segment) -> Result<Segment, Exception> {
        let make = |base, limit, size, rights| Ok(Segment { selector, base, limit, size, rights });
        match (self.mode, selector) {
            (Mode::Real, _) => Ok(select_real(selector, now)),
            (Mode::User, CODE16) => make(0x1_0000, 0xFFFF, AddrSize::A16, Rights::Code { readable: true }),
            (Mode::User, CODE32) => make(0x1_0000, 0xFFFF, AddrSize::A32, Rights::Code { readable: true }),
            (Mode::User, SHORT_DATA) => make(0x2_0000, 0x0F, AddrSize::A16, Rights::Data { writable: true, down: false }),
            (Mode::User, ABSENT) => Err(Exception::NotPresent(ABSENT & !3)),
            (Mode::User, _) => Err(Exception::Protection(selector & !3)),
        }
    }

    fn input(&mut self, port: u16, width: Width) -> u32 {
        self.ports.push((port, 0, false));
        0x1234_5678 & width.mask()
    }

    fn output(&mut self, port: u16, _: Width, value: u32) {
        self.ports.push((port, value, true));
    }
}
