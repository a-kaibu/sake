//! 16 ビットの実行器から見た CPU の外: ゲストのメモリと、セレクターの表。

use sake_cpu::Width;
use sake_cpu::exec::{Bus, MemFault};
use sake_cpu::segmented::{Exception, Mode, SegReg, Segment, World};
use sake_win16_core::segment::loaded;

use crate::mem::Memory;
use crate::win::Windows;

/// 16 ビットのタスクの CPU の外。
pub(crate) struct World16<'a, 'm> {
    pub(crate) memory: Memory<'m>,
    pub(crate) win: &'a Windows,
}

impl Bus for World16<'_, '_> {
    /// `addr` からのバイト。
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.memory.load(addr, out)
    }

    /// `addr` からのバイト。
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.memory.fetch(addr, out)
    }

    /// `addr` から `data` が並ぶ。
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.memory.store(addr, data)
    }
}

impl World for World16<'_, '_> {
    /// 利用者。
    fn mode(&self) -> Mode {
        Mode::User
    }

    /// [`loaded`] のセグメント。
    #[flux_rs::spec(fn(&mut Self, SegReg, u16, Segment) -> Result<Segment, Exception>)]
    fn select(&mut self, reg: SegReg, selector: u16, _now: Segment) -> Result<Segment, Exception> {
        loaded(reg, selector, self.win.descriptor(selector))
    }

    /// 何もつながっていない口の値 (全ての桁が 1)。
    #[flux_rs::spec(fn(&mut Self, u16, Width) -> u32)]
    fn input(&mut self, _port: u16, width: Width) -> u32 {
        width.mask()
    }

    /// 何も起きない。
    #[flux_rs::spec(fn(&mut Self, u16, Width, u32))]
    fn output(&mut self, _port: u16, _width: Width, _value: u32) {}
}
