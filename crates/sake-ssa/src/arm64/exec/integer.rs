//! 除算と 1 オペランドの整数の命令。

use sake_isa::Sign;
use sake_arm64::alu::crc32;
use sake_arm64::inst::{CrcPoly, MemSize, Unary};
use sake_arm64::{Gpr, Size};
use crate::arm64::Arm64;
use crate::build::Builder;
use crate::ir::{Bin, Node, Un, Value, Wide};
use super::{ArmExec};

/// 32/64 ビットを初めに重ね、反転 CRC の線形写像の基底を翻訳時ではなく定数評価で作る。
///
/// # 契約
/// - 後: 各ビットだけ立つ入力の CRC を順に並べる @test(direct_crc_tree_matches_reference)
const fn crc_basis<const N: usize>(poly: CrcPoly, width: MemSize) -> [u32; N] {
    let mut terms = [0; N];
    let mut rest: &mut [u32] = &mut terms;
    let mut bit = 1u64;
    while let Some((term, tail)) = rest.split_first_mut() {
        *term = crc32(poly, width, 0, bit);
        rest = tail;
        bit = bit.wrapping_shl(1);
    }
    terms
}

const IEEE_DOUBLE: [u32; 64] = crc_basis(CrcPoly::Ieee, MemSize::B8);
const CASTAGNOLI_WORD: [u32; 32] = crc_basis(CrcPoly::Castagnoli, MemSize::B4);
const CASTAGNOLI_DOUBLE: [u32; 64] = crc_basis(CrcPoly::Castagnoli, MemSize::B8);

