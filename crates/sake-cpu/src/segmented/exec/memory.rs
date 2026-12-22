//! セグメントを通したメモリの読み書きと、オペランド。

use super::*;

impl<W: World> Run<'_, W> {
    /// セグメント `reg` の位置 `offset` から `len` バイトの線形番地 (命令の前のセグメントで決める)。
    ///
    /// # 契約
    /// - 拒む: 上限・権利の違反なら、SS は #SS(0)、他は #GP(0)
    /// - 後: 線形番地
    ///
    /// 篩型で絞らない: 番地は 2^32 で回る値で、添字には使わない
    #[flux_rs::spec(fn(&Self, SegReg, offset: u32, len: u32, touch: Touch) -> Result<u32, Stop>)]
    pub(super) const fn linear(&self, reg: SegReg, offset: u32, len: u32, touch: Touch) -> Result<u32, Stop> {
        match self.old.segments.get(reg).linear(offset, len, touch) {
            Some(linear) => Ok(linear),
            None => Err(Stop::Exception(violation(reg))),
        }
    }

    /// 幅 `width` の値を読む。
    ///
    /// # 契約
    /// - 拒む: 上限・権利の違反か、メモリの失敗
    /// - 後: 位置 `offset` からの値 (小さい順)
    /// - 変える: self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字には使わない
    #[flux_rs::spec(fn(&mut Self, SegReg, offset: u32, Width) -> Result<u32, Stop>)]
    pub(super) fn load(&mut self, reg: SegReg, offset: u32, width: Width) -> Result<u32, Stop> {
        let linear = self.linear(reg, offset, width.bytes(), Touch::Read)?;
        load_value(self.world, width, linear).map_err(Stop::Memory)
    }

    /// 幅 `width` の値を書く。
    ///
    /// # 契約
    /// - 拒む: 上限・権利の違反か、メモリの失敗
    /// - 後: 位置 `offset` へ `value` の下位を書いた
    /// - 変える: self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 値はビットの並びで、添字には使わない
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
    ///
    /// # 契約
    /// - 拒む: メモリなら [`Run::load`] と同じ
    /// - 後: 命令の前の状態での、場所の幅 `width` の値
    /// - 変える: self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字には使わない
    #[flux_rs::spec(fn(&mut Self, Width, Place) -> Result<u32, Stop>)]
    pub(super) fn read(&mut self, width: Width, place: Place) -> Result<u32, Stop> {
        match place {
            Place::Reg(reg) => Ok(self.old.cpu.part(reg)),
            Place::Mem(mem) => self.load(self.segment, offset_of(&self.old.cpu.regs, mem), width),
        }
    }

    /// 場所へ書く。メモリの番地は `self.regs` の今の値で求める (POP は SP を進めた後の値)。
    ///
    /// # 契約
    /// - 拒む: メモリなら [`Run::store`] と同じ
    /// - 後: 場所の幅 `width` の部分が `value` の下位
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 値はビットの並びで、添字には使わない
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
    ///
    /// # 契約
    /// - 拒む: 上限・権利の違反か、メモリの失敗
    /// - 後: (セレクター、位置)
    /// - 変える: self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 読んだ値はビットの並びで、添字には使わない
    #[flux_rs::spec(fn(&mut Self, Width, MemRef) -> Result<(u16, u32), Stop>)]
    pub(super) fn far_pointer(&mut self, width: Width, mem: MemRef) -> Result<(u16, u32), Stop> {
        let at = offset_of(&self.old.cpu.regs, mem);
        let offset = self.load(self.segment, at, width)?;
        // 二つ目の位置も番地の幅で回る。
        let selector = self.load(self.segment, at.wrapping_add(width.bytes()) & mem.addr.mask(), Width::W16)?;
        Ok((crate::u32_to_u16(selector % 65_536), offset))
    }
}
