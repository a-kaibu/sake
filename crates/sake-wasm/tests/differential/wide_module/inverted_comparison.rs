//! 否定した比較を機械語の条件から作り、参照実行器と照合する。
use sake_harness::wide::{Case, Guest};
use sake_ssa::arm64::Arm64;
use sake_ssa::ir::{Bin, Block, Node};
use sake_ssa::simplify::simplify;
use sake_ssa::x64::X64;
use sake_wasm::abi::Code;
use sake_wasm::wide::{dispatch::Arch, head::Head};
use sake_x64::Reg;
use wasmparser::Operator;
use wasmi::Engine;

use super::{Loaded, Table, compare, lifted};

const EDGES: [u64; 6] = [0, 1, i64::MAX.cast_unsigned(), 1 << 63, u64::MAX, 0x8000_0000];

#[derive(Clone, Copy)]
enum Inverse {
    Zero,
    Equal,
    Unsigned,
    Signed,
}

impl Inverse {
    fn emitted(self, op: &Operator<'_>) -> bool {
        matches!((self, op),
            (Self::Zero, Operator::I32Eqz) | (Self::Equal, Operator::I64Ne)
            | (Self::Unsigned, Operator::I64GeU) | (Self::Signed, Operator::I64GeS))
    }
}

/// module のバイト数、命令数と、指定された比較の数。
fn size_and_ops<I: Arch<Word = u64>>(block: &Block<I>, head: &Head, inverse: Inverse) -> [usize; 3] {
    super::rotation::counted_operators(head, block, |op| inverse.emitted(op))
}

/// 比較は 0 か 1 なので 1 との XOR を 1 から引く式に置いても同じ。元の比較と二項演算のままの対照。
fn subtraction_control<I: Arch<Word = u64>>(block: &Block<I>) -> Block<I> {
    let mut changed = block.clone();
    let mut count = 0usize;
    for node in &mut changed.nodes {
        let Node::Bin(Bin::Xor, a, b) = *node else { continue };
        let (one, cmp) = if block.constant(a) == Some(1) { (a, b) } else { (b, a) };
        if block.constant(one) == Some(1)
            && matches!(block.node(cmp), Some(Node::Bin(Bin::Eq | Bin::Ult | Bin::Slt, ..)))
        {
            *node = Node::Bin(Bin::Sub, one, cmp);
            count = count.strict_add(1);
        }
    }
    assert!(count != 0);
    changed
}

fn test_block<I: Arch<Word = u64, Cpu: Guest>>(mut case: Case<I::Cpu>, steps: u64, inverse: Inverse, shorten: bool, set: impl Fn(&mut I::Cpu, u64, u64)) {
    let entry = lifted::<I>(&case);
    assert_eq!(u64::try_from(entry.steps.len()).unwrap(), steps);
    let head = Head::new();
    let engine = Engine::default();
    for block in [&entry, &simplify(&entry)] {
        let [bytes, ops, found] = size_and_ops(block, &head, inverse);
        let control = if shorten {
            assert!(found > 0);
            let control = subtraction_control(block);
            let [prior_bytes, prior_ops, _] = size_and_ops(&control, &head, inverse);
            assert!(bytes < prior_bytes && ops < prior_ops);
            Some(control)
        } else {
            assert_eq!(found, 0);
            None
        };
        let variants = core::iter::once(block).chain(control.as_ref());
        for variant in variants {
            let mut instance = Loaded::new(&engine, &head, variant, &case, Table::Empty);
            for x in EDGES {
                for y in EDGES {
                    set(&mut case.cpu, x, y);
                    assert_eq!(compare("比較の否定", &mut instance, variant, &case, steps.strict_sub(1)), (Code::Short, 0));
                    assert_eq!(compare("比較の否定", &mut instance, variant, &case, steps), (Code::Next, steps));
                }
            }
        }
    }
}

#[test]
fn x64_inverted_comparisons_reduce_emitted_code() {
    // cmp rax,rcx; jne/jae/jge +2, setne/setae/setge dl; jmp +0.
    for (bytes, steps, inverse) in [
        (&[0x48, 0x39, 0xC8, 0x75, 2][..], 2, Inverse::Equal),
        (&[0x48, 0x39, 0xC8, 0x73, 2], 2, Inverse::Unsigned),
        (&[0x48, 0x39, 0xC8, 0x7D, 2], 2, Inverse::Signed),
        (&[0x48, 0x39, 0xC8, 0x0F, 0x95, 0xC2, 0xEB, 0], 3, Inverse::Equal),
        (&[0x48, 0x39, 0xC8, 0x0F, 0x93, 0xC2, 0xEB, 0], 3, Inverse::Unsigned),
        (&[0x48, 0x39, 0xC8, 0x0F, 0x9D, 0xC2, 0xEB, 0], 3, Inverse::Signed),
        (&[0x48, 0x83, 0xF8, 0, 0x75, 2], 2, Inverse::Zero),
    ] {
        test_block::<X64>(crate::wide::program(bytes, 0), steps, inverse, true, x64_inputs);
    }
    // cmp rax,rcx; setb dl; jae +2: 比較を二度使う。xor rax,1 は比較ではない。
    for (bytes, steps, inverse) in [
        (&[0x48, 0x39, 0xC8, 0x0F, 0x92, 0xC2, 0x73, 2][..], 3, Inverse::Unsigned),
        (&[0x48, 0x83, 0xF0, 1, 0xEB, 0], 2, Inverse::Equal),
    ] {
        test_block::<X64>(crate::wide::program(bytes, 0), steps, inverse, false, x64_inputs);
    }
}

fn x64_inputs(cpu: &mut sake_x64::Cpu, x: u64, y: u64) {
    for (reg, word) in [(Reg::Rax, x), (Reg::Rcx, y)] {
        cpu.set_reg(reg, word);
    }
}

#[test]
fn arm64_inverted_comparisons_reduce_emitted_code() {
    // cmp x1,x3; b.ne/b.hs/b.ge +8, cset x2,eq/lo/lt (条件を反転した別名)。
    for (words, steps, inverse) in [
        (&[0xEB03_003F, 0x5400_0041][..], 2, Inverse::Equal),
        (&[0xEB03_003F, 0x5400_0042], 2, Inverse::Unsigned),
        (&[0xEB03_003F, 0x5400_004A], 2, Inverse::Signed),
        (&[0xEB03_003F, 0x9A9F_17E2, 0x1400_0001], 3, Inverse::Equal),
        (&[0xEB03_003F, 0x9A9F_27E2, 0x1400_0001], 3, Inverse::Unsigned),
        (&[0xEB03_003F, 0x9A9F_A7E2, 0x1400_0001], 3, Inverse::Signed),
        (&[0xF100_003F, 0x5400_0041], 2, Inverse::Zero),
    ] {
        test_block::<Arm64>(crate::wide_arm64::program(words, 0), steps, inverse, true, super::rotation::registers);
    }
}

