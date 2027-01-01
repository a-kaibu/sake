//! [`Sse3`] の計算。

use sake_isa::Operands;

use crate::f80::Exceptions;
use crate::ieee::{Ieee, Size};
use crate::inst::sse::{Float, Lane, Lanes, Sse3};

use super::lanes::{lane, shape, with_lane};
use super::{Mxcsr, float};

/// 二つ目のオペランドの欄 `even` と `odd` を、順に下と上へ並べる。
fn duplicated(b: u128, width: Lane, sources: [u32; 2]) -> u128 {
    let [even, odd] = sources;
    let pair = |value: u128, at: u32, from: u32| {
        let bits = lane(b, width, from);
        let value = with_lane(value, width, at, bits);
        with_lane(value, width, at.wrapping_add(1), bits)
    };
    pair(pair(0, 0, even), 2, odd)
}

impl Mxcsr {
    /// SSE3 の演算 `op` を `a` と `b` に当てる。
    #[flux_rs::spec(fn(&mut Self, Sse3, Operands<u128>) -> Result<u128, Exceptions>)]
    pub(super) fn sse3(&mut self, op: Sse3, operands: Operands<u128>) -> Result<u128, Exceptions> {
        let Operands { a: _, b } = operands;
        match op {
            Sse3::EvenSingles => Ok(duplicated(b, Lane::D, [0, 2])),
            Sse3::OddSingles => Ok(duplicated(b, Lane::D, [1, 3])),
            Sse3::LowDouble => {
                let low = lane(b, Lane::Q, 0);
                Ok(with_lane(with_lane(0, Lane::Q, 0, low), Lane::Q, 1, low))
            }
            Sse3::AddSub(size) => self.alternating(size, operands),
            Sse3::HorizontalAdd(size) => self.horizontal(Float::Add, size, operands),
            Sse3::HorizontalSub(size) => self.horizontal(Float::Sub, size, operands),
        }
    }

    /// 欄ごとの結果を並べて値にし、例外をまとめて扱う。`each` は欄の番号からその欄の結果を作る。
    fn collected(&mut self, size: Size, each: impl Fn(u32) -> Ieee) -> Result<u128, Exceptions> {
        let (count, bits) = shape(Lanes::packed(size));
        let mut value = 0;
        let mut results = [Ieee::exact(0, Exceptions::NONE); 4];
        for (index, result) in (0..count).zip(results.iter_mut()) {
            *result = each(index);
            value = with_lane(value, bits, index, result.bits);
        }
        self.settle(super::binary::first(&results, count))?;
        Ok(value)
    }

    fn alternating(&mut self, size: Size, Operands { a, b }: Operands<u128>) -> Result<u128, Exceptions> {
        let mode = self.mode();
        let bits = shape(Lanes::packed(size)).1;
        self.collected(size, |index| {
            let op = if index.is_multiple_of(2) { Float::Sub } else { Float::Add };
            float(op, size, Operands { a: lane(a, bits, index), b: lane(b, bits, index) }, mode)
        })
    }

    fn horizontal(&mut self, op: Float, size: Size, Operands { a, b }: Operands<u128>) -> Result<u128, Exceptions> {
        let mode = self.mode();
        let (count, bits) = shape(Lanes::packed(size));
        let half = count / 2;
        self.collected(size, |index| {
            let (from, first) = match index.checked_sub(half) {
                None => (a, index.wrapping_mul(2)),
                Some(upper) => (b, upper.wrapping_mul(2)),
            };
            float(op, size, Operands { a: lane(from, bits, first), b: lane(from, bits, first.wrapping_add(1)) }, mode)
        })
    }
}
