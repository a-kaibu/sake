//! ストリング命令と、その一回分の番地。

use crate::segmented::exec::*;

/// 文字列命令の SI・DI の進め方。
#[derive(Clone, Copy)]
pub(super) struct Pointers {
    pub(super) addr: AddrSize,
}

impl Pointers {
    /// `reg` を DF の向きへ幅 `width` だけ進める。
    pub(super) fn advance<W>(self, run: &mut Run<'_, W>, reg: Reg, width: Width) {
        let step = if run.old.cpu.flags.any(Flags::DF) { width.bytes().wrapping_neg() } else { width.bytes() };
        let at = self.addr.reg(reg);
        run.regs.set_part(at, run.old.cpu.part(at).wrapping_add(step));
    }
}

impl<W: World> Run<'_, W> {
    /// 文字列命令の一回ぶん。
    pub(super) fn string(&mut self, op: StrOp, width: Width, rep: Rep, addr: AddrSize) -> Result<(), Stop> {
        let acc = RegRef::accumulator(width);
        self.each(rep != Rep::None, addr, |run, pointers| {
            let (si, di) = (run.old.cpu.part(addr.reg(Reg::Esi)), run.old.cpu.part(addr.reg(Reg::Edi)));
            let compared = match op {
                StrOp::Movs => {
                    let value = run.load(run.segment, si, width)?;
                    run.store(SegReg::Es, di, width, value)?;
                    None
                }
                StrOp::Stos => {
                    run.store(SegReg::Es, di, width, run.old.cpu.part(acc))?;
                    None
                }
                StrOp::Lods => {
                    let value = run.load(run.segment, si, width)?;
                    run.put(acc, value);
                    None
                }
                StrOp::Cmps => Some((run.load(run.segment, si, width)?, run.load(SegReg::Es, di, width)?)),
                StrOp::Scas => Some((run.old.cpu.part(acc), run.load(SegReg::Es, di, width)?)),
            };
            if let Some((a, b)) = compared {
                run.compared(width, a, b);
            }
            let (moves_si, moves_di) = op.pointers();
            if moves_si {
                pointers.advance(run, Reg::Esi, width);
            }
            if moves_di {
                pointers.advance(run, Reg::Edi, width);
            }
            let zero = run.regs.flags.any(Flags::ZF);
            Ok(op.repeat_while(rep).is_none_or(|want| zero == want))
        })
    }

    /// 繰り返しの一回ぶん: `once` が一回の作用をして、続けてよいかを返す。
    pub(super) fn each(&mut self, repeated: bool, addr: AddrSize, once: impl FnOnce(&mut Self, Pointers) -> Result<bool, Stop>) -> Result<(), Stop> {
        let counter = addr.reg(Reg::Ecx);
        let count = self.old.cpu.part(counter);
        if repeated && count == 0 {
            return Ok(());
        }
        let more = once(self, Pointers { addr })?;
        if repeated {
            let left = count.wrapping_sub(1);
            self.put(counter, left);
            if left != 0 && more {
                self.rewind();
            }
        }
        Ok(())
    }
}
