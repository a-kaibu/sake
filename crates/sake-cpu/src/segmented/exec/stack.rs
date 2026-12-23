//! スタックの命令。スタックの位置は SS の既定の幅 (SP か ESP) で動き、16 ビットなら ESP の上位を保つ。

use super::*;

impl<W: World> Run<'_, W> {
    /// スタックの位置のレジスタ `reg` (SP か BP) の、SS の幅の部分。
    pub(super) const fn pointer(&self, reg: Reg) -> RegRef {
        self.old.segments.ss.size.reg(reg)
    }

    /// 位置 `at` を SS の幅で `delta` だけ動かす。
    #[flux_rs::spec(fn(&Self, u32, u32) -> u32)]
    pub(super) const fn moved(&self, at: u32, delta: u32) -> u32 {
        at.wrapping_add(delta) & self.old.segments.ss.size.mask()
    }

    /// 値を積む。
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Result<(), Stop>)]
    pub(super) fn push(&mut self, width: Width, value: u32) -> Result<(), Stop> {
        let sp = self.pointer(Reg::Esp);
        let at = self.moved(self.regs.part(sp), width.bytes().wrapping_neg());
        self.store(SegReg::Ss, at, width, value)?;
        self.regs.set_part(sp, at);
        Ok(())
    }

    /// 値を下ろす。
    #[flux_rs::spec(fn(&mut Self, Width) -> Result<u32, Stop>)]
    pub(super) fn pop(&mut self, width: Width) -> Result<u32, Stop> {
        let sp = self.pointer(Reg::Esp);
        let at = self.regs.part(sp);
        let value = self.load(SegReg::Ss, at, width)?;
        self.regs.set_part(sp, self.moved(at, width.bytes()));
        Ok(value)
    }

    /// セレクターを積む。
    ///
    /// # 契約
    /// - 拒む: 上限の外なら #SS(0)、メモリの失敗
    /// - 後: SP を幅だけ減らし、そこへ 16 ビットのセレクターを書いた (幅が 32 ビットでも、上の 16 ビットのメモリには触れない) @test(real_mode_records_match_the_80386)
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: セレクターは 16 ビットの全ての値
    #[flux_rs::spec(fn(&mut Self, Width, u16) -> Result<(), Stop>)]
    pub(super) fn push_selector(&mut self, width: Width, selector: u16) -> Result<(), Stop> {
        let sp = self.pointer(Reg::Esp);
        let at = self.moved(self.regs.part(sp), width.bytes().wrapping_neg());
        self.store(SegReg::Ss, at, Width::W16, crate::u16_to_u32(selector))?;
        self.regs.set_part(sp, at);
        Ok(())
    }

    /// セレクターを下ろす。
    ///
    /// # 契約
    /// - 拒む: 上限の外なら #SS(0)、メモリの失敗
    /// - 後: SP の指す 16 ビットを返し、SP を幅だけ増やした (幅が 32 ビットでも、上の 16 ビットのメモリには触れない) @test(real_mode_records_match_the_80386)
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: セレクターは 16 ビットの全ての値
    #[flux_rs::spec(fn(&mut Self, Width) -> Result<u16, Stop>)]
    pub(super) fn pop_selector(&mut self, width: Width) -> Result<u16, Stop> {
        let sp = self.pointer(Reg::Esp);
        let at = self.regs.part(sp);
        let selector = self.load(SegReg::Ss, at, Width::W16)?;
        self.regs.set_part(sp, self.moved(at, width.bytes()));
        Ok(crate::u32_to_u16(selector))
    }

    /// 引数を捨てる: SP を `bytes` だけ増やす。
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub(super) fn drop_arguments(&mut self, bytes: u16) {
        let sp = self.pointer(Reg::Esp);
        self.regs.set_part(sp, self.moved(self.regs.part(sp), crate::u16_to_u32(bytes)));
    }

    /// PUSHA。
    pub(super) fn push_all(&mut self, width: Width) -> Result<(), Stop> {
        for reg in Reg::ALL {
            self.push(width, self.old.cpu.reg(reg))?;
        }
        Ok(())
    }

    /// POPA。
    pub(super) fn pop_all(&mut self, width: Width) -> Result<(), Stop> {
        for reg in Reg::STACKED {
            let value = self.pop(width)?;
            if reg != Reg::Esp {
                self.regs.set_part(RegRef::low(width, reg), value);
            }
        }
        Ok(())
    }

    /// ENTER。
    #[flux_rs::spec(fn(&mut Self, Width, size: u16, level: u8) -> Result<(), Stop>)]
    pub(super) fn enter(&mut self, width: Width, size: u16, level: u8) -> Result<(), Stop> {
        self.push(width, self.old.cpu.reg(Reg::Ebp))?;
        let frame = self.regs.reg(Reg::Esp);
        if level > 0 {
            let mut outer = self.old.cpu.part(self.pointer(Reg::Ebp));
            for _ in 1..level {
                outer = self.moved(outer, width.bytes().wrapping_neg());
                let value = self.load(SegReg::Ss, outer, width)?;
                self.push(width, value)?;
            }
            self.push(width, frame)?;
        }
        self.regs.set_part(RegRef::low(width, Reg::Ebp), frame);
        let sp = self.pointer(Reg::Esp);
        self.regs.set_part(sp, self.moved(self.regs.part(sp), crate::u16_to_u32(size).wrapping_neg()));
        Ok(())
    }

    /// LEAVE。
    pub(super) fn leave(&mut self, width: Width) -> Result<(), Stop> {
        let bp = self.old.cpu.part(self.pointer(Reg::Ebp));
        let sp = self.pointer(Reg::Esp);
        self.regs.set_part(sp, bp);
        let value = self.pop(width)?;
        self.regs.set_part(RegRef::low(width, Reg::Ebp), value);
        Ok(())
    }

    /// 下ろした値をフラグに入れる。実モードは IF・IOPL も変え、利用者のコードは変えない (NT はどちらも変える)。
    #[flux_rs::spec(fn(&mut Self, Width, u32))]
    pub(super) fn restore_flags(&mut self, width: Width, value: u32) {
        let flags = self.old.cpu.flags;
        let value = match width {
            Width::W8 | Width::W16 => flags.word_popped(value),
            Width::W32 => value,
        };
        let popped = flags.popped(value);
        self.regs.flags = match self.world.mode() {
            Mode::Real => popped.with(Flags::IF, value).with(Flags::IOPL, value),
            Mode::User => popped,
        };
    }
}
