//! x86-64 の Mach-O の巻き戻し。番地から関数を見つけ (`__unwind_info`、無ければ `__eh_frame`)、その関数の呼んだ
//! 側のレジスタを求める。ゲストのメモリは、読む関数を受け取って知る。

#[cfg(flux)]
extern crate flux_core;

mod cfi;
mod compact;
mod context;
mod dwarf;
mod image;
mod phases;
mod reader;
mod step;
mod table;
#[cfg(test)]
mod written;

pub use compact::{Entry, Malformed, find};
pub use dwarf::{Described, Section, Sought};
pub use reader::Reader;
pub use image::{HEADER, Place, Sections, described_size, sections};
pub use phases::{Next, Phase, reason};
pub use cfi::Stepped;
pub use context::{CONTEXT, Context, offset};
pub use step::{Function, Order, permutation, stepped};
pub use table::{Frame, Personality, Tables};

/// DWARF の番号のレジスタ (rax, rdx, rcx, rbx, rsi, rdi, rbp, rsp, r8..r15)。
pub const RBX: usize = 3;
/// `rbp` の番号。
pub const RBP: usize = 6;
/// `rsp` の番号。
pub const RSP: usize = 7;

/// 一つのフレームのレジスタ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    /// 汎用レジスタ (DWARF の番号の順)。
    pub general: [u64; 16],
    /// 命令の番地。
    pub ip: u64,
}

impl Registers {
    /// 番号のレジスタ。番号の外は 0。
    ///
    /// # 契約
    /// - 後: 16 未満の番号はその値 @test(registers_are_named_by_number)
    #[must_use]
    pub fn get(&self, number: usize) -> u64 {
        match self.general.get(number) {
            Some(value) => *value,
            None => 0,
        }
    }

    /// 番号のレジスタに置く。番号の外は何もしない。
    ///
    /// # 契約
    /// - 後: 16 未満の番号だけが変わる @test(registers_are_named_by_number)
    pub fn set(&mut self, number: usize, value: u64) {
        if let Some(register) = self.general.get_mut(number) {
            *register = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn registers_are_named_by_number(number in 0usize..32, value: u64) {
            let mut registers = Registers::default();
            registers.set(number, value);
            prop_assert_eq!(registers.get(number), if number < 16 { value } else { 0 });
        }
    }
}
