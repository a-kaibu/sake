//! 除算と 1 オペランドの整数の命令。

use sake_arm64::alu::crc32;
use sake_arm64::inst::{CrcPoly, MemSize, Unary};
use sake_arm64::{Gpr, Size};
use crate::ir::{Bin, Node, Un, Value, Wide};
use super::{ArmExec};

impl ArmExec<'_> {
    /// 割り算。0 で割れば 0、符号つきの最小の値を -1 で割れば最小の値。商の無い入力の答えは、[`Wide`] の値に頼らずここで選ぶ。
    pub(super) fn divide(&mut self, signed: bool, size: Size, rd: Gpr, rn: Gpr, rm: Gpr) {
        let (divisor, value) = if signed {
            let (x, y) = (self.reg(rn), self.reg(rm));
            let (x, y) = (self.signed(size, x), self.signed(size, y));
            let sign = self.b.bin_n(Bin::Sar, x, 63);
            let quotient = self.b.push(Node::Wide(Wide::DivS, sign, x, y));
            let value = match size {
                // W の商はいつも 64 ビットに収まる。
                Size::W => quotient,
                Size::X => {
                    let over = self.b.push(Node::Wide(Wide::OverS, sign, x, y));
                    self.b.select(over, x, quotient)
                }
            };
            (y, value)
        } else {
            let (x, y) = (self.part(size, rn), self.part(size, rm));
            let zero = self.b.c(0);
            (y, self.b.push(Node::Wide(Wide::DivU, zero, x, y)))
        };
        let zero = self.b.c(0);
        let value = self.b.select(divisor, value, zero);
        self.set(rd, size, value);
    }

    /// 並べ替えと数え上げ。
    pub(super) fn unary(&mut self, op: Unary, size: Size, rd: Gpr, rn: Gpr) {
        const BITS: [(u64, u32); 3] = [(0x5555_5555_5555_5555, 1), (0x3333_3333_3333_3333, 2), (0x0F0F_0F0F_0F0F_0F0F, 4)];
        const BYTES: (u64, u32) = (0x00FF_00FF_00FF_00FF, 8);
        const HALVES: (u64, u32) = (0x0000_FFFF_0000_FFFF, 16);
        const WORDS: (u64, u32) = (0xFFFF_FFFF, 32);
        let whole = if size == Size::X { Some(WORDS) } else { None };
        let value = self.reg(rn);
        let unused = 64u32.wrapping_sub(size.bits());
        let value = match op {
            Unary::ReverseBits => self.swaps(value, BITS.into_iter().chain([BYTES, HALVES]).chain(whole)),
            Unary::ReverseBytes => self.swaps(value, [BYTES, HALVES].into_iter().chain(whole)),
            Unary::ReverseBytesIn16 => self.swaps(value, [BYTES]),
            Unary::ReverseBytesIn32 => self.swaps(value, [BYTES, HALVES]),
            Unary::LeadingZeros => {
                let value = self.cut(size, value);
                let count = self.b.push(Node::Un(Un::Clz, value));
                self.by(Bin::Sub, count, unused)
            }
            Unary::LeadingSigns => {
                let value = self.signed(size, value);
                let next = self.b.bin_n(Bin::Shl, value, 1);
                let changes = self.b.bin(Bin::Xor, value, next);
                // 全て同じビットでも、幅より 1 小さい数で止まるように 1 を立てておく。
                let changes = self.b.bin_n(Bin::Or, changes, 1);
                let count = self.b.push(Node::Un(Un::Clz, changes));
                self.by(Bin::Sub, count, unused)
            }
        };
        self.set(rd, size, value);
    }

    /// 隣り合う組を入れ替える段を順に施す。段は、組の下の側のビットと、組の幅。
    #[flux_rs::spec(fn<I>(&mut Self, Value, I) -> Value)]
    pub(super) fn swaps<I: IntoIterator<Item = (u64, u32)>>(&mut self, value: Value, stages: I) -> Value {
        stages.into_iter().fold(value, |value, (mask, by)| {
            let down = self.b.bin_n(Bin::Shr, value, by);
            let down = self.b.bin_c(Bin::And, down, mask);
            let up = self.b.bin_c(Bin::And, value, mask);
            let up = self.b.bin_n(Bin::Shl, up, by);
            self.b.bin(Bin::Or, down, up)
        })
    }

    /// CRC-32 を進める。
    ///
    /// 反転した CRC の割り算は、GF(2) の上で線形なので、8 ビット進めた値は、8 ビットずれた値と、下の 8 ビットの立っているビットごとの
    /// 定数の排他的和になる。定数は参照実行器の `crc32` から持ち上げる時に求める。ビットごとの項が互いを待たないので、一ビットずつ
    /// 割るより速い。
    ///
    /// # 契約
    /// - 後: 参照実行器の `alu::crc32` と同じ値 @test(arm64_crc32_matches_the_reference)
    pub(super) fn crc(&mut self, poly: CrcPoly, width: MemSize, rd: Gpr, rn: Gpr, rm: Gpr) {
        // 足す 1 ビットだけが立つ値を 8 ビット進めた値 (ビットの順)。
        let terms = [1, 2, 4, 8, 16, 32, 64, 128].map(|low| u64::from(crc32(poly, MemSize::B1, 0, low)));
        let value = self.reg(rm);
        let mut state = self.part(Size::W, rn);
        for at in 0..width.span().bytes() {
            let byte = self.b.bin_c(Bin::Shr, value, at.wrapping_mul(8));
            let byte = self.b.bin_c(Bin::And, byte, 0xFF);
            let mixed = self.b.bin(Bin::Xor, state, byte);
            state = self.b.bin_c(Bin::Shr, mixed, 8);
            for (bit, term) in (0_u64..).zip(terms) {
                // そのビットが立っていれば全てのビットが 1、でなければ 0。
                let top = self.b.bin_c(Bin::Shl, mixed, 63_u64.wrapping_sub(bit));
                let mask = self.b.bin_c(Bin::Sar, top, 63);
                let added = self.b.bin_c(Bin::And, mask, term);
                state = self.b.bin(Bin::Xor, state, added);
            }
        }
        self.set(rd, Size::W, state);
    }
}
