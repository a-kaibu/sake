//! セグメントを通したメモリの読み書きと、オペランド。

use super::*;

impl<W: World> Run<'_, W> {
    /// セグメント `reg` の位置 `offset` から `len` バイトの線形番地 (命令の前のセグメントで決める)。
    #[flux_rs::spec(fn(&Self, SegReg, offset: u32, len: u32, touch: Touch) -> Result<u32, Stop>)]
    pub(super) const fn linear(&self, reg: SegReg, offset: u32, len: u32, touch: Touch) -> Result<u32, Stop> {
        match self.old.segments.get(reg).linear(offset, len, touch) {
            Some(linear) => Ok(linear),
            None => Err(Stop::Exception(violation(reg))),
        }
    }

    /// 幅 `width` の値を読む。
    #[flux_rs::spec(fn(&mut Self, SegReg, offset: u32, Width) -> Result<u32, Stop>)]
    pub(super) fn load(&mut self, reg: SegReg, offset: u32, width: Width) -> Result<u32, Stop> {
        let linear = self.linear(reg, offset, width.bytes(), Touch::Read)?;
        load_value(self.world, width, linear).map_err(Stop::Memory)
    }

    /// 幅 `width` の値を書く。
    #[flux_rs::spec(fn(&mut Self, SegReg, offset: u32, Width, u32) -> Result<(), Stop>)]
    pub(super) fn store(&mut self, reg: SegReg, offset: u32, width: Width, value: u32) -> Result<(), Stop> {
        let linear = self.linear(reg, offset, width.bytes(), Touch::Write)?;
        let bytes = value.to_le_bytes();
        let data = match width {
            Width::W8 => &bytes[..1],
            Width::W16 => &bytes[..2],
            Width::W32 => &bytes[..],
        };
        self.world.store(linear, data).map_err(Stop::Memory)
    }

    /// 場所の値を読む。
    #[flux_rs::spec(fn(&mut Self, Width, Place) -> Result<u32, Stop>)]
    pub(super) fn read(&mut self, width: Width, place: Place) -> Result<u32, Stop> {
        match place {
            Place::Reg(reg) => Ok(self.old.cpu.part(reg)),
            Place::Mem(mem) => self.load(self.segment, offset_of(&self.old.cpu.regs, mem), width),
        }
    }

    /// 場所へ書く。メモリの番地は `self.regs` の今の値で求める (POP は SP を進めた後の値)。
    #[flux_rs::spec(fn(&mut Self, Width, Place, u32) -> Result<(), Stop>)]
    pub(super) fn write(&mut self, width: Width, place: Place, value: u32) -> Result<(), Stop> {
        match place {
            Place::Reg(reg) => {
                self.regs.set_part(reg, value);
                Ok(())
            }
            Place::Mem(mem) => self.store(self.segment, offset_of(&self.regs, mem), width, value),
        }
    }

    /// 遠いポインタ (幅 `width` の位置、その後に 16 ビットのセレクター) を読む。
    #[flux_rs::spec(fn(&mut Self, Width, MemRef) -> Result<(u16, u32), Stop>)]
    pub(super) fn far_pointer(&mut self, width: Width, mem: MemRef) -> Result<(u16, u32), Stop> {
        let at = offset_of(&self.old.cpu.regs, mem);
        let offset = self.load(self.segment, at, width)?;
        // 二つ目の位置も番地の幅で回る。
        let selector = self.load(self.segment, at.wrapping_add(width.bytes()) & mem.addr.mask(), Width::W16)?;
        Ok((crate::u32_to_u16(selector), offset))
    }
}
