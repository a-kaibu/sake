//! 遅延したフラグの試験。

use sake_isa::Operands;
use sake_cpu::exec::BlockLimit;
use sake_cpu::{Cpu, Flags, Reg};
use sake_harness::{CODE, Rng};
use sake_ssa::eval::eval;
use sake_ssa::ir::{LazyKind, LazyOp};
use sake_ssa::lazy::{A, B, materialize};
use sake_ssa::lift::lift;
use sake_ssa::isa::LazyFlags;
use sake_ssa::simplify::simplify;

use super::harness::case;

/// 番号の順の全ての演算。番号は 1 から続き、演算と一対一。
fn every_code<O: LazyFlags>() -> Vec<O> {
    let known: Vec<O> = (0..=u32::from(u8::MAX)).filter_map(O::from_code).collect();
    for (op, code) in known.iter().zip(1u32..) {
        assert_eq!(op.code(), code, "{op:?}");
    }
    assert_eq!(O::from_code(u32::MAX), None);
    known
}

#[test]
fn lazy_codes_round_trip() {
    for (index, op) in LazyOp::ALL.iter().enumerate() {
        assert_eq!(op.code(), u32::try_from(index).unwrap() + 1);
        assert_eq!(LazyOp::from_code(op.code()), Some(*op));
        // CF を残す演算は偶数の番号 (状態の記憶の番号の下位ビットで見分ける)。
        assert_eq!(op.code() % 2 == 0, op.keeps_carry, "{op:?}");
    }
    assert_eq!(LazyOp::from_code(0), None);
    assert_eq!(LazyOp::from_code(49), None);
    let distinct: sake_ordered::BTreeSet<u32> = LazyOp::ALL.iter().map(|op| op.code()).collect();
    assert_eq!(distinct.len(), LazyOp::ALL.len());
    // 翻訳器が CPU の種類によらずに使う番号も一対一で、32 ビットでは上の番号と同じ。
    let known = every_code::<LazyOp>();
    assert_eq!(known, LazyOp::ALL.to_vec());
    assert_eq!(every_code::<LazyOp<sake_x64::Width>>().len(), 64);
}

/// Arm64 の遅延演算の番号は、演算・幅の六通りに一対一。
#[test]
fn arm64_lazy_codes_are_exactly_the_six_legal_recipes() {
    use sake_arm64::Size;
    use sake_ssa::arm64::{LazyNzcv, LazyNzcvKind};
    let expected = [
        (LazyNzcvKind::Add, Size::W),
        (LazyNzcvKind::Add, Size::X),
        (LazyNzcvKind::Sub, Size::W),
        (LazyNzcvKind::Sub, Size::X),
        (LazyNzcvKind::Logic, Size::W),
        (LazyNzcvKind::Logic, Size::X),
    ].map(|(kind, size)| LazyNzcv { kind, size });
    assert_eq!(LazyNzcv::ALL, expected);
    assert_eq!(every_code::<LazyNzcv>(), expected.to_vec());
    assert_eq!(LazyNzcv::from_code(0), None);
    assert_eq!(LazyNzcv::from_code(7), None);
}

