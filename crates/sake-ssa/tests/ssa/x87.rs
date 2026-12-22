//! x87 の翻訳の検証: 持ち上げた x87 の命令の列のブロックで、簡約・重複ロードの削減の前後が同じ結果になり、x87 の模型つきの問いが
//! 違いを見逃さない。

use sake_cpu::exec::BlockLimit;
use sake_ssa::ir::{Block, Effect, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use super::harness::{CODE, x87_case};
use super::smt::{rewrites_hold, wrong_transformations_are_found};

/// x87 の命令の列のブロックで、簡約の前後は同値であり、重複ロードの削減の前後は同じ結果になる。
#[test]
fn simplify_and_dedupe_are_equivalent_on_x87_blocks() {
    rewrites_hold(0..100, |seed| x87_case(seed.wrapping_add(70_000), 1usize.wrapping_add(usize::try_from(seed % 12).unwrap())).ram);
}

/// x87 の模型つきの問いは違いを見逃さない: x87 の命令の番地 (どの命令か) を変えた、読んだ値の欄を入れ替えた、書く番地を
/// 変えたブロックは、同じ結果にならない。
#[test]
fn outcome_finds_a_wrong_x87_transformation() {
    let kinds = wrong_transformations_are_found(0..60, |seed| simplify(&lift(&mut x87_case(seed.wrapping_add(80_000), 8).ram, CODE, None, BlockLimit::MAX)), |block, found| {
        let find = |wanted: fn(&Effect) -> bool| block.effects.iter().position(wanted);
        let mut push = |what: &'static str, changed: Block| {
            if changed.well_formed() && changed != *block {
                found(what, changed);
            }
        };
        if let Some(at) = find(|effect| matches!(effect, Effect::X87(_))) {
            let mut changed = block.clone();
            if let Effect::X87(step) = &mut changed.effects[at] {
                step.at ^= 1;
            }
            push("x87 の命令を変える", changed);
        }
        if let Some(at) = find(|effect| matches!(effect, Effect::X87(step) if step.src[0] != step.src[1])) {
            let mut changed = block.clone();
            if let Effect::X87(step) = &mut changed.effects[at] {
                step.src.swap(0, 1);
            }
            push("読んだ値の欄を入れ替える", changed);
        }
        if let Some(at) = find(|effect| matches!(effect, Effect::X87(step) if step.writes())) {
            let mut changed = block.clone();
            if let Effect::X87(step) = &mut changed.effects[at] {
                step.addr = Value(0);
            }
            push("書く番地を変える", changed);
        }
    });
    assert_eq!(kinds.len(), 3, "崩し方が全て現れない: {kinds:?}");
}

/// 持ち上げる x87 の命令 (D8..DF の、相手が ST(i) と [EAX] の全ての形と FWAIT) と、その命令。
fn lifted_instructions() -> Vec<([u8; 2], sake_cpu::inst::Inst, sake_ssa::ir::Lifted)> {
    let mut found = Vec::new();
    for opcode in 0xD8u8..=0xDF {
        for modrm in (0u8..=0xFF).filter(|modrm| *modrm >= 0xC0 || *modrm & 0xC7 == 0) {
            let Ok(inst) = sake_cpu::decode::decode(&[opcode, modrm], CODE) else { continue };
            let sake_cpu::inst::Op::X87(op) = inst.op else { continue };
            if let Some(lifted) = sake_ssa::ir::Lifted::new(op) {
                found.push(([opcode, modrm], inst, lifted));
            }
        }
    }
    found
}

