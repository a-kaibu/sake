//! 一つのセグメントを通して見たメモリと、止まり方の読み替え。

use crate::exec::{Access, Bus, Cause, MemFault};
use crate::inst::Trap;
use crate::exec;
use crate::segmented::{Exception, Reach, SegReg, Segment, Touch, World};
use super::{Stop};

/// セグメントの位置を番地とする [`Bus`]。平らな実行器の命令を、一つのセグメントの中の位置で動かす。
pub(super) struct Window<'a, W> {
    pub(super) world: &'a mut W,
    /// オペランドのセグメント。
    pub(super) data: Segment,
    /// 命令を読む CS。
    pub(super) code: Segment,
    /// 最後のアクセスをセグメントの上限か権利で拒んだ (線形番地のメモリの失敗と分ける)。
    pub(super) refused: bool,
}

impl<W: World> Window<'_, W> {
    /// 位置 `offset` から `len` バイトの線形番地。
    #[flux_rs::spec(fn(&mut Self, offset: u32, len: usize, access: Access) -> Result<u32, MemFault>)]
    pub(super) fn linear(&mut self, offset: u32, len: usize, access: Access) -> Result<u32, MemFault> {
        let (segment, touch) = match access {
            Access::Read => (&self.data, Touch::Read),
            Access::Write => (&self.data, Touch::Write),
            Access::Execute => (&self.code, Touch::Execute),
        };
        let linear = match u32::try_from(len) {
            Ok(len) => segment.linear(Reach { offset, len }, touch),
            Err(_) => None,
        };
        self.refused = linear.is_none();
        linear.ok_or(MemFault { addr: offset, access, cause: Cause::Protection })
    }
}

impl<W: World> Bus for Window<'_, W> {
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let linear = self.linear(addr, out.len(), Access::Read)?;
        self.world.load(linear, out)
    }

    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let linear = self.linear(addr, out.len(), Access::Execute)?;
        self.world.fetch(linear, out)
    }

    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let linear = self.linear(addr, data.len(), Access::Write)?;
        self.world.store(linear, data)
    }
}

/// セグメント `reg` の上限・権利の違反の例外。
pub(super) const fn violation(reg: SegReg) -> Exception {
    match reg {
        SegReg::Ss => Exception::Stack(0),
        SegReg::Es | SegReg::Cs | SegReg::Ds | SegReg::Fs | SegReg::Gs => Exception::Protection(0),
    }
}

/// 平らな実行器が止まった理由を、セグメントのある止まり方にする。
pub(super) const fn stopped(exit: exec::Exit, refused: bool, reg: SegReg) -> Stop {
    match exit {
        exec::Exit::Fault(_) if refused => Stop::Exception(violation(reg)),
        exec::Exit::Fault(fault) => Stop::Memory(fault),
        exec::Exit::Budget => Stop::Budget,
        exec::Exit::Gate(at) => Stop::Gate(at),
        exec::Exit::Unsupported(what) => Stop::Unsupported(what),
        exec::Exit::TimeStamp => Stop::TimeStamp,
        // セグメントのレジスタへの MOV (8E) は [`SegOp::LoadSeg`] に解読される。平らな形で渡された命令は、この CPU には無い。
        exec::Exit::LoadSegment(_) => Stop::Exception(Exception::InvalidOpcode),
        exec::Exit::Trap(trap) => match trap {
            Trap::DivideError(why) => Stop::Exception(Exception::Divide(why)),
            Trap::InvalidOpcode => Stop::Exception(Exception::InvalidOpcode),
            Trap::Privileged | Trap::TooLong | Trap::Protection => Stop::Exception(Exception::Protection(0)),
            Trap::FloatError(pending) => Stop::Exception(Exception::Float(pending)),
            Trap::SimdError(unmasked) => Stop::Exception(Exception::Simd(unmasked)),
            Trap::Breakpoint => Stop::Interrupt(3),
            Trap::Overflow => Stop::Interrupt(4),
            Trap::Interrupt(vector) => Stop::Interrupt(vector),
            Trap::SingleStep | Trap::Int1 => Stop::SingleStep,
        },
    }
}
