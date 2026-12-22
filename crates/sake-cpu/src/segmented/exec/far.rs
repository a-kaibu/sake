//! 分岐と、セグメントをまたぐ移動。

use super::*;

impl<W: World> Run<'_, W> {
    /// 同じセグメントの中の位置へ移る。
    ///
    /// # 契約
    /// - 拒む: 位置が CS の上限の外なら #GP(0)
    /// - 後: EIP が `offset`
    /// - 変える: self.regs
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でもよく、上限の外は拒む
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Stop>)]
    pub(super) const fn jump(&mut self, offset: u32) -> Result<(), Stop> {
        if self.segments.cs.linear(offset, 1, Touch::Execute).is_none() {
            return Err(Stop::Exception(Exception::Protection(0)));
        }
        self.regs.eip = offset;
        Ok(())
    }

    /// セグメントをまたいで移る。
    ///
    /// # 契約
    /// - 拒む: セレクターを読み込めなければその例外、位置が新しい CS の上限の外なら #GP(0)
    /// - 後: CS が `selector` の中身、EIP が `offset`
    /// - 変える: self.regs, self.segments, self.world
    /// - 失敗: 変えうる self.segments, self.world — 位置を確かめる前の CS の写し。step は写しを捨てる
    ///
    /// 篩型で絞らない: 位置はどの値でもよく、上限の外は拒む
    #[flux_rs::spec(fn(&mut Self, u16, u32) -> Result<(), Stop>)]
    pub(super) fn transfer(&mut self, selector: u16, offset: u32) -> Result<(), Stop> {
        self.select(SegReg::Cs, selector)?;
        self.jump(offset)
    }

    /// セグメントのレジスタへ読み込む。
    ///
    /// # 契約
    /// - 拒む: 読み込めないセレクターなら、その例外
    /// - 後: `reg` が `selector` の中身
    /// - 変える: self.segments, self.world
    /// - 失敗: 変えうる self.world — 実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: セレクターは全ての値
    #[flux_rs::spec(fn(&mut Self, SegReg, u16) -> Result<(), Stop>)]
    pub(super) fn select(&mut self, reg: SegReg, selector: u16) -> Result<(), Stop> {
        let now = *self.old.segments.get(reg);
        let segment = self.world.select(reg, selector, now).map_err(Stop::Exception)?;
        self.segments.set(reg, segment);
        Ok(())
    }

    /// 分岐先の位置。
    ///
    /// # 契約
    /// - 拒む: 間接の分岐先を読めなければ、その理由
    /// - 後: 分岐先の位置 (間接なら幅 `width` の値)
    /// - 変える: self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: 位置はどの値でもよい
    #[flux_rs::spec(fn(&mut Self, Width, Target) -> Result<u32, Stop>)]
    pub(super) fn target(&mut self, width: Width, target: Target) -> Result<u32, Stop> {
        match target {
            Target::Direct(offset) => Ok(offset),
            Target::Indirect(place) => self.read(width, place),
        }
    }

    /// 同じセグメントの中の位置を呼び出す。
    ///
    /// # 契約
    /// - 拒む: 位置が CS の上限の外なら #GP(0)、戻る位置を積めなければその理由
    /// - 後: 次の命令の位置を積み、EIP が `offset`
    /// - 変える: self.regs, self.world
    /// - 失敗: 変えうる self.regs, self.world — 途中の写し。step は写しを捨てる
    ///
    /// 篩型で絞らない: 位置はどの値でもよく、上限の外は拒む
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Result<(), Stop>)]
    pub(super) fn call_near(&mut self, width: Width, offset: u32) -> Result<(), Stop> {
        let back = self.regs.eip;
        self.jump(offset)?;
        self.push(width, back)
    }

    /// セグメントをまたぐ分岐先の (セレクター、位置)。
    ///
    /// # 契約
    /// - 拒む: 間接の分岐先を読めなければ、その理由
    /// - 後: (セレクター、位置)
    /// - 変える: self.world
    /// - 失敗: 変えうる self.world — Bus の実装は失敗の理由を控えてよい
    ///
    /// 篩型で絞らない: セレクターと位置はどの値でもよい
    #[flux_rs::spec(fn(&mut Self, Width, FarTarget) -> Result<(u16, u32), Stop>)]
    pub(super) fn far_target(&mut self, width: Width, target: FarTarget) -> Result<(u16, u32), Stop> {
        match target {
            FarTarget::Direct { selector, offset } => Ok((selector, offset)),
            FarTarget::Indirect(mem) => self.far_pointer(width, mem),
        }
    }

    /// 呼び出し先を確かめてから、戻る番地を積んで移る。
    ///
    /// # 契約
    /// - 拒む: 呼び出し先へ移れないか、戻る番地を積めなければ、その理由
    /// - 後: CS と次の命令の位置を積み、`selector`:`offset` へ移った
    /// - 変える: self.regs, self.segments, self.world
    /// - 失敗: 変えうる self.regs, self.segments, self.world — 途中の写しと、失敗の前に積んだ分。step は写しを捨てる
    ///
    /// 篩型で絞らない: セレクターと位置はどの値でもよい
    #[flux_rs::spec(fn(&mut Self, Width, u16, u32) -> Result<(), Stop>)]
    pub(super) fn call_far(&mut self, width: Width, selector: u16, offset: u32) -> Result<(), Stop> {
        let back = self.regs.eip;
        self.transfer(selector, offset)?;
        self.push(width, crate::u16_to_u32(self.old.segments.cs.selector))?;
        self.push(width, back)
    }

    /// 積んである位置とセレクターへ戻る。
    ///
    /// # 契約
    /// - 拒む: スタックを読めないか、戻る先へ移れなければ、その理由
    /// - 後: 位置、セレクターの順に下ろして、そこへ移った
    /// - 変える: self.regs, self.segments, self.world
    /// - 失敗: 変えうる self.regs, self.segments, self.world — 途中の写し。step は写しを捨てる
    pub(super) fn return_far(&mut self, width: Width) -> Result<(), Stop> {
        let offset = self.pop(width)?;
        let selector = self.pop(width)?;
        self.transfer(crate::u32_to_u16(selector % 65_536), offset)
    }
}
