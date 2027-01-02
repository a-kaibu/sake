//! XMM レジスタと番地の間の移動。

use sake_isa::Alignment;
use sake_cpu::ieee::Size;
use sake_x64::inst::sse::{Half as Side, Way, Xmm};
use sake_x64::inst::{MemRef, Place};
use sake_x64::{Width, XmmReg};
use crate::exact::Floats;
use crate::ir::vector::{Half, Packed};
use crate::ir::{Bin, Value, V128};
use crate::x64::Effect;
use crate::x64::exec::Exec;
use super::{bytes, lanes, order};
use super::bytes::size;
use sake_cpu::inst::sse::Lane;
use sake_num::{Absent, OrAbsent as _};

impl Exec<'_> {
    /// 16 バイトのアクセスの番地。
    pub(super) fn wide_address(&mut self, mem: MemRef, alignment: Alignment) -> Value {
        let addr = self.address(self.old, mem);
        if alignment == Alignment::Sixteen { self.on_sixteen(addr) } else { addr }
    }

    /// 16 の倍数の番地。
    pub(super) fn on_sixteen(&mut self, addr: Value) -> Value {
        let when = self.b.bin_n(Bin::And, addr, 15);
        self.b.effect(Effect::Leave { when });
        addr
    }

    /// 128 ビットのオペランド。
    pub(in crate::x64) fn whole(&mut self, src: Xmm, alignment: Alignment) -> V128 {
        match src {
            Xmm::Reg(reg) => self.xmm(reg),
            Xmm::Mem(mem) => {
                let addr = self.wide_address(mem, alignment);
                V128(self.b.yielding(Effect::LoadVector { addr }))
            }
        }
    }

    /// 一語 `low` を下位に、0 を上位に置いた値。
    pub(super) fn zero_extended(&mut self, low: Value) -> V128 {
        let zero = self.b.c(0);
        self.vector(Packed::Join([low, zero]))
    }

    /// 下位の 64 ビットのオペランド。
    pub(super) fn quad(&mut self, src: Xmm) -> Value {
        match src {
            Xmm::Reg(reg) => {
                let whole = self.xmm(reg);
                self.half(whole, Half::Low)
            }
            Xmm::Mem(mem) => self.read(Width::W64, Place::Mem(mem)),
        }
    }

    /// MOVSS・MOVSD: レジスタの間は最下位の欄だけを移し、メモリから読めば上を 0 にする。
    ///
    /// # 契約
    /// - 後: 参照実行器の move_scalar と同じ @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn move_scalar(&mut self, size: Size, way: Way, xmm: XmmReg, other: Xmm) {
        let width = match size {
            Size::Single => Width::W32,
            Size::Double => Width::W64,
        };
        match (way, other) {
            (Way::Load, Xmm::Reg(from)) => self.merge(size, xmm, from),
            (Way::Store, Xmm::Reg(to)) => self.merge(size, to, xmm),
            (Way::Load, Xmm::Mem(mem)) => {
                let low = self.read(width, Place::Mem(mem));
                let value = self.zero_extended(low);
                self.set_xmm(xmm, value);
            }
            (Way::Store, Xmm::Mem(mem)) => {
                let whole = self.xmm(xmm);
                let low = self.half(whole, Half::Low);
                self.write(width, Place::Mem(mem), low);
            }
        }
    }

    /// `dst` の最下位の欄だけを `src` の最下位の欄にする。
    pub(super) fn merge(&mut self, size: Size, dst: XmmReg, src: XmmReg) {
        let value = self.lowest_from(size, self.xmm(dst), self.xmm(src));
        self.set_xmm(dst, value);
    }

    /// `old` の最下位の欄だけを `new` の最下位の欄にした値。
    pub(in crate::x64) fn lowest_from(&mut self, size: Size, old: V128, new: V128) -> V128 {
        let low = bytes(size);
        self.vector(Packed::Shuffle([old, new], order(|at| if at < low { at.wrapping_add(16) } else { at })))
    }

    /// MOVLPS・MOVHPS・MOVLPD・MOVHPD・MOVHLPS・MOVLHPS。
    ///
    /// # 契約
    /// - 後: 参照実行器の move_half と同じ @test(x64_blocks_and_their_rewrites_match_the_reference)
    pub(super) fn move_half(&mut self, half: Side, xmm: XmmReg, other: Xmm) {
        let old = self.xmm(xmm);
        let value = match (half, other) {
            (Side::StoreLow | Side::StoreHigh, _) => {
                let value = self.half(old, if half == Side::StoreLow { Half::Low } else { Half::High });
                if let Xmm::Mem(mem) = other {
                    self.write(Width::W64, Place::Mem(mem), value);
                }
                return;
            }
            // MOVHLPS は相手の上位を下位へ、MOVLHPS は相手の下位を上位へ。
            (Side::LoadLow, Xmm::Reg(src)) => Packed::Shuffle([old, self.xmm(src)], lanes(8, |at| if at == 0 { 3 } else { 1 })),
            (Side::LoadHigh, Xmm::Reg(src)) => Packed::Shuffle([old, self.xmm(src)], lanes(8, |at| at.wrapping_mul(2))),
            (Side::LoadLow, Xmm::Mem(mem)) => {
                let low = self.read(Width::W64, Place::Mem(mem));
                Packed::Join([low, self.half(old, Half::High)])
            }
            (Side::LoadHigh, Xmm::Mem(mem)) => {
                let high = self.read(Width::W64, Place::Mem(mem));
                Packed::Join([self.half(old, Half::Low), high])
            }
        };
        let value = self.vector(value);
        self.set_xmm(xmm, value);
    }

    /// PINSRB・PINSRW・PINSRD・PINSRQ。レジスタは下の欄の大きさ。
    pub(super) fn insert(&mut self, lane: Lane, dst: XmmReg, src: Place, index: u8) {
        let width = match src {
            Place::Reg(_) => Width::W64,
            Place::Mem(_) => match lane {
                Lane::B => Width::W8,
                Lane::W => Width::W16,
                Lane::D => Width::W32,
                Lane::Q => Width::W64,
            },
        };
        let value = self.read(width, src);
        let whole = self.xmm(dst);
        let all = self.vector(Packed::Splat(lane, value));
        let (bytes, last) = (size(lane), 16u8.checked_div(size(lane)).absent(Absent::DividedByZero, 16));
        let chosen = index & last.saturating_sub(1);
        let merged = self.vector(Packed::Shuffle([whole, all], lanes(bytes, |at| if at == chosen { at.wrapping_add(last) } else { at })));
        self.set_xmm(dst, merged);
    }
}
