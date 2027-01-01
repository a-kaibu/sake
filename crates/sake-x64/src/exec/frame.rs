//! セグメントに依る命令: XLAT、ENTER、セレクタの読み書き。

use sake_cpu::segmented::SegReg;
use sake_isa::{Addr64, Bus};

use super::{Ctx, Done, Exit, Segment, reach, segment_base};
use sake_cpu::inst::Seg;
use crate::inst::{AddrSize, MemRef, Place, SelectorMove, Stack};
use crate::state::{Reg, RegRef, SegmentLoad, Width};

/// 累算器。
const ACC: RegRef = RegRef::Low(Reg::Rax);

impl<B: Bus<Addr64>> Ctx<'_, B> {
    /// XLAT: セグメントの中の RBX+AL の番地の 1 バイトを AL に読む。
    pub(super) fn xlat(&mut self, seg: Seg, addr: AddrSize) -> Result<Done, Exit> {
        let al = self.old.part(Width::W8, ACC);
        let offset = self.old.reg(Reg::Rbx).wrapping_add(al) & addr.width().mask();
        let addr = reach(segment_base(self.old, seg).wrapping_add(offset), 1, Segment::Data)?;
        let value = self.load(Width::W8, addr)?;
        self.put(Width::W8, Place::Reg(ACC), value)
    }

    /// ENTER と、セグメントレジスタのセレクタの積み下ろし。
    pub(super) fn frame_stack(&mut self, op: Stack) -> Result<Done, Exit> {
        match op {
            Stack::Enter { width, size, level } => self.enter(width, size, level),
            Stack::PushSelector { width, src } => self.push_selector(width, src),
            Stack::PopSelector { width, dst } => self.pop_selector(width, dst),
            Stack::Push { .. } | Stack::Pop { .. } | Stack::Pushf { .. } | Stack::Popf { .. } | Stack::Leave { .. } => Ok(Done::NOTHING),
        }
    }

    /// ENTER。積む語は一つずつ書き、外の枠の番地はその都度読む (積んだ語を読み直す重なりも CPU と同じになる)。最後の RSP が
    /// 書けなければ、積んだ語を残して #PF になる。
    pub(super) fn enter(&mut self, width: Width, size: u16, level: u8) -> Result<Done, Exit> {
        let frame_register = RegRef::Low(Reg::Rbp);
        self.push_now(width, self.old.part(width, frame_register))?;
        let frame = self.next.reg(Reg::Rsp);
        if level > 0 {
            let mut outer = self.old.reg(Reg::Rbp);
            for _ in 1..level {
                outer = outer.wrapping_sub(u64::from(width.bytes()));
                let value = self.load(width, reach(outer, width.bytes(), Segment::Stack)?)?;
                self.push_now(width, value)?;
            }
            self.push_now(width, frame)?;
        }
        let bottom = self.next.reg(Reg::Rsp).wrapping_sub(u64::from(size));
        let addr = reach(bottom, 1, Segment::Stack)?;
        // CPU は書けるかだけを調べて書かない。読んだ値を書き戻すと同じになり、失敗は書き込みとして報せる。
        let mut byte = [0];
        self.bus.load(addr, &mut byte).map_err(|fault| Exit::Fault(fault.of_update()))?;
        self.bus.store(addr, &byte).map_err(Exit::Fault)?;
        self.next.set_part(width, frame_register, frame);
        self.next.set_reg(Reg::Rsp, bottom);
        Ok(Done::NOTHING)
    }

    /// 一語を積んで、すぐ書く。
    fn push_now(&mut self, width: Width, value: u64) -> Result<(), Exit> {
        self.push(width, value)?.write(self.bus)
    }

    /// PUSH FS・GS。セレクタを 0 で広げて幅 `width` で積む。
    pub(super) fn push_selector(&mut self, width: Width, src: SegReg) -> Result<Done, Exit> {
        let value = u64::from(self.old.selectors.get(src));
        Ok(Done::store(Some(self.push(width, value)?)))
    }

    /// POP FS・GS。Intel の CPU は幅が 64 でも 16 ビットだけを読み、RSP は幅の分だけ進める。値は読み込む所で OS に渡す
    /// (読み込めなければ RSP も変わらない)。
    pub(super) fn pop_selector(&mut self, width: Width, dst: SegReg) -> Result<Done, Exit> {
        let rsp = self.next.reg(Reg::Rsp);
        let value = self.load(Width::W16, reach(rsp, Width::W16.bytes(), Segment::Stack)?)?;
        self.next.set_reg(Reg::Rsp, rsp.wrapping_add(u64::from(width.bytes())));
        Err(self.load_selector(dst, value))
    }

    /// セレクタの MOV。
    pub(super) fn selector(&mut self, op: SelectorMove) -> Result<Done, Exit> {
        match op {
            SelectorMove::Store { width, dst, src } => {
                let value = u64::from(self.old.selectors.get(src));
                let width = match dst {
                    Place::Reg(_) => width,
                    Place::Mem(_) => Width::W16,
                };
                self.put(width, dst, value)
            }
            SelectorMove::Load { dst, src } => {
                let value = self.read(Width::W16, src)?;
                Err(self.load_selector(dst, value))
            }
            SelectorMove::LoadFar { dst, register, width, src } => {
                let offset = self.read(width, Place::Mem(src))?;
                let after = MemRef { disp: src.disp.wrapping_add(u64::from(width.bytes())), ..src };
                let [low, high, ..] = self.read(Width::W16, Place::Mem(after))?.to_le_bytes();
                let selector = u16::from_le_bytes([low, high]);
                Err(Exit::LoadSegment(SegmentLoad { dst, selector, next: self.next.rip, stack: self.next.reg(Reg::Rsp), register: Some((register, width, offset)) }))
            }
        }
    }

    /// 読んだ値の下の 16 ビットをセレクタとして、`dst` への読み込みで止まる理由。
    const fn load_selector(&self, dst: SegReg, value: u64) -> Exit {
        let [low, high, ..] = value.to_le_bytes();
        Exit::LoadSegment(SegmentLoad { dst, selector: u16::from_le_bytes([low, high]), next: self.next.rip, stack: self.next.reg(Reg::Rsp), register: None })
    }
}
