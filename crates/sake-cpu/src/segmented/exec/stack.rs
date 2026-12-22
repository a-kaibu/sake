//! スタックの命令。スタックの位置は SS の既定の幅 (SP か ESP) で動き、16 ビットなら ESP の上位を保つ。

use super::*;

impl<W: World> Run<'_, W> {
    /// スタックの位置のレジスタ `reg` (SP か BP) の、SS の幅の部分。
    ///
    /// # 契約
    /// - 後: SS の幅が 32 ビットなら `reg` の全体、16 ビットなら下位 16 ビット
    pub(super) const fn pointer(&self, reg: Reg) -> RegRef {
        self.old.segments.ss.size.reg(reg)
    }

    /// 位置 `at` を SS の幅で `delta` だけ動かす。
    ///
    /// # 契約
    /// - 後: `at` + `delta` (SS の幅で回る)
    ///
    /// 篩型で絞らない: 位置は SS の幅で回る値で、添字には使わない
    #[flux_rs::spec(fn(&Self, u32, u32) -> u32)]
    pub(super) const fn moved(&self, at: u32, delta: u32) -> u32 {
        at.wrapping_add(delta) & self.old.segments.ss.size.mask()
    }

    /// 値を積む。
    ///
    /// # 契約
    /// - 拒む: 上限の外なら #SS(0)、メモリの失敗
    /// - 後: SP を幅だけ減らし、そこへ `value` の下位を書いた
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 値はビットの並びで、添字には使わない
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Result<(), Stop>)]
    pub(super) fn push(&mut self, width: Width, value: u32) -> Result<(), Stop> {
        let sp = self.pointer(Reg::Esp);
        let at = self.moved(self.regs.part(sp), width.bytes().wrapping_neg());
        self.store(SegReg::Ss, at, width, value)?;
        self.regs.set_part(sp, at);
        Ok(())
    }

    /// 値を下ろす。
    ///
    /// # 契約
    /// - 拒む: 上限の外なら #SS(0)、メモリの失敗
    /// - 後: SP の指す値を返し、SP を幅だけ増やした
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 値はビットの並びで、添字には使わない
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
    ///
    /// # 契約
    /// - 後: SP が `bytes` だけ増えた (SS の幅で回る)
    /// - 変える: self.regs
    ///
    /// 篩型で絞らない: 数は命令の即値の全ての値で、SP は幅で回る
    #[flux_rs::spec(fn(&mut Self, u16))]
    pub(super) fn drop_arguments(&mut self, bytes: u16) {
        let sp = self.pointer(Reg::Esp);
        self.regs.set_part(sp, self.moved(self.regs.part(sp), crate::u16_to_u32(bytes)));
    }

    /// PUSHA。
    ///
    /// # 契約
    /// - 拒む: 積む場所が上限の外なら #SS(0)、メモリの失敗
    /// - 後: AX・CX・DX・BX・命令の前の SP・BP・SI・DI の順に積んだ
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.regs, self.world — 失敗の前に積んだ分。step は写しを捨てる
    pub(super) fn push_all(&mut self, width: Width) -> Result<(), Stop> {
        for reg in Reg::ALL {
            self.push(width, self.old.cpu.reg(reg))?;
        }
        Ok(())
    }

    /// POPA。
    ///
    /// # 契約
    /// - 拒む: 上限の外なら #SS(0)、メモリの失敗
    /// - 後: DI・SI・BP・(捨てる)・BX・DX・CX・AX の順に下ろした
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.regs, self.world — 途中まで下ろした写し。step は写しを捨てる
    pub(super) fn pop_all(&mut self, width: Width) -> Result<(), Stop> {
        for reg in [Reg::Edi, Reg::Esi, Reg::Ebp, Reg::Esp, Reg::Ebx, Reg::Edx, Reg::Ecx, Reg::Eax] {
            let value = self.pop(width)?;
            if reg != Reg::Esp {
                self.regs.set_part(RegRef::low(width, reg), value);
            }
        }
        Ok(())
    }

    /// ENTER。
    ///
    /// # 契約
    /// - 拒む: 積む場所か、外側の枠を読む場所が上限の外なら #SS(0)、メモリの失敗
    /// - 後: BP を積み、`level` 段の外側の枠の番地を積み、BP を新しい枠、SP を `size` だけ下にした
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.regs, self.world — 失敗の前に積んだ分。step は写しを捨てる
    ///
    /// 篩型で絞らない: 大きさと深さは命令の値 (深さは解読が 31 までにする)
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
    ///
    /// # 契約
    /// - 拒む: 上限の外なら #SS(0)、メモリの失敗
    /// - 後: SP を BP にし、BP を下ろした
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.regs, self.world — 途中の写し。step は写しを捨てる
    pub(super) fn leave(&mut self, width: Width) -> Result<(), Stop> {
        let bp = self.old.cpu.part(self.pointer(Reg::Ebp));
        let sp = self.pointer(Reg::Esp);
        self.regs.set_part(sp, bp);
        let value = self.pop(width)?;
        self.regs.set_part(RegRef::low(width, Reg::Ebp), value);
        Ok(())
    }

    /// 下ろした値をフラグに入れる。実モードは IF・IOPL・NT も変え、利用者のコードは変えない。
    ///
    /// # 契約
    /// - 後: 幅 `width` の `value` を、今の形で変えられるビットだけフラグに入れた
    /// - 変える: self.regs
    ///
    /// 篩型で絞らない: スタックから戻すビット列は任意
    #[flux_rs::spec(fn(&mut Self, Width, u32))]
    pub(super) fn restore_flags(&mut self, width: Width, value: u32) {
        let flags = self.old.cpu.flags;
        let value = match width {
            Width::W8 | Width::W16 => flags.word_popped(value),
            Width::W32 => value,
        };
        let popped = flags.popped(value);
        self.regs.flags = match self.world.mode() {
            Mode::Real => popped.with(Flags::IF, value).with(Flags::IOPL, value).with(Flags::NT, value),
            Mode::User => popped,
        };
    }
}
