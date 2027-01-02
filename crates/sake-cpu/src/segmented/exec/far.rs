//! 分岐と、セグメントをまたぐ移動。

use super::*;

impl<W: World> Run<'_, W> {
    /// 同じセグメントの中の位置へ移る。
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<(), Stop>)]
    pub(super) const fn jump(&mut self, offset: u32) -> Result<(), Stop> {
        if self.segments.cs.linear(Reach { offset, len: 1 }, Access::Execute).is_none() {
            return Err(Stop::Exception(Exception::Protection(0)));
        }
        self.regs.eip = offset;
        Ok(())
    }

    /// セグメントをまたいで移る。
    #[flux_rs::spec(fn(&mut Self, u16, u32) -> Result<(), Stop>)]
    pub(super) fn transfer(&mut self, selector: u16, offset: u32) -> Result<(), Stop> {
        self.select(SegReg::Cs, selector)?;
        self.jump(offset)
    }

    /// セグメントのレジスタへ読み込む。
    #[flux_rs::spec(fn(&mut Self, SegReg, u16) -> Result<(), Stop>)]
    pub(super) fn select(&mut self, reg: SegReg, selector: u16) -> Result<(), Stop> {
        let now = *self.old.segments.get(reg);
        let segment = self.world.select(reg, selector, now).map_err(Stop::Exception)?;
        self.segments.set(reg, segment);
        Ok(())
    }

    /// 分岐先の位置。
    #[flux_rs::spec(fn(&mut Self, Width, Target) -> Result<u32, Stop>)]
    pub(super) fn target(&mut self, width: Width, target: Target) -> Result<u32, Stop> {
        match target {
            Target::Direct(offset) => Ok(offset),
            Target::Indirect(place) => self.read(width, place),
        }
    }

    /// 同じセグメントの中の位置を呼び出す。
    #[flux_rs::spec(fn(&mut Self, Width, u32) -> Result<(), Stop>)]
    pub(super) fn call_near(&mut self, width: Width, offset: u32) -> Result<(), Stop> {
        let back = self.regs.eip;
        self.jump(offset)?;
        self.push(width, back)
    }

    /// セグメントをまたぐ分岐先の (セレクター、位置)。
    #[flux_rs::spec(fn(&mut Self, Width, FarTarget) -> Result<(u16, u32), Stop>)]
    pub(super) fn far_target(&mut self, width: Width, target: FarTarget) -> Result<(u16, u32), Stop> {
        match target {
            FarTarget::Direct { selector, offset } => Ok((selector, offset)),
            FarTarget::Indirect(mem) => self.far_pointer(width, mem),
        }
    }

    /// 呼び出し先を確かめてから、戻る番地を積んで移る。
    #[flux_rs::spec(fn(&mut Self, Width, u16, u32) -> Result<(), Stop>)]
    pub(super) fn call_far(&mut self, width: Width, selector: u16, offset: u32) -> Result<(), Stop> {
        let back = self.regs.eip;
        self.transfer(selector, offset)?;
        self.push(width, crate::u16_to_u32(self.old.segments.cs.selector))?;
        self.push(width, back)
    }

    /// 積んである位置とセレクターへ戻る。
    pub(super) fn return_far(&mut self, width: Width) -> Result<(), Stop> {
        let offset = self.pop(width)?;
        let selector = self.pop(width)?;
        self.transfer(crate::u32_to_u16(selector), offset)
    }
}