/// 遅延したフラグを作るブロックの値は、参照実行器の alu (inc・dec・neg・add・sub・logic) と同じ。
#[test]
fn lazy_flags_match_the_reference_alu() {
    let mut rng = Rng::new(7);
    for op in LazyOp::ALL {
        let block = materialize(op);
        assert!(block.effects.is_empty());
        for round in 0..2000 {
            let edges = [0u32, 1, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, u32::MAX];
            let pick = |rng: &mut Rng| if rng.chance() { edges[usize::try_from(rng.below(11)).unwrap()] } else { rng.word() };
            let (a, b) = (pick(&mut rng), pick(&mut rng));
            // シフトの回数は 0 でない契約 (0 ならフラグを変えないので遅延の形にならない)。1 から 31 に写す。
            let shift = matches!(op.kind, LazyKind::Shl | LazyKind::Shr | LazyKind::Sar);
            let b = if shift { (b % 31).wrapping_add(1) } else { b };
            // シフトの引数は幅に収まる契約 (幅の外のビットはキャリーに影響するので、足し算と違ってごまかせない)。
            let a = if shift { a & op.width.mask() } else { a };
            let prior = Flags::from_bits(rng.word() & (Flags::STATUS | Flags::DF | Flags::IF)).bits();
            let mut cpu = Cpu::new(0);
            cpu.set_reg(A, a);
            cpu.set_reg(B, b);
            cpu.flags = Flags::from_bits(prior);
            let ran = eval(&block, &cpu, &mut sake_harness::Code { base: 0, bytes: &[] }).unwrap();
            let expected = op.apply(Operands { a, b }, prior);
            assert_eq!(ran.cpu.flags.bits(), expected, "{op:?} a={a:#x} b={b:#x} prior={prior:#x} ({round})");
            // 参照実行器の alu の演算の、決めるビットだけを適用したものと同じ。
            let width = op.width;
            let carry = prior & Flags::CF != 0;
            let update = match op.kind {
                LazyKind::Add => sake_cpu::alu::add(width, Operands { a, b }, false).1,
                LazyKind::Sub => sake_cpu::alu::sub(width, Operands { a, b }, false).1,
                LazyKind::Logic => sake_cpu::alu::logic(width, a).1,
                LazyKind::Adc => sake_cpu::alu::add(width, Operands { a, b }, carry).1,
                LazyKind::Sbb => sake_cpu::alu::sub(width, Operands { a, b }, carry).1,
                LazyKind::Shl => sake_cpu::alu::shift(sake_cpu::alu::Shift::Shl, width, a, sake_cpu::alu::Turns(b), Flags::from_bits(prior)).1,
                LazyKind::Shr => sake_cpu::alu::shift(sake_cpu::alu::Shift::Shr, width, a, sake_cpu::alu::Turns(b), Flags::from_bits(prior)).1,
                LazyKind::Sar => sake_cpu::alu::shift(sake_cpu::alu::Shift::Sar, width, a, sake_cpu::alu::Turns(b), Flags::from_bits(prior)).1,
            };
            assert_eq!(update.within(op.defines()).apply(Flags::from_bits(prior)).bits(), expected, "{op:?}");
            // CF を残す足し算・引き算は INC・DEC (b = 1) と同じ。
            if op.keeps_carry && b == 1 {
                let named = match op.kind {
                    LazyKind::Add => Some(sake_cpu::alu::inc(width, a).1),
                    LazyKind::Sub => Some(sake_cpu::alu::dec(width, a).1),
                    LazyKind::Logic | LazyKind::Adc | LazyKind::Sbb | LazyKind::Shl | LazyKind::Shr | LazyKind::Sar => None,
                };
                if let Some(named) = named {
                    assert_eq!(named.apply(Flags::from_bits(prior)).bits(), expected, "{op:?} は INC・DEC と同じ");
                }
            }
            assert_eq!(ran.cpu.reg(Reg::Edx), 0, "レジスタは変えない");
        }
    }
}

/// 種 `seed` の場合と、それを持ち上げて簡約したブロック。
fn simplified(seed: u64) -> (super::harness::Case, sake_ssa::ir::Block) {
    let case = case(seed, usize::try_from(seed % 16).unwrap().saturating_add(1));
    let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
    (case, block)
}

/// 持ち上げたブロックの多くの命令は遅延したフラグを持ち、eval は statepoint の値でなくその形が作る
/// フラグを使う (差分試験の全て (持ち上げ・簡約・重複ロードの削減・最適化の段) が遅延したフラグも確かめる)。
#[test]
fn lazy_flags_describe_the_statepoints() {
    let (mut steps, mut lazy) = (0usize, 0usize);
    for seed in 0..3000u64 {
        let (count, held) = broken_flags(seed);
        steps += count;
        lazy += held;
    }
    assert!(lazy * 4 > steps, "遅延したフラグが {lazy}/{steps} の命令にしかない");
}

