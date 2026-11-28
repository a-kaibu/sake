//! 翻訳の検証: 簡約の前後のブロックが同値であることを z3 で確かめる。

use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::{Flags, Width};
use sake_ssa::ir::{Bin, Block, Node, State, Step, Stop, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_ssa::smt::equivalence;

use super::harness::{CODE, Rng, case, z3};

/// 全ての問いが `unsat` (同値) と答えられる。
fn all_equivalent(pairs: &[(String, Block, Block)]) {
    let queries: Vec<String> = pairs.iter().map(|(_, a, b)| equivalence(a, b).unwrap()).collect();
    let answers = z3(&queries);
    assert_eq!(answers.len(), pairs.len(), "z3 の答えの数: {answers:?}");
    for ((name, _, _), answer) in pairs.iter().zip(&answers) {
        assert_eq!(answer, "unsat", "{name}: 簡約の前後が同値でない");
    }
}

/// 無作為な命令の列のブロックで、簡約の前後は同値である。
#[test]
fn simplify_is_equivalent_on_random_blocks() {
    let pairs: Vec<(String, Block, Block)> = (0..100u64)
        .map(|seed| {
            let case = case(seed.wrapping_add(10_000), 1usize.wrapping_add(usize::try_from(seed % 16).unwrap()));
            let block = lift(&mut case.ram.clone(), CODE, None);
            let simple = simplify(&block);
            (format!("種 {seed}"), block, simple)
        })
        .collect();
    all_equivalent(&pairs);
}

/// 試験用の実行ファイルの .text を、そのアドレスで実行だけできるメモリ。
struct Text {
    base: u32,
    bytes: Vec<u8>,
}

impl Bus for Text {
    fn load(&mut self, addr: u32, _: &mut [u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Read, cause: Cause::NotPresent })
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let fault = MemFault { addr, access: Access::Execute, cause: Cause::NotPresent };
        let start = usize::try_from(addr.checked_sub(self.base).ok_or(fault)?).unwrap();
        out.copy_from_slice(self.bytes.get(start..start.checked_add(out.len()).ok_or(fault)?).ok_or(fault)?);
        Ok(())
    }

    fn store(&mut self, addr: u32, _: &[u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Write, cause: Cause::NotPresent })
    }
}

fn u16_at(image: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes(image[at..at.checked_add(2).unwrap()].try_into().unwrap()))
}

fn u32_at(image: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(image[at..at.checked_add(4).unwrap()].try_into().unwrap())
}

/// PE の .text の (アドレス、内容)。
fn text(image: &[u8]) -> Text {
    let pe = usize::try_from(u32_at(image, 0x3C)).unwrap();
    let sections = u16_at(image, pe.checked_add(6).unwrap());
    let optional = u16_at(image, pe.checked_add(20).unwrap());
    let image_base = u32_at(image, pe.checked_add(24 + 28).unwrap());
    let table = pe.checked_add(24).unwrap().checked_add(optional).unwrap();
    for index in 0..sections {
        let at = table.checked_add(index.checked_mul(40).unwrap()).unwrap();
        if &image[at..at.checked_add(5).unwrap()] == b".text" {
            let rva = u32_at(image, at.checked_add(12).unwrap());
            let size = usize::try_from(u32_at(image, at.checked_add(16).unwrap())).unwrap();
            let raw = usize::try_from(u32_at(image, at.checked_add(20).unwrap())).unwrap();
            let bytes = image[raw..raw.checked_add(size).unwrap()].to_vec();
            return Text { base: image_base.checked_add(rva).unwrap(), bytes };
        }
    }
    panic!(".text が無い");
}

/// 試験用の実行ファイルのコードを先頭から区切ったブロック (ブロックの次の命令から次のブロック) で、
/// 簡約の前後は同値である。
#[test]
fn simplify_is_equivalent_on_guest_code() {
    let mut pairs = Vec::new();
    for (name, image) in [("headless", sake_testkit::HEADLESS), ("gdi", sake_testkit::GDI), ("ddraw", sake_testkit::DDRAW)] {
        let mut text = text(image);
        let end = text.base.checked_add(u32::try_from(text.bytes.len()).unwrap()).unwrap();
        let mut at = text.base;
        while at < end {
            let block = lift(&mut text, at, None);
            // 次のブロックは、このブロックの後の命令 (持ち上げなかった命令は飛ばす) から。
            let mut next = at;
            for _ in 0..block.steps.len().max(1) {
                next = match sake_cpu::exec::fetch_decode(&mut text, next) {
                    Ok(inst) => next.checked_add(u32::from(inst.len)).unwrap(),
                    Err(_) => next.checked_add(1).unwrap(),
                };
            }
            if block.steps.len() > 1 {
                let simple = simplify(&block);
                pairs.push((format!("{name} {at:#x}"), block, simple));
            }
            at = next;
        }
    }
    assert!(pairs.len() > 300, "ブロックが {} 個しか無い", pairs.len());
    all_equivalent(&pairs);
}

