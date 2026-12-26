//! MMX の命令の持ち上げと簡約の検証: 参照実行器と同じに動き、読み書きする MM レジスタの表 ([`LiftedMmx`]) が正しい。

use sake_cpu::exec::BlockLimit;
use sake_cpu::inst::Op;
use sake_ssa::eval::eval;
use sake_ssa::ir::{Effect, LiftedMmx, Stop, Unit, Value, X87Step};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use super::harness::{CODE, conversion_case, length, mmx_case};
use super::lift::rewrites_match;
use super::smt::wrong_transformations_are_found;

/// MMX の命令の列 (飽和・符号・シフトの量の境の値、x87 の値を持つ入口、待っている例外、頁とメモリの終わりを跨ぐアクセス) を
/// 持ち上げたブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く (TOP・空きの印・書けなかったときの
/// TOP まで)。
#[test]
fn mmx_blocks_match_the_reference() {
    let (mut mmx, mut traps, mut faults, mut kinds) = (0usize, 0usize, 0usize, sake_ordered::BTreeSet::new());
    for seed in 0..6000u64 {
        let case = mmx_case(seed, length(seed, 12));
        let block = rewrites_match(seed, &case);
        for effect in &block.effects {
            if let Effect::X87(step) = effect
                && let Unit::Mmx(op) = step.op
            {
                mmx = mmx.wrapping_add(1);
                kinds.insert(format!("{:?}", op.get()).split(' ').next().unwrap().to_owned());
            }
        }
        match eval(&block, &case.cpu, &mut case.ram.clone()).unwrap().fault {
            Some(sake_ssa::eval::Fault::Trap(sake_cpu::inst::Trap::FloatError(_))) => traps = traps.wrapping_add(1),
            Some(_) => faults = faults.wrapping_add(1),
            None => {}
        }
    }
    assert!(mmx > 15_000 && traps > 50 && faults > 100, "MMX の命令 {mmx} 個、#MF {traps} 回、他の失敗 {faults} 回 (偏っている)");
    assert_eq!(kinds.len(), 12, "持ち上げる形が全て現れない: {kinds:?}");
}

/// CVTPI2PS・CVTPI2PD・CVTPS2PI・CVTTPS2PI の列 (範囲の外と NaN、MXCSR の丸めと隠していない例外、待っている x87 の
/// 例外を含む) を持ち上げたブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く。
#[test]
fn conversions_between_mmx_and_xmm_match_the_reference() {
    let (mut steps, mut pairs, mut simd, mut pending) = (0usize, 0usize, 0usize, 0usize);
    for seed in 0..6000u64 {
        let case = conversion_case(seed, length(seed, 8));
        let block = rewrites_match(seed, &case);
        steps = steps.wrapping_add(block.steps.len());
        pairs = pairs.wrapping_add(block.effects.iter().filter(|effect| matches!(effect, Effect::Float(sake_ssa::ir::Float::ToIntPair { .. }))).count());
        match eval(&block, &case.cpu, &mut case.ram.clone()).unwrap().fault {
            Some(sake_ssa::eval::Fault::Trap(sake_cpu::inst::Trap::SimdError(_))) => simd = simd.wrapping_add(1),
            Some(sake_ssa::eval::Fault::Trap(sake_cpu::inst::Trap::FloatError(_))) => pending = pending.wrapping_add(1),
            Some(_) | None => {}
        }
    }
    assert!(steps > 8000 && pairs > 4000 && simd > 100 && pending > 100, "命令 {steps} 個、欄の変換 {pairs} 個、#XM {simd} 回、#MF {pending} 回");
}

/// PUNPCKLBW・PUNPCKLWD・PUNPCKLDQ はメモリから 4 バイトだけを読む: メモリの終わりの 4 バイトを読んでも失敗しない。
#[test]
fn a_low_unpack_reads_four_bytes() {
    for opcode in [0x60u8, 0x61, 0x62] {
        let mut ram = sake_harness::Ram::new(false);
        let last = CODE.wrapping_add(u32::try_from(ram.bytes.len()).unwrap()).wrapping_sub(4);
        // punpckl mm0, [last]
        ram.bytes[..3].copy_from_slice(&[0x0F, opcode, 0x05]);
        ram.bytes[3..7].copy_from_slice(&last.to_le_bytes());
        let block = lift(&mut ram, CODE, None, BlockLimit::new(1).unwrap());
        let mut cpu = sake_cpu::Cpu::new(CODE);
        assert_eq!(eval(&block, &cpu, &mut ram.clone()).unwrap().fault, None);
        assert!(sake_cpu::exec::step(&mut cpu, &mut ram).is_ok());
    }
}

/// MMX の命令の列のブロックで、簡約の前後は同値であり、重複ロードの削減の前後は同じ結果になる (x87 と同じ模型つきの問い)。
#[test]
fn simplify_and_dedupe_are_equivalent_on_mmx_blocks() {
    super::smt::rewrites_hold(0..60, |seed| mmx_case(seed.wrapping_add(90_000), length(seed, 10)).ram);
}

