//! 幅やセグメントで形の変わる命令の作用。

use sake_isa::Operands;
use super::*;
use crate::alu::Update;

mod strings;

impl<W: World> Run<'_, W> {
    /// 特権の要る命令を許すか。
    fn privileged(&self) -> Result<(), Stop> {
        match self.world.mode() {
            Mode::Real => Ok(()),
            Mode::User => Err(Stop::Exception(Exception::Protection(0))),
        }
    }

    /// 口の番号。
    const fn port(&self, port: Port) -> u16 {
        match port {
            Port::Imm(port) => u16::from_le_bytes([port, 0]),
            Port::Dx => crate::u32_to_u16(self.old.cpu.regs.part(RegRef::low(Width::W16, Reg::Edx))),
        }
    }

    /// 口から読む。
    #[flux_rs::spec(fn(&mut Self, Port, Width) -> u32)]
    fn input(&mut self, port: Port, width: Width) -> u32 {
        let port = self.port(port);
        self.world.input(port, width)
    }

    /// 口へ書く。
    #[flux_rs::spec(fn(&mut Self, Port, Width, u32))]
    fn output(&mut self, port: Port, width: Width, value: u32) {
        let port = self.port(port);
        self.world.output(port, width, value);
    }

    /// BOUND。
    fn bound(&mut self, width: Width, index: RegRef, mem: MemRef) -> Result<(), Stop> {
        let segment = self.segment;
        let at = offset_of(&self.old.cpu.regs, mem);
        let lower = self.load(segment, at, width)?;
        let upper = self.load(segment, at.wrapping_add(width.bytes()) & mem.addr.mask(), width)?;
        let signed = |value: u32| width.sign_extend(value).cast_signed();
        let index = signed(self.old.cpu.part(index));
        if index < signed(lower) || index > signed(upper) { Err(Stop::Exception(Exception::Bound)) } else { Ok(()) }
    }

    /// 比べた結果 (`a` − `b`) のフラグを写しに書く。
    #[flux_rs::spec(fn(&mut Self, Width, u32, u32))]
    const fn compared(&mut self, width: Width, a: u32, b: u32) {
        self.regs.flags = alu::sub(width, Operands { a, b }, false).1.apply(self.regs.flags);
    }

    /// 同じ命令をもう一度行う。
    const fn rewind(&mut self) {
        self.regs.eip = self.old.cpu.regs.eip;
    }

    /// レジスタの写しを書く。
    #[flux_rs::spec(fn(&mut Self, RegRef, u32))]
    const fn put(&mut self, at: RegRef, value: u32) {
        self.regs.set_part(at, value);
    }

    /// 10 進の補正の結果を写しに書く。
    #[flux_rs::spec(fn(&mut Self, u32, Update))]
    const fn adjusted(&mut self, value: u32, update: Update) {
        self.regs.set_part(RegRef::accumulator(Width::W16), value);
        self.regs.flags = update.apply(self.regs.flags);
        self.undefined = update.undefined();
    }

    /// 割り込みの許可 (IF) を書く。
    #[flux_rs::spec(fn(&mut Self, u32))]
    const fn allow_interrupts(&mut self, value: u32) {
        self.regs.flags = self.regs.flags.with(Masked { mask: Flags::IF, value });
    }

    /// 命令 `op` の作用を写しに書く。
    pub(super) fn execute(&mut self, op: SegOp) -> Result<After, Stop> {
        match op {
            // 平らな命令は step が平らな実行器で動かす。
            SegOp::Flat(_) => {}
            SegOp::Bcd(op) => {
                let ax = RegRef::accumulator(Width::W16);
                match alu::bcd(op, self.old.cpu.part(ax), self.old.cpu.flags) {
                    Ok((value, update)) => self.adjusted(value, update),
                    Err(why) => return Err(Stop::Exception(Exception::Divide(why))),
                }
            }
            SegOp::Salc => {
                let al = if self.old.cpu.flags.any(Flags::CF) { 0xFF } else { 0 };
                self.put(RegRef::accumulator(Width::W8), al);
            }
            SegOp::Str { op, width, rep, addr } => self.string(op, width, rep, addr)?,
            SegOp::InStr { width, repeated, addr } => {
                self.privileged()?;
                self.each(repeated, addr, |run, si_di| {
                    let di = run.old.cpu.part(addr.reg(Reg::Edi));
                    // 口は読むだけで状態が変わるので、書けることを先に確かめる。
                    run.linear(SegReg::Es, di, width.bytes(), Access::Write)?;
                    let value = run.input(Port::Dx, width);
                    run.store(SegReg::Es, di, width, value)?;
                    si_di.advance(run, Reg::Edi, width);
                    Ok(true)
                })?;
            }
            SegOp::OutStr { width, repeated, addr } => {
                self.privileged()?;
                self.each(repeated, addr, |run, si_di| {
                    let value = run.load(run.segment, run.old.cpu.part(addr.reg(Reg::Esi)), width)?;
                    run.output(Port::Dx, width, value);
                    si_di.advance(run, Reg::Esi, width);
                    Ok(true)
                })?;
            }
            SegOp::In { width, port } => {
                self.privileged()?;
                let value = self.input(port, width);
                self.put(RegRef::accumulator(width), value);
            }
            SegOp::Out { width, port } => {
                self.privileged()?;
                let value = self.old.cpu.part(RegRef::accumulator(width));
                self.output(port, width, value);
            }
            SegOp::Push { width, src } => {
                let value = match src {
                    Value::Place(place) => self.read(width, place)?,
                    Value::Imm(imm) => imm,
                };
                self.push(width, value)?;
            }
            SegOp::Pop { width, dst } => {
                let value = self.pop(width)?;
                self.write(width, dst, value)?;
            }
            SegOp::PushSeg { width, reg } => {
                let selector = self.old.segments.get(reg).selector;
                self.push_selector(width, selector)?;
            }
            SegOp::PopSeg { width, reg } => {
                let selector = self.pop_selector(width)?;
                self.select(reg, selector)?;
                return Ok(held(reg));
            }
            SegOp::PushAll { width } => self.push_all(width)?,
            SegOp::PopAll { width } => self.pop_all(width)?,
            SegOp::PushFlags { width } => {
                let flags = self.old.cpu.flags.pushed();
                self.push(width, flags)?;
            }
            SegOp::PopFlags { width } => {
                let value = self.pop(width)?;
                self.restore_flags(width, value);
            }
            SegOp::Enter { width, size, level } => self.enter(width, size, level)?,
            SegOp::Leave { width } => self.leave(width)?,
            SegOp::StoreSeg { width, dst, reg } => {
                let selector = self.old.segments.get(reg).selector;
                self.write(width, dst, crate::u16_to_u32(selector))?;
            }
            SegOp::LoadSeg { reg, src } => {
                let selector = self.read(Width::W16, src)?;
                self.select(reg, crate::u32_to_u16(selector))?;
                return Ok(held(reg));
            }
            SegOp::LoadFar { width, reg, dst, mem } => {
                let (selector, offset) = self.far_pointer(width, mem)?;
                self.select(reg, selector)?;
                self.put(dst, offset);
                return Ok(After::Next);
            }
            SegOp::Jcc { cond, target } => {
                if cond.holds(self.old.cpu.flags) {
                    self.jump(target)?;
                }
            }
            SegOp::Loop { kind, target, addr } => {
                let counter = addr.reg(Reg::Ecx);
                let (left, taken) = kind.count(self.old.cpu.part(counter), self.old.cpu.flags.any(Flags::ZF), addr);
                self.put(counter, left);
                if taken {
                    self.jump(target)?;
                }
            }
            SegOp::Jmp { width, target } => {
                let target = self.target(width, target)?;
                self.jump(target)?;
            }
            SegOp::Call { width, target } => {
                let target = self.target(width, target)?;
                self.call_near(width, target)?;
            }
            SegOp::Ret { width, pop } => {
                let target = self.pop(width)?;
                self.jump(target)?;
                self.drop_arguments(pop);
            }
            SegOp::JmpFar { width, target } => {
                let (selector, offset) = self.far_target(width, target)?;
                self.transfer(selector, offset)?;
            }
            SegOp::CallFar { width, target } => {
                let (selector, offset) = self.far_target(width, target)?;
                self.call_far(width, selector, offset)?;
            }
            SegOp::RetFar { width, pop } => {
                self.return_far(width)?;
                self.drop_arguments(pop);
            }
            SegOp::Iret { width } => {
                self.return_far(width)?;
                let flags = self.pop(width)?;
                self.restore_flags(width, flags);
            }
            SegOp::Bound { width, index, mem } => {
                self.bound(width, index, mem)?;
            }
            SegOp::Int(vector) => return Ok(After::Stop(Stop::Interrupt(vector))),
            SegOp::Into => {
                if self.old.cpu.flags.any(Flags::OF) {
                    return Ok(After::Stop(Stop::Interrupt(4)));
                }
            }
            SegOp::Cli => {
                self.privileged()?;
                self.allow_interrupts(0);
            }
            SegOp::Sti => {
                self.privileged()?;
                self.allow_interrupts(Flags::IF);
                return Ok(After::Enabled);
            }
            SegOp::Hlt => {
                self.privileged()?;
                return Ok(After::Stop(Stop::Halt));
            }
            SegOp::Clts => self.privileged()?,
        }
        Ok(After::Next)
    }
}

/// SS を書いた命令なら、次の命令まで割り込みを待たせる。
const fn held(reg: SegReg) -> After {
    match reg {
        SegReg::Ss => After::Held,
        SegReg::Es | SegReg::Cs | SegReg::Ds | SegReg::Fs | SegReg::Gs => After::Next,
    }
}