/// 値を入口の状態 (`regs`・`flags`) と読み出しの値 `loads` で計算する。
fn values(block: &sake_ssa::ir::Block, regs: [u32; 8], flags: u32, loads: &[u32]) -> Vec<u32> {
    use sake_ssa::ir::{Input, Node};
    let mut out: Vec<u32> = Vec::with_capacity(block.nodes.len());
    for node in &block.nodes {
        let get = |value: sake_ssa::ir::Value| out[value.index()];
        let value = match *node {
            Node::Const(k) => k,
            Node::Input(Input::Reg(reg)) => regs[usize::try_from(reg.number()).unwrap()],
            Node::Input(Input::Flags) => flags,
            Node::Input(Input::FsBase) => 0x1234,
            Node::Input(Input::GsBase) => 0x5678,
            Node::Load(k) => loads[k.index()],
            Node::Bin(op, a, b) => op.apply(get(a), get(b)),
            Node::Un(op, a) => op.apply(get(a)),
            Node::Select(c, a, b) => {
                if get(c) != 0 { get(a) } else { get(b) }
            }
            Node::Wide(op, hi, lo, divisor) => op.apply(get(hi), get(lo), get(divisor)),
            Node::Packed(op) => match op.0 {},
        };
        out.push(value);
    }
    out
}

/// 要るビットの見積もりは健全: 入口の EFLAGS の要らないビットを変えても、作用と状態へ書く値の要るビットは
/// 変わらない。状態の書き方の三通りも全て現れる。
#[test]
fn demanded_bits_cover_every_observed_bit() {
    let mut rng = Rng::new(11);
    let mut writes = [0usize; 3];
    let mut free = 0usize;
    for seed in 0..4000u64 {
        let (ways, unused) = demand_covers(seed, &mut rng);
        writes.iter_mut().zip(ways).for_each(|(sum, count)| *sum += count);
        free += usize::from(unused);
    }
    assert!(writes.iter().all(|count| *count > 100), "書き方の内訳 {writes:?}");
    assert!(free > 500, "入口の状態フラグを要らないブロックが {free} しかない");
}

/// 種 `seed` のブロックの命令の数と、遅延したフラグを持つ命令の数。eval は statepoint の値を遅延した
/// 形が作る値で上書きするので、壊した statepoint の値は結果に影響しない。
pub(super) fn broken_flags(seed: u64) -> (usize, usize) {
    let (case, block) = simplified(seed);
    let counts = (block.steps.len(), block.steps.iter().filter(|step| step.lazy.is_some()).count());
    let before = eval(&block, &case.cpu, &mut case.ram.clone());
    assert!(before.is_ok(), "種 {seed}");
    // 遅延したフラグのある statepoint の EFLAGS の値を壊しても (0 にしても)、eval の結果は変わらない。
    let Some(at) = block.steps.iter().position(|step| step.lazy.is_some()) else { return counts };
    let mut broken = block.clone();
    let step = &mut broken.steps[at];
    let zero = sake_ssa::ir::Value::at(0).unwrap();
    step.after.flags = zero;
    let after = eval(&broken, &case.cpu, &mut case.ram.clone());
    assert_eq!(after.ok().map(|ran| (ran.steps, ran.cpu.flags, ran.cpu.eip)), before.ok().map(|ran| (ran.steps, ran.cpu.flags, ran.cpu.eip)), "種 {seed}: statepoint の値を壊すと結果が変わった");
    counts
}

fn entry_flags_need(block: &sake_ssa::ir::Block, need: &[u32]) -> (Option<usize>, u32) {
    let entry = block.nodes.iter().position(|node| *node == sake_ssa::ir::Node::Input(sake_ssa::ir::Input::Flags));
    (entry, entry.map_or(0, |at| need[at]))
}

fn vary_flags(block: &sake_ssa::ir::Block, rng: &mut Rng, flags_need: u32) -> (u32, Vec<u32>, Vec<u32>) {
    let regs: [u32; 8] = std::array::from_fn(|_| rng.word());
    let loads: Vec<u32> = (0..block.effects.len()).map(|_| rng.word()).collect();
    let flags = rng.word();
    let other = (flags & flags_need) | (rng.word() & !flags_need);
    (flags, values(block, regs, flags, &loads), values(block, regs, other, &loads))
}