/// x87 の命令と MMX の命令は一つのブロックに混ざらない: 逆の方の命令の前で終わり、その命令から次のブロックを持ち上げられる。
/// 混ぜたブロックは約束を満たさない。
#[test]
fn x87_and_mmx_never_share_a_block() {
    // fld1 と pxor mm0,mm0
    let (x87, mmx) = ([0xD9u8, 0xE8], [0x0Fu8, 0xEF, 0xC0]);
    let block = |bytes: &[u8]| {
        let mut ram = sake_harness::Ram::new(false);
        ram.bytes[..bytes.len()].copy_from_slice(bytes);
        lift(&mut ram, CODE, None, BlockLimit::new(2).unwrap())
    };
    let first = block(&[&x87[..], &mmx[..]].concat());
    assert_eq!((first.steps.len(), first.stop), (1, Stop::Shared));
    let second = block(&[&mmx[..], &x87[..]].concat());
    assert_eq!((second.steps.len(), second.stop), (1, Stop::Shared));
    let both = block(&[&mmx[..], &mmx[..]].concat());
    assert_eq!((both.steps.len(), both.stop, both.well_formed()), (2, Stop::Limit, true));
    let Some(foreign) = first.effects.iter().find_map(|effect| if let Effect::X87(step) = effect { Some(step.op) } else { None }) else { panic!("x87 の作用が無い") };
    let mut mixed = both;
    if let Some(Effect::X87(step)) = mixed.effects.last_mut() {
        step.op = foreign;
    }
    assert!(!mixed.well_formed(), "混ざったブロックが約束を満たす");
}

/// 読む MM レジスタの表 (`LiftedMmx::reads`) に無いレジスタの値を変えても結果は変わらず、値が変わる MM レジスタは
/// `writes` のものだけ。
#[test]
fn mmx_registers_match_the_reference() {
    let mut rng = sake_harness::Rng::new(0x0A11);
    let (mut checked, mut unread) = (0usize, 0usize);
    for seed in 0..20_000u64 {
        if let Some(alone) = registers_match(seed, rng.next()) {
            checked = checked.wrapping_add(1);
            unread = unread.wrapping_add(usize::from(alone));
        }
    }
    assert!(checked > 10_000 && unread > 300, "確かめた命令 {checked} 個、読まない命令 {unread} 個");
}

/// 崩す命令の条件。
type Wanted = fn(&X87Step) -> bool;
/// 命令の崩し方。
type Change = fn(&mut X87Step);

/// MMX の命令の問いは違いを見逃さない: 命令の番地 (どの命令か)、読む値、書く番地を変えたブロックは、同じ結果にならない。
#[test]
fn outcome_finds_a_wrong_mmx_transformation() {
    let kinds = wrong_transformations_are_found(0..24, |seed| simplify(&lift(&mut mmx_case(seed.wrapping_add(95_000), 8).ram, CODE, None, BlockLimit::MAX)), |block, found| {
        let changes: [(&'static str, Wanted, Change); 3] = [
            ("命令を変える", |_| true, |step| step.at ^= 1),
            ("読んだ値の欄を入れ替える", |step| step.src[0] != step.src[1], |step| step.src.swap(0, 1)),
            ("書く番地を変える", |step| step.writes(), |step| step.addr = Value(0)),
        ];
        for (what, wanted, change) in changes {
            let mut changed = block.clone();
            let step = changed.effects.iter_mut().find_map(|effect| if let Effect::X87(step) = effect { wanted(step).then_some(step) } else { None });
            if let Some(step) = step {
                change(step);
                if changed.well_formed() && changed != *block {
                    found(what, changed);
                }
            }
        }
    });
    assert_eq!(kinds.len(), 3, "崩し方が全て現れない: {kinds:?}");
}

/// 種 `seed` の MMX の命令が、表に無い MM レジスタを読み書きしない。確かめたら、読まない命令か。
pub(super) fn registers_match(seed: u64, poison: u64) -> Option<bool> {
    let case = mmx_case(seed, 1);
    let mut ram = case.ram.clone();
    let inst = sake_cpu::exec::fetch_decode(&mut ram, CODE).unwrap();
    let Op::Mmx(op) = inst.op else { panic!("MMX の命令でない") };
    let lifted = LiftedMmx::new(op)?;
    let run = |poison: Option<u64>| {
        let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
        if let Some(poison) = poison {
            let free: Vec<u8> = (0..8).filter(|reg| lifted.reads() & (1 << reg) == 0).collect();
            let (top, empty) = (cpu.fpu.parts().top, cpu.fpu.parts().empty);
            for reg in free {
                let kept = cpu.fpu.parts().regs[usize::from(reg)];
                cpu.fpu.enter_mmx().set(reg, kept.significand ^ poison);
            }
            let parts = sake_cpu::fpu::Parts { top, empty, ..cpu.fpu.parts() };
            cpu.fpu.set_parts(parts);
        }
        let end = sake_cpu::exec::step_inst(&mut cpu, &mut ram, inst);
        (end.is_ok(), cpu, ram)
    };
    let ((ok, plain, plain_ram), (again, poisoned, poisoned_ram)) = (run(None), run(Some(poison | 1)));
    assert_eq!(ok, again);
    if !ok {
        return None;
    }
    assert!(plain_ram.bytes == poisoned_ram.bytes, "種 {seed}: {op:?} のメモリが読まないレジスタで変わる");
    for reg in sake_cpu::Reg::ALL {
        assert_eq!(plain.reg(reg), poisoned.reg(reg), "種 {seed}: {op:?} の {reg:?}");
    }
    for reg in 0..8u8 {
        if lifted.writes() == Some(reg) {
            assert_eq!(plain.fpu.mm(reg), poisoned.fpu.mm(reg), "種 {seed}: {op:?} の MM{reg} が読まないレジスタで変わる");
        } else {
            assert_eq!(plain.fpu.mm(reg), case.cpu.fpu.mm(reg), "種 {seed}: {op:?} が MM{reg} を書く");
        }
    }
    Some(lifted.reads() == 0)
}