/// 持ち上げる x87 の命令のスタックの動き (`Lifted::moves`) は参照実行器と同じ: 全ての空きの印と二つの TOP で、
/// 読む欄の空き・積む先の埋まりのときだけ SF が立ち、そうでなければ TOP・空きの印は動きの通りに変わり、値が変わる
/// レジスタは積む先か書く欄だけ。
#[test]
fn x87_moves_match_the_reference() {
    use sake_cpu::exec::Bus;
    use sake_cpu::fpu::{Fpu, Parts};
    let instructions = lifted_instructions();
    assert!(instructions.len() > 300, "持ち上げる x87 の命令の形が {} 個", instructions.len());
    let data = sake_harness::DATA;
    let mut regs = [sake_cpu::f80::F80::default(); 8];
    for (r, reg) in (0u32..).zip(&mut regs) {
        *reg = sake_cpu::f80::F80::from_f64_bits(f64::from(r.wrapping_add(2)).to_bits()).value;
    }
    for (bytes, inst, lifted) in instructions {
        let moves = lifted.moves();
        for top in [0u8, 5] {
            for empty in 0u8..=0xFF {
                let mut ram = sake_harness::Ram::new(true);
                ram.store(CODE, &bytes).unwrap();
                ram.store(data, &1.5f64.to_le_bytes()).unwrap();
                let mut cpu = sake_cpu::Cpu::new(CODE);
                cpu.set_reg(sake_cpu::Reg::Eax, data);
                let mut fpu = Fpu::with_control(0x037F);
                fpu.set_parts(Parts { regs, empty, top, status: 0, control: 0x037F, last_ip: 0 });
                cpu.fpu = fpu;
                sake_cpu::exec::step_inst(&mut cpu, &mut ram, inst).unwrap();
                let after = cpu.fpu.parts();
                // 動きの通りに追う (読む、積む、書く、下ろす)。
                let physical = |top: u8, i: u8| top.wrapping_add(i) & 7;
                let mut fill = !empty;
                let mut at = top;
                let mut fault = false;
                let mut changed_ok = 0u8;
                for i in moves.reads.into_iter().flatten() {
                    fault |= fill & (1 << physical(at, i)) == 0;
                }
                if moves.push {
                    at = at.wrapping_add(7) & 7;
                    fault |= fill & (1 << at) != 0;
                    fill |= 1 << at;
                    changed_ok |= 1 << at;
                }
                for i in moves.writes.into_iter().flatten() {
                    fill |= 1 << physical(at, i);
                    changed_ok |= 1 << physical(at, i);
                }
                for _ in 0..moves.pops {
                    fault |= fill & (1 << at) == 0;
                    fill &= !(1 << at);
                    at = at.wrapping_add(1) & 7;
                }
                let what = format!("{bytes:02X?} {:?}、TOP {top}、空き {empty:08b}", lifted.get());
                // FXAM は空きを読んでも誤りにせず、空きの印を返す。
                let faults = fault && lifted.get() != sake_cpu::inst::x87::X87::Examine;
                assert_eq!(after.status & 0x40 != 0, faults, "{what}: スタックの誤り");
                if fault {
                    continue;
                }
                assert_eq!(after.top, at, "{what}: 後の TOP");
                assert_eq!(after.empty, !fill, "{what}: 後の空きの印");
                for r in 0..8u8 {
                    if after.regs[usize::from(r)] != regs[usize::from(r)] {
                        assert!(changed_ok & (1 << r) != 0, "{what}: R{r} が変わった");
                    }
                }
            }
        }
    }
}

/// `mov eax, [ebx+at]`、`store`、`mov ecx, [ebx+at]`、`ret` のブロックと、三つ目を `lea ecx, [eax+0]` にした (x87 の
/// 書き込みを越えて読み出しを転送した) ブロック。どちらも命令は同じ番地に並ぶ。
fn forwarded(store: [u8; 2], at: u8) -> (Block, Block) {
    use sake_cpu::exec::Bus;
    let block = |third: [u8; 3]| {
        let mut ram = sake_harness::Ram::new(true);
        ram.store(CODE, &[0x8B, 0x43, at, store[0], store[1], third[0], third[1], third[2], 0xC3]).unwrap();
        lift(&mut ram, CODE, None, BlockLimit::MAX)
    };
    (block([0x8B, 0x4B, at]), block([0x8D, 0x48, 0x00]))
}

/// x87 の書き込みの模型は書くバイトだけを変える: FIST m16・FNSTCW (2 バイト)、FST m32 (4 バイト)、FST m64 (8 バイト)、FSTP m80 (10 バイト) の
/// 直後のバイトからの読み出しは書き込みの前の読み出しに置き換えても同じ結果になり、書いた番地からの読み出しは同じに
/// ならない。
#[test]
fn an_x87_store_writes_only_its_own_bytes() {
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for (store, bytes) in [([0xDF, 0x13], 2u8), ([0xD9, 0x3B], 2), ([0xD9, 0x13], 4), ([0xDD, 0x13], 8), ([0xDB, 0x3B], 10)] {
        let (block, kept) = forwarded(store, bytes);
        queries.push(sake_ssa::smt::outcome(&block, &kept).unwrap());
        expected.push((store, "unsat"));
        let (block, overwritten) = forwarded(store, bytes.wrapping_sub(2));
        queries.push(sake_ssa::smt::outcome(&block, &overwritten).unwrap());
        expected.push((store, "sat"));
    }
    let answers = super::harness::z3(&queries);
    for (answer, (store, want)) in answers.iter().zip(&expected) {
        assert_eq!(answer, want, "{store:02X?}");
    }
    assert_eq!(answers.len(), expected.len());
}