impl ArmExec<'_> {
    /// 割り算。0 で割れば 0、符号つきの最小の値を -1 で割れば最小の値。商の無い入力の答えは、[`Wide`] の値に頼らずここで選ぶ。
    pub(super) fn divide(&mut self, sign: Sign, size: Size, rd: Gpr, rn: Gpr, rm: Gpr) {
        let (divisor, value) = if sign.is_signed() {
            let (x, y) = (self.reg(rn), self.reg(rm));
            let (x, y) = (self.signed(size, x), self.signed(size, y));
            let sign = self.b.bin_n(Bin::Sar, x, 63);
            let quotient = self.b.intern(Node::Wide(Wide::DivS, sign, x, y));
            let value = match size {
                // W の商はいつも 64 ビットに収まる。
                Size::W => quotient,
                Size::X => {
                    let over = self.b.intern(Node::Wide(Wide::OverS, sign, x, y));
                    self.b.select(over, x, quotient)
                }
            };
            (y, value)
        } else {
            let (x, y) = (self.part(size, rn), self.part(size, rm));
            let zero = self.b.c(0);
            (y, self.b.intern(Node::Wide(Wide::DivU, zero, x, y)))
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
                let count = self.b.intern(Node::Un(Un::Clz, value));
                self.by(Bin::Sub, count, unused)
            }
            Unary::LeadingSigns => {
                let value = self.signed(size, value);
                let next = self.b.bin_n(Bin::Shl, value, 1);
                let changes = self.b.bin(Bin::Xor, value, next);
                // 全て同じビットでも、幅より 1 小さい数で止まるように 1 を立てておく。
                let changes = self.b.bin_n(Bin::Or, changes, 1);
                let count = self.b.intern(Node::Un(Un::Clz, changes));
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
    /// 定数の排他的和になる。Castagnoli の 32/64 ビットと IEEE の 64 ビットは全体を重ねた平衡木、他はバイトごとに計算する。
    ///
    /// # 契約
    /// - 後: 参照実行器の `alu::crc32` と同じ値 @test(arm64_crc32_matches_the_reference)
    pub(super) fn crc(&mut self, poly: CrcPoly, width: MemSize, rd: Gpr, rn: Gpr, rm: Gpr) {
        let table: Option<&[u32]> = match (poly, width) {
            (CrcPoly::Ieee, MemSize::B8) => Some(&IEEE_DOUBLE),
            (CrcPoly::Castagnoli, MemSize::B4) => Some(&CASTAGNOLI_WORD),
            (CrcPoly::Castagnoli, MemSize::B8) => Some(&CASTAGNOLI_DOUBLE),
            // 32 ビットの IEEE は生成 module の実測で従来の形の方が速いため変えない。
            (CrcPoly::Ieee, MemSize::B4) | (CrcPoly::Ieee | CrcPoly::Castagnoli, MemSize::B1 | MemSize::B2) => None,
        };
        let value = self.reg(rm);
        let mut state = self.part(Size::W, rn);
        if let Some(table) = table {
            // 32 ビットの CRC と値を先に重ねる。64 ビットの値は最後まで切らない。
            let value = if width == MemSize::B4 { self.cut(Size::W, value) } else { value };
            let mixed = self.b.bin(Bin::Xor, state, value);
            let mut bit = 0;
            let result = crc_tree(self.b, mixed, table, &mut bit);
            self.set(rd, Size::W, result);
            return;
        }
        // 8/16 ビットと IEEE の 32 ビットは元の 1 バイトずつの形を保つ。
        let terms = [1, 2, 4, 8, 16, 32, 64, 128].map(|low| u64::from(crc32(poly, MemSize::B1, 0, low)));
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

/// GF(2) の各ビットの項を、バイトごとの鎖ではなく深さ 5/6 の平衡木で合成する。
///
/// # 契約
/// - 後: `terms` の各基底を対応する `mixed` のビットで選び XOR し、次のビットまで進める @test(direct_crc_tree_matches_reference)
fn crc_tree(builder: &mut Builder<Arm64>, mixed: Value, terms: &[u32], bit: &mut u64) -> Value {
    match terms {
        [] => builder.c(0),
        [term] => {
            let top = builder.bin_c(Bin::Shl, mixed, 63u64.wrapping_sub(*bit));
            *bit = bit.wrapping_add(1);
            let mask = builder.bin_c(Bin::Sar, top, 63);
            builder.bin_c(Bin::And, mask, u64::from(*term))
        }
        _ => {
            let (left, right) = terms.split_at(terms.len() / 2);
            let a = crc_tree(builder, mixed, left, bit);
            let b = crc_tree(builder, mixed, right, bit);
            builder.bin(Bin::Xor, a, b)
        }
    }
}

#[cfg(test)]
mod crc_tests {
    use alloc::vec::Vec;
    use super::*;

    #[test]
    fn direct_crc_tree_matches_reference() {
        let word = crc_basis::<32>(CrcPoly::Ieee, MemSize::B4);
        let double = crc_basis::<64>(CrcPoly::Ieee, MemSize::B8);
        let cword = crc_basis::<32>(CrcPoly::Castagnoli, MemSize::B4);
        let cdouble = crc_basis::<64>(CrcPoly::Castagnoli, MemSize::B8);
        let tables: [(CrcPoly, MemSize, &[u32]); 4] = [
            (CrcPoly::Ieee, MemSize::B4, &word), (CrcPoly::Ieee, MemSize::B8, &double),
            (CrcPoly::Castagnoli, MemSize::B4, &cword), (CrcPoly::Castagnoli, MemSize::B8, &cdouble),
        ];
        for (poly, width, terms) in tables {
            let bits = u32::try_from(terms.len()).unwrap();
            for value in [0, u64::MAX, 0x0123_4567_89AB_CDEF].into_iter().chain((0..bits).map(|at| 1u64.wrapping_shl(at))) {
                let mut builder = Builder::<Arm64>::default();
                let mixed = builder.c(value);
                let mut bit = 0;
                let result = crc_tree(&mut builder, mixed, terms, &mut bit);
                assert_eq!(bit, u64::from(bits));
                let mut values = Vec::<u64>::new();
                for node in builder.nodes {
                    let computed = match node {
                        Node::Const(value) => value,
                        Node::Bin(op, a, b) => op.apply(values[a.index()], values[b.index()]),
                        Node::Input(_) | Node::Load(_) | Node::Un(..) | Node::Select(..) | Node::Wide(..) | Node::Packed(_) => panic!("CRC arithmetic only"),
                    };
                    values.push(computed);
                }
                assert_eq!(values[result.index()], u64::from(crc32(poly, width, 0, value)));
            }
        }
    }
}