/// 種 `seed` のブロックの要るビットの見積もりが健全。状態の書き方ごとの命令の数と、入口の状態フラグを要らないか。
pub(super) fn demand_covers(seed: u64, rng: &mut Rng) -> ([usize; 3], bool) {
    use sake_ssa::demand::{ALL, FlagsWrite, demand, demand_at, flags_write, state_uses, writes_prior};
    let (_, block) = simplified(seed);
    let mut writes = [0usize; 3];
    let effects = block.effects.iter().flat_map(|effect| effect.operands()).map(|value| (value, ALL));
    let roots: Vec<(sake_ssa::ir::Value, u32)> = effects.chain(block.steps.iter().flat_map(|step| state_uses(&block, step).into_iter().flatten())).collect();
    for step in &block.steps {
        // 状態の根は、八つのレジスタと EIP の全てのビット (EFLAGS の根は書き方で決まる)。
        let uses = state_uses(&block, step);
        let regs_and_eip: Vec<Option<(sake_ssa::ir::Value, u32)>> = step.after.regs.iter().chain([&step.after.eip]).map(|value| Some((*value, ALL))).collect();
        assert_eq!(uses[..9], regs_and_eip[..], "種 {seed}");
        let count = &mut writes[match flags_write(&block, step) {
            FlagsWrite::Unchanged => 0,
            FlagsWrite::Lazy(_) => 1,
            FlagsWrite::Value(_) => 2,
        }];
        *count = count.strict_add(1);
    }
    let need = demand(&block, roots.iter().copied());
    let (entry, flags_need) = entry_flags_need(&block, &need);
    if let Some(at) = entry {
        assert_eq!(demand_at(&block, roots.iter().copied(), sake_ssa::ir::Value::at(at).unwrap()), flags_need, "種 {seed}");
    }
    if !block.nodes.is_empty() {
        let at = usize::try_from(seed.strict_rem(u64::try_from(block.nodes.len()).unwrap())).unwrap();
        let target = sake_ssa::ir::Value::at(at).unwrap();
        assert_eq!(demand_at(&block, roots.iter().copied(), target), need[at], "種 {seed}: 値 {target:?}");
    }
    for _ in 0..8 {
        let (flags, one, two) = vary_flags(&block, rng, flags_need);
        // 前の EFLAGS を書かない遅延した形は、全ての状態フラグを決め、他のビットは入口の EFLAGS のまま。入口の EFLAGS そのものが
        // 前の値なら、全ての状態フラグを決める演算は必ず書かない。
        for lazy in block.steps.iter().filter_map(|step| step.lazy) {
            // 再構成が読むビット: 演算の決めないビットと、CF を入力とする演算 (ADC・SBB) は CF。
            let input_cf = matches!(lazy.op.kind, LazyKind::Adc | LazyKind::Sbb);
            let needs = !lazy.op.defines() | if input_cf { Flags::CF } else { 0 };
            let same = (one[lazy.prior.index()] ^ flags) & needs == 0;
            assert!(writes_prior(&block, lazy) || (same && lazy.op.defines() == Flags::STATUS), "種 {seed}: {lazy:?}");
            assert!(!writes_prior(&block, lazy) || lazy.op.keeps_carry || entry != Some(lazy.prior.index()), "種 {seed}: {lazy:?}");
        }
        for (value, bits) in &roots {
            assert_eq!(one[value.index()] & bits, two[value.index()] & bits, "種 {seed}: 値 {value:?} の要るビット {bits:#x} が入口の要らないビットで変わった");
        }
    }
    (writes, flags_need & Flags::STATUS == 0)
}

/// 実体化するフラグの根が要る入口のビットを全て含む。需要の無いビットを変えても、
/// 遅延した形を実際に計算した値は変わらない。
pub(super) fn materialized_demand_covers(seed: u64, rng: &mut Rng) {
    use sake_ssa::demand::{FlagsWrite, demand, flags_write, materialized_uses};
    let (_, block) = simplified(seed);
    let roots = block.steps.iter().flat_map(|step| materialized_uses(&block, step).into_iter().flatten());
    let need = demand(&block, roots);
    let (_, flags_need) = entry_flags_need(&block, &need);
    let (_, one, two) = vary_flags(&block, rng, flags_need);
    for step in &block.steps {
        let observed = |values: &[u32]| match flags_write(&block, step) {
            FlagsWrite::Unchanged => None,
            FlagsWrite::Value(value) => Some(values[value.index()]),
            FlagsWrite::Lazy(lazy) => Some(lazy.op.apply(Operands { a: values[lazy.a.index()], b: values[lazy.b.index()] }, values[lazy.prior.index()])),
        };
        assert_eq!(observed(&one), observed(&two), "種 {seed}: 実体化するフラグの要るビット");
    }
}
