//! 別名の頁: 二つの仮想の頁が同じ実体を見せるとき、仮想アドレスの重ならない書き込みも前の読み出しの
//! 値を変える。重複ロードの削減はそれを越えず、メモリの模型つきの問いは越えた変換を見逃さない。

use sake_cpu::exec::BlockLimit;
use sake_cpu::exec::{Bus, step};
use sake_cpu::{Cpu, Reg};
use sake_harness::Alias;
use sake_ssa::dedupe::dedupe_loads;
use sake_ssa::eval::eval;
use sake_ssa::ir::{Bin, Block, Effect, EffectId, Node, Value};
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use sake_ssa::smt::outcome;

use super::harness::{CODE, DATA, Ram, z3};

/// DATA の次の頁。DATA の頁の別名にする。
const ALIAS: u32 = DATA.wrapping_add(0x1000);

/// `mov eax, [DATA + 0x10]`、`mov [ALIAS + 0x10], ecx`、`mov edx, [DATA + 0x10]`、`hlt` (書き込みの
/// 番地は読み出しと別の頁)。`alias` なら ALIAS の頁を DATA の頁の別名にする。
fn program(alias: bool) -> (Ram, Cpu) {
    let mut ram = Ram::new(true);
    let [d0, d1, d2, d3] = DATA.wrapping_add(0x10).to_le_bytes();
    let [a0, a1, a2, a3] = ALIAS.wrapping_add(0x10).to_le_bytes();
    let code = [0xA1, d0, d1, d2, d3, 0x89, 0x0D, a0, a1, a2, a3, 0x8B, 0x15, d0, d1, d2, d3, 0xF4];
    ram.store(CODE, &code).unwrap();
    ram.store(DATA.wrapping_add(0x10), &1u32.to_le_bytes()).unwrap();
    if alias {
        ram.alias = Some(Alias { page: ALIAS, of: DATA });
    }
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Ecx, 2);
    (ram, cpu)
}

fn loads(block: &Block) -> usize {
    block.effects.iter().filter(|effect| matches!(effect, Effect::Load { .. })).count()
}

/// 作用 `later` の読み出しを、作用 `earlier` の読み出しの値で置き換えたブロック (store を越えた削減)。
fn forwarded(block: &Block, earlier: u32, later: u32) -> Block {
    let mut out = block.clone();
    let value = |k: u32| Value(u32::try_from(block.nodes.iter().position(|node| *node == Node::Load(EffectId(k))).unwrap()).unwrap());
    let first = value(earlier);
    for node in &mut out.nodes {
        match *node {
            Node::Load(EffectId(k)) if k == later => *node = Node::Bin(Bin::Or, first, first),
            Node::Load(EffectId(k)) if k > later => *node = Node::Load(EffectId(k.wrapping_sub(1))),
            Node::Const(_) | Node::Input(_) | Node::Load(_) | Node::Bin(..) | Node::Un(..) | Node::Select(..) | Node::Wide(..) => {}
        }
    }
    out.effects.remove(usize::try_from(later).unwrap());
    for step in &mut out.steps {
        step.first = if step.first > later { step.first.wrapping_sub(1) } else { step.first };
        step.end = if step.end > later { step.end.wrapping_sub(1) } else { step.end };
    }
    assert!(out.well_formed());
    out
}

/// 別名の頁へ書くと、参照実行器の二度目の読み出しは書いた値を返す。持ち上げて重複ロードの削減を
/// 通したブロックも同じ値を返し、読み出しを二つとも残す。
#[test]
fn a_store_through_an_alias_is_seen_by_the_next_load() {
    let (mut ram, mut reference) = program(true);
    for _ in 0..3 {
        step(&mut reference, &mut ram).unwrap();
    }
    assert_eq!((reference.reg(Reg::Eax), reference.reg(Reg::Edx)), (1, 2));

    let (mut ram, cpu) = program(true);
    let block = simplify(&lift(&mut ram.clone(), CODE, None, BlockLimit::MAX));
    let deduped = simplify(&dedupe_loads(&block));
    assert_eq!(loads(&deduped), 2, "書き込みを越えて読み出しを除いた");
    let got = eval(&deduped, &cpu, &mut ram).unwrap().cpu;
    assert_eq!((got.reg(Reg::Eax), got.reg(Reg::Edx)), (1, 2));
}

/// メモリの模型は頁の別名を表す: 別の頁への書き込みを越えた削減は同じ結果にならない (`sat`)。書き込みの
/// 無いところの削減 (同じ番地の読み出しが続く) は同じ結果になる (`unsat`)。
#[test]
fn the_memory_model_finds_a_load_forwarded_across_an_aliased_store() {
    let (ram, _) = program(false);
    let block = simplify(&lift(&mut ram.clone(), CODE, None, BlockLimit::MAX));
    assert_eq!(block.effects.len(), 3);
    let across = forwarded(&block, 0, 2);
    // 読み出しを二つ続けたブロック: mov eax, [DATA + 0x10]、mov edx, [DATA + 0x10]、hlt。
    let mut twice = Ram::new(true);
    let [d0, d1, d2, d3] = DATA.wrapping_add(0x10).to_le_bytes();
    twice.store(CODE, &[0xA1, d0, d1, d2, d3, 0x8B, 0x15, d0, d1, d2, d3, 0xF4]).unwrap();
    let plain = simplify(&lift(&mut twice, CODE, None, BlockLimit::MAX));
    let kept = simplify(&dedupe_loads(&plain));
    assert_eq!(loads(&kept), 1);
    let answers = z3(&[outcome(&block, &across).unwrap(), outcome(&plain, &kept).unwrap()]);
    assert_eq!(answers, ["sat", "unsat"]);
}

/// x87 の命令の書き込み (FSTP) も、前の読み出しの値を変える: `mov eax, [DATA + 0x10]`、`fld1`、
/// `fstp dword [DATA + 0x10]`、`mov edx, [DATA + 0x10]` の二度目の読み出しは 1.0 のビットを返し、重複ロードの
/// 削減は書き込みを越えて読み出しを除かない。
#[test]
fn an_x87_store_is_seen_by_the_next_load() {
    let mut ram = Ram::new(true);
    let [d0, d1, d2, d3] = DATA.wrapping_add(0x10).to_le_bytes();
    let code = [0xA1, d0, d1, d2, d3, 0xD9, 0xE8, 0xD9, 0x1D, d0, d1, d2, d3, 0x8B, 0x15, d0, d1, d2, d3, 0xF4];
    ram.store(CODE, &code).unwrap();
    ram.store(DATA.wrapping_add(0x10), &1u32.to_le_bytes()).unwrap();
    let cpu = Cpu::new(CODE);
    let mut reference = cpu;
    let mut memory = ram.clone();
    for _ in 0..4 {
        step(&mut reference, &mut memory).unwrap();
    }
    assert_eq!((reference.reg(Reg::Eax), reference.reg(Reg::Edx)), (1, 1.0f32.to_bits()));
    let block = simplify(&lift(&mut ram.clone(), CODE, None, BlockLimit::MAX));
    let deduped = simplify(&dedupe_loads(&block));
    assert_eq!(loads(&deduped), 2, "x87 の書き込みを越えて読み出しを除いた");
    let got = eval(&deduped, &cpu, &mut ram).unwrap().cpu;
    assert_eq!((got.reg(Reg::Eax), got.reg(Reg::Edx)), (1, 1.0f32.to_bits()));
}
