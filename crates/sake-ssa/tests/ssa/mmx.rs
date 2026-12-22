//! MMX の持ち上げの検証: 持ち上げたブロックの実行が参照実行器と一致し、x87 と MMX の切り替わりの前で終わり、変換の前後が同じ結果に
//! なり、MMX の模型つきの問いが違いを見逃さない。

use sake_cpu::exec::BlockLimit;
use sake_cpu::inst::Op;
use sake_cpu::inst::mmx::Mmx;
use sake_ssa::eval::{Fault, eval};
use sake_ssa::ir::{Block, Effect, MmxStep, Stop, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;

use super::harness::{CODE, mmx_case};
use super::lift::rewrites_match;
use super::smt::{rewrites_hold, wrong_transformations_are_found};

/// MMX の命令の列 (欄の幅の端の値・x87 の値の残ったレジスタ・待っている例外・頁とメモリの終わりを跨ぐアクセス) を持ち上げた
/// ブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く (メモリへ書けなかったときの TOP まで)。
#[test]
fn mmx_blocks_match_the_reference() {
    let (mut mmx, mut traps, mut loads, mut stores) = (0usize, 0usize, 0usize, 0usize);
    for seed in 0..4000u64 {
        let case = mmx_case(seed, 1usize.wrapping_add(usize::try_from(seed % 16).unwrap()));
        let block = rewrites_match(seed, &case);
        mmx = mmx.wrapping_add(block.effects.iter().filter(|effect| matches!(effect, Effect::Mmx(_))).count());
        match eval(&block, &case.cpu, &mut case.ram.clone()).unwrap().fault {
            Some(Fault::Trap(sake_cpu::inst::Trap::FloatError(_))) => traps = traps.wrapping_add(1),
            Some(Fault::Memory(fault)) if fault.access == sake_cpu::exec::Access::Write => stores = stores.wrapping_add(1),
            Some(_) => loads = loads.wrapping_add(1),
            None => {}
        }
    }
    assert!(mmx > 20_000, "MMX の命令が {mmx} 個しか無い");
    assert!(traps > 50 && loads > 50 && stores > 10, "#MF {traps} 回、読めない {loads} 回、書けない {stores} 回 (偏っている)");
}

/// ブロックは x87 の命令と MMX の命令の切り替わりの前で終わり、次のブロックがその命令から始まる。どちらの向きも同じで、
/// 切り替わらない列は一つのブロックになる。
#[test]
fn a_block_ends_before_a_switch_between_x87_and_mmx() {
    // fld1、por mm0, mm1
    let (real, packed) = ([0xD9u8, 0xE8], [0x0Fu8, 0xEB, 0xC1]);
    let ends = |code: &[u8]| {
        let mut ram = sake_harness::Ram::new(false);
        ram.code_mut().fill(0xF4);
        ram.code_mut()[..code.len()].copy_from_slice(code);
        let block = lift(&mut ram, CODE, None, BlockLimit::MAX);
        assert!(block.well_formed());
        (block.steps.len(), block.stop, block.end.wrapping_sub(CODE))
    };
    assert_eq!(ends(&[&real[..], &real, &packed].concat()), (2, Stop::Switch, 4));
    assert_eq!(ends(&[&packed[..], &packed, &real].concat()), (2, Stop::Switch, 6));
    assert_eq!(ends(&[&packed[..], &[0x40], &packed].concat()), (3, Stop::Unlifted, 7));
}

/// 接頭辞の無い 0F の命令の全ての形 (相手がレジスタと `[EAX]`) のうち、解読できる MMX の命令は、XMM に触れる変換と MASKMOVQ の他の
/// 全てを持ち上げる。
#[test]
fn every_lifted_mmx_form_is_decoded() {
    let mut lifted = 0usize;
    for opcode in 0u8..=0xFF {
        for modrm in (0u8..=0xFF).filter(|modrm| *modrm >= 0xC0 || *modrm & 0xC7 == 0) {
            let Ok(inst) = sake_cpu::decode::decode(&[0x0F, opcode, modrm, 1], CODE) else { continue };
            let Op::Mmx(op) = inst.op else { continue };
            let kept = matches!(op, Mmx::MaskedStore { .. } | Mmx::ToXmm { .. } | Mmx::FromXmm { .. } | Mmx::FromInts { .. } | Mmx::ToInts { .. });
            assert_eq!(sake_ssa::ir::LiftedMmx::new(op).is_some(), !kept, "0F {opcode:02X} {modrm:02X}: {op:?}");
            lifted = lifted.wrapping_add(usize::from(!kept));
        }
    }
    assert!(lifted > 3000, "持ち上げる MMX の命令の形が {lifted} 個");
}

/// MMX の命令の列のブロックで、簡約の前後は同値であり、重複ロードの削減の前後は同じ結果になる。
#[test]
fn simplify_and_dedupe_are_equivalent_on_mmx_blocks() {
    rewrites_hold(0..100, |seed| mmx_case(seed.wrapping_add(90_000), 1usize.wrapping_add(usize::try_from(seed % 12).unwrap())).ram);
}

/// 崩す命令の条件。
type Wanted = fn(&MmxStep) -> bool;
/// 命令の崩し方。
type Change = fn(&mut MmxStep);

/// MMX の模型つきの問いは違いを見逃さない: 命令の番地 (どの命令か)、読む汎用レジスタの値、読み書きする番地を変えたブロックは、同じ
/// 結果にならない。
#[test]
fn outcome_finds_a_wrong_mmx_transformation() {
    let kinds = wrong_transformations_are_found(0..24, |seed| simplify(&lift(&mut mmx_case(seed.wrapping_add(95_000), 8).ram, CODE, None, BlockLimit::MAX)), |block, found| {
        let changes: [(&'static str, Wanted, Change); 4] = [
            ("命令を変える", |_| true, |step| step.at ^= 1),
            ("読む汎用レジスタの値を変える", |step| step.op.source().is_some(), |step| step.value = Value(0)),
            ("書く番地を変える", |step| step.writes(), |step| step.addr = Value(0)),
            ("読む番地を変える", |step| step.memory().is_some() && !step.writes(), |step| step.addr = Value(0)),
        ];
        for (what, wanted, change) in changes {
            let mut changed: Block = block.clone();
            let step = changed.effects.iter_mut().find_map(|effect| if let Effect::Mmx(step) = effect { wanted(step).then_some(step) } else { None });
            if let Some(step) = step {
                change(step);
                if changed.well_formed() && changed != *block {
                    found(what, changed);
                }
            }
        }
    });
    assert_eq!(kinds.len(), 4, "崩し方が全て現れない: {kinds:?}");
}