/// 一つの命令で、全てのレジスタ・EFLAGS・EIP を値 `value` にするブロック。
fn constant_block(nodes: Vec<Node>, value: Value) -> Block {
    let after = State { regs: [value; 8], flags: value, eip: value };
    Block { start: CODE, end: CODE, nodes, effects: Vec::new(), steps: vec![Step { first: 0, end: 0, after }], stop: Stop::Branch }
}

/// 問いの式の意味は実行 (Bin::apply、選択) と同じである: 定数の演算と、その値の定数は同値で、
/// 1 違う定数は同値でない。
#[test]
fn smt_operations_mean_what_eval_computes() {
    let mut rng = Rng::new(3);
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for round in 0..40u32 {
        for op in Bin::ALL {
            let a = rng.word();
            // シフトの量が 32 以上の場合も含める。
            let b = if round % 4 == 0 { u32::try_from(rng.below(64)).unwrap() } else { rng.word() };
            let result = op.apply(a, b);
            let computed = constant_block(vec![Node::Const(a), Node::Const(b), Node::Bin(op, Value(0), Value(1))], Value(2));
            for (value, answer) in [(result, "unsat"), (result.wrapping_add(1), "sat")] {
                queries.push(equivalence(&computed, &constant_block(vec![Node::Const(value)], Value(0))).unwrap());
                expected.push(format!("{op:?} {a:#x} {b:#x} = {value:#x}: {answer}"));
            }
        }
        let (c, a, b) = (u32::try_from(rng.below(2)).unwrap(), rng.word(), rng.word());
        let picked = if c != 0 { a } else { b };
        let select = constant_block(vec![Node::Const(c), Node::Const(a), Node::Const(b), Node::Select(Value(0), Value(1), Value(2))], Value(3));
        queries.push(equivalence(&select, &constant_block(vec![Node::Const(picked)], Value(0))).unwrap());
        expected.push(format!("select {c} {a:#x} {b:#x}: unsat"));
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), expected.len());
    for (answer, expected) in answers.iter().zip(&expected) {
        assert!(expected.ends_with(answer.as_str()), "{expected} のはずが {answer}");
    }
}

/// 問いは違いを見逃さない: statepoint のフラグ・書き込む値・読み出しの幅を変えたブロックは、同値でない。
#[test]
fn smt_finds_a_wrong_transformation() {
    let mut queries = Vec::new();
    for seed in 0..60u64 {
        let case = case(seed.wrapping_add(20_000), 6);
        let block = lift(&mut case.ram.clone(), CODE, None);
        let mut wrong = simplify(&block);
        let last = wrong.steps.len().checked_sub(1).unwrap();
        let flags = wrong.steps[last].after.flags;
        let carry = Value(u32::try_from(wrong.nodes.len()).unwrap());
        wrong.nodes.push(Node::Const(Flags::CF));
        wrong.nodes.push(Node::Bin(Bin::Xor, flags, carry));
        wrong.steps[last].after.flags = Value(carry.0.checked_add(1).unwrap());
        queries.push(equivalence(&block, &wrong).unwrap());
        // 書き込む値の、幅の中の最下位ビットを変える。
        if let Some(at) = wrong.effects.iter().position(|effect| matches!(effect, sake_ssa::ir::Effect::Store { .. })) {
            let mut store = simplify(&block);
            let one = Value(u32::try_from(store.nodes.len()).unwrap());
            store.nodes.push(Node::Const(1));
            if let sake_ssa::ir::Effect::Store { value, .. } = &mut store.effects[at] {
                store.nodes.push(Node::Bin(Bin::Xor, *value, one));
                *value = Value(one.0.checked_add(1).unwrap());
            }
            queries.push(equivalence(&block, &store).unwrap());
        }
        let mut narrow = simplify(&block);
        if let Some(sake_ssa::ir::Effect::Load { width, .. }) = narrow.effects.first_mut() {
            *width = if *width == Width::W8 { Width::W16 } else { Width::W8 };
            assert!(equivalence(&block, &narrow).is_err(), "種 {seed}: 幅の違う作用を比べた");
        }
    }
    let answers = z3(&queries);
    assert_eq!(answers.len(), queries.len());
    assert!(answers.iter().all(|answer| answer == "sat"), "違いを見逃した: {answers:?}");
}
