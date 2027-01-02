//! 確かめを通った濾過を動かす。

use super::data::Data;
use super::program::{Arithmetic, Operation, Program, Register, Source, Test};
use super::verdict::Verdict;

impl Arithmetic {
    /// `a` と `b` の計算。0 で割れば `None`。ずらしの量は下の 5 ビット (eBPF の 32 ビットの命令と同じ)。
    const fn apply(self, a: u32, b: u32) -> Option<u32> {
        Some(match self {
            Arithmetic::Add => a.wrapping_add(b),
            Arithmetic::Subtract => a.wrapping_sub(b),
            Arithmetic::Multiply => a.wrapping_mul(b),
            Arithmetic::Divide => return a.checked_div(b),
            Arithmetic::And => a & b,
            Arithmetic::Or => a | b,
            Arithmetic::Xor => a ^ b,
            Arithmetic::ShiftLeft => a.wrapping_shl(b),
            Arithmetic::ShiftRight => a.wrapping_shr(b),
        })
    }
}

impl Test {
    const fn holds(self, a: u32, b: u32) -> bool {
        match self {
            Test::Equal => a == b,
            Test::Greater => a > b,
            Test::GreaterOrEqual => a >= b,
            Test::AnyBit => a & b != 0,
        }
    }
}

impl Program {
    /// `data` のシステムコールに、この濾過の返す値。
    ///
    /// # 契約
    /// - 後: Linux が classic BPF を動かす答え。X が 0 の割り算は、そこで 0 (SECCOMP_RET_KILL_THREAD) を返す @test(sake-linux-core seccomp::tests::checked_programs_always_return) @test(seccomp_behaves_like_linux)
    #[must_use]
    pub fn answer(&self, data: &Data) -> Verdict {
        let words = data.words();
        let (mut accumulator, mut index, mut cells) = (0u32, 0u32, [0u32; 16]);
        let mut operations = self.operations().iter();
        while let Some(operation) = operations.next() {
            let value = |source: Source| match source {
                Source::Constant(value) => value,
                Source::Index => index,
            };
            let skip = match *operation {
                Operation::Data(word) => {
                    let Some(read) = words.get(usize::from(word)) else { return Verdict::BROKEN };
                    accumulator = *read;
                    continue;
                }
                Operation::Constant(register, constant) => {
                    match register {
                        Register::Accumulator => accumulator = constant,
                        Register::Index => index = constant,
                    }
                    continue;
                }
                Operation::Load(register, cell) => {
                    let Some(held) = cells.get(cell.at()) else { return Verdict::BROKEN };
                    match register {
                        Register::Accumulator => accumulator = *held,
                        Register::Index => index = *held,
                    }
                    continue;
                }
                Operation::Store(register, cell) => {
                    let Some(held) = cells.get_mut(cell.at()) else { return Verdict::BROKEN };
                    *held = match register {
                        Register::Accumulator => accumulator,
                        Register::Index => index,
                    };
                    continue;
                }
                Operation::Calculate(arithmetic, source) => {
                    let Some(result) = arithmetic.apply(accumulator, value(source)) else { return Verdict::new(0) };
                    accumulator = result;
                    continue;
                }
                Operation::Negate => {
                    accumulator = accumulator.wrapping_neg();
                    continue;
                }
                Operation::ToIndex => {
                    index = accumulator;
                    continue;
                }
                Operation::FromIndex => {
                    accumulator = index;
                    continue;
                }
                Operation::Skip(skip) => skip,
                Operation::Branch { test, with, taken, other } => u32::from(if test.holds(accumulator, value(with)) { taken } else { other }),
                Operation::Return(source) => return Verdict::new(value(source)),
                Operation::ReturnAccumulator => return Verdict::new(accumulator),
            };
            if let Some(last) = skip.checked_sub(1) {
                let Ok(last) = usize::try_from(last) else { return Verdict::BROKEN };
                if operations.nth(last).is_none() {
                    return Verdict::BROKEN;
                }
            }
        }
        Verdict::BROKEN
    }
}
