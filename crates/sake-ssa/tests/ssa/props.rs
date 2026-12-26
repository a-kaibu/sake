//! 走るたびに新しい種で確かめる性質。種ごとの確かめは各々の試験の関数が持つ (そちらは決まった種で、現れるべき形が全て現れる
//! ことも確かめる)。失敗すると、命令の数が最も少ない場合まで縮む。

use proptest::prelude::*;
use sake_cpu::Flags;
use sake_cpu::exec::BlockLimit;
use sake_ssa::arm64::{self, with_values};
use sake_ssa::dedupe::{dedupe_loads, dedupe_loads_changed};
use sake_ssa::eval::eval;
use sake_ssa::isa::{Word, X86};
use sake_ssa::ir::{Block, Effect, Kind, LazyKind, LazyOp, Lifted, Node, Unit, Value, Wide};
use sake_ssa::lazy::materialize;
use sake_ssa::lift::{lift, lift_bytes, lift_recycling};
use sake_ssa::simplify::{simplify, simplify_owned, simplify_owned_recycling};
use sake_ssa::smt::{equivalence, outcome};
use sake_ssa::x64;
use sake_harness::{Observed, Rng, Seen};

use super::harness::{CODE, Case, case, compare, mmx_case, reference, sse_case, stack_case, x87_case, z3};
use super::lift::rewrites_match;

/// 命令の列の種類。
#[derive(Clone, Copy, Debug)]
enum Shape {
    Integer,
    Sse,
    X87,
    Mmx,
    Stack,
}

/// ブロックの作用が読む・書くメモリのバイト数。XMM と MMX の値を書く作用も数える (x87 の命令が書くなら `None`)。
fn touched(block: &Block) -> Option<[u32; 2]> {
    let [mut read, mut written] = [0u32; 2];
    for effect in &block.effects {
        match *effect {
            Effect::Load { .. } => read = read.saturating_add(effect.access().map_or(0, |(_, width)| width.bytes())),
            Effect::LoadWide { addr: _, span } => read = read.saturating_add(span.bytes()),
            Effect::Store { .. } => written = written.saturating_add(effect.access().map_or(0, |(_, width)| width.bytes())),
            Effect::StoreWide { addr: _, chunk } => written = written.saturating_add(chunk.span().bytes()),
            Effect::X87(step) => match step.op {
                Unit::Mmx(op) => written = written.saturating_add(op.stored_bits().unwrap_or(0) >> 3),
                Unit::X87(_) if step.writes() => return None,
                Unit::X87(_) => {}
            },
            Effect::Trap { .. } | Effect::LoadLane { .. } | Effect::XmmLoad { .. } | Effect::XmmStore { .. } | Effect::Mxcsr | Effect::Float(_) | Effect::X87Wait => {
                if effect.access().is_some() {
                    return None;
                }
            }
        }
    }
    Some([read, written])
}

/// `case` の命令を `steps` 個、参照実行器で実行し、成功した読み書きのバイト数を数える (途中で止まれば `None`)。
fn moved(case: &Case, steps: usize) -> Option<[u32; 2]> {
    let mut cpu = case.cpu;
    let mut ram = case.ram.clone();
    let mut bytes = [0u32; 2];
    let mut bus = Observed {
        bus: &mut ram,
        seen: |seen, _, len, _| {
            let at = match seen {
                Seen::Load => 0usize,
                Seen::Store => 1,
            };
            bytes[at] = bytes[at].saturating_add(u32::try_from(len).unwrap());
        },
    };
    for _ in 0..steps {
        sake_cpu::exec::step(&mut cpu, &mut bus).ok()?;
    }
    Some(bytes)
}

/// 種類と種と命令の数から作る、32 ビットの命令の列の場合。
fn made((shape, seed, count): (Shape, u64, usize)) -> Case {
    match shape {
        Shape::Integer => case(seed, count),
        Shape::Sse => sse_case(seed, count),
        Shape::X87 => x87_case(seed, count),
        Shape::Mmx => mmx_case(seed, count),
        Shape::Stack => stack_case(seed),
    }
}

fn plans() -> impl Strategy<Value = (Shape, u64, usize)> {
    (prop::sample::select(&[Shape::Integer, Shape::Sse, Shape::X87, Shape::Mmx, Shape::Stack][..]), any::<u64>(), 1..24usize)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 600, ..ProptestConfig::default() })]

    /// 32 ビットのブロックとその変換は参照実行器と同じに動く。使い回した領域でも同じブロックになり、二度目の簡約は何も変えない。
    #[test]
    fn x86_rewrites_match_the_reference(plan in plans(), junk in 0..64usize) {
        let case = made(plan);
        let block = rewrites_match(plan.1, &case);
        let mut reuse = vec![Node::Const(0xDEAD_BEEF); junk];
        let raw = lift_recycling(&mut case.ram.clone(), CODE, None, BlockLimit::MAX, core::mem::take(&mut reuse));
        prop_assert_eq!(&raw, &block);
        let simple = simplify(&block);
        prop_assert_eq!(&simplify_owned_recycling(raw, Some(&mut reuse)), &simple);
        prop_assert_eq!(&simplify_owned(block), &simple);
        prop_assert_eq!(&simplify(&simple), &simple);
        // 重複ロードの削減は、読み出しを減らすか、何も変えない。
        let removed = dedupe_loads_changed(&simple);
        prop_assert!(removed.as_ref().is_none_or(|removed| removed.effects.len() < simple.effects.len()));
        prop_assert_eq!(removed.unwrap_or_else(|| simple.clone()), dedupe_loads(&simple));
        prop_assert!(compare(&simple, &case).is_ok());
    }

    /// 値の時刻は、使う値の時刻以上で、読み出しの値はその作用のすぐ後。時刻の順に並べても、どの値も使う値より後に来る。
    /// 作用は、自分より前に決まる値だけを使う。
    #[test]
    fn values_are_known_before_their_use(plan in plans()) {
        let case = made(plan);
        let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
        prop_assert!(block.well_formed());
        let (order, times) = block.schedule().unwrap();
        prop_assert_eq!(block.checked_times(), Some(times.clone()));
        let mut placed = vec![usize::MAX; block.nodes.len()];
        for (slot, at) in order.iter().enumerate() {
            prop_assert_eq!(placed[*at], usize::MAX);
            placed[*at] = slot;
        }
        for (at, node) in block.nodes.iter().enumerate() {
            let used: Vec<Value> = match *node {
                Node::Bin(_, a, b) => vec![a, b],
                Node::Un(_, a) => vec![a],
                Node::Select(a, b, c) | Node::Wide(_, a, b, c) => vec![a, b, c],
                Node::Const(_) | Node::Input(_) | Node::Load(_) => Vec::new(),
                Node::Packed(op) => match op.0 {},
            };
            let latest = used.iter().map(|value| times[value.index()]).max().unwrap_or(0);
            prop_assert_eq!(times[at], if let Node::Load(effect) = node { effect.0.wrapping_add(1) } else { latest });
            prop_assert!(used.iter().all(|value| placed[value.index()] < placed[at]));
        }
        let mut read = Vec::new();
        for (at, effect) in (0u32..).zip(&block.effects) {
            prop_assert!(effect.operands().all(|value| times[value.index()] <= at));
            read.extend(effect.operands());
        }
        for step in &block.steps {
            read.extend(step.after.regs.iter().chain([&step.after.flags, &step.after.eip]).copied());
            read.extend(step.lazy.into_iter().flat_map(sake_ssa::ir::Lazy::values));
        }
        prop_assert_eq!(block.roots().collect::<Vec<_>>().len(), read.len());
        prop_assert!(block.roots().all(|root| read.contains(&root)));
    }

    /// 作用の読み書きのバイト数は、参照実行器のアクセスと同じ。XMM や x87 の状態に触れないというブロックは、その状態を
    /// 変えず、その状態を変えても他が変わらない。
    #[test]
    fn effects_say_what_they_touch(plan in plans(), limit in prop::sample::select(&[1usize, 24][..]), poison in 1..=u64::MAX) {
        let mut case = made(plan);
        let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::new(limit).unwrap());
        if let (Some(told), Some(seen)) = (touched(&block), moved(&case, block.steps.len())) {
            prop_assert_eq!(told, seen);
        }
        let run = |case: &Case| reference(&case.cpu, &mut case.ram.clone(), block.steps.len(), (block.start, block.end));
        let first = run(&case);
        let [xmm, x87] = [block.effects.iter().any(|effect| effect.touches_xmm()), block.effects.iter().any(|effect| effect.touches_x87())];
        match plan.0 {
            Shape::Integer | Shape::Mmx => {}
            Shape::Stack => prop_assert!(!xmm && !x87),
            Shape::Sse => prop_assert!(!x87),
            Shape::X87 => prop_assert!(!xmm),
        }
        let kept = case.cpu;
        if !xmm {
            for reg in &mut case.cpu.sse.xmm {
                *reg ^= u128::from(poison);
            }
        }
        if !x87 {
            let mut parts = kept.fpu.parts();
            for reg in &mut parts.regs {
                reg.significand ^= poison;
            }
            // 隠していない例外を待たせる (FWAIT も含めて、x87 に触れる命令なら止まる)。
            (parts.status, parts.control) = (parts.status | 0x3F, parts.control & !0x3F);
            case.cpu.fpu.set_parts(parts);
        }
        let changed = case.cpu;
        let again = run(&case).map(|mut ran| {
            if !xmm {
                assert_eq!(ran.cpu.sse, changed.sse);
                ran.cpu.sse = kept.sse;
            }
            if !x87 {
                assert_eq!(ran.cpu.fpu, changed.fpu);
                ran.cpu.fpu = kept.fpu;
            }
            ran
        });
        prop_assert_eq!(again, first);
    }

    /// x87 の命令は、表の通りに TOP を動かし、表の欄だけを書き、表の欄だけを読む。
    #[test]
    fn stack_moves_match_the_reference(seed in any::<u64>(), poison in 1..=u64::MAX) {
        let case = x87_case(seed, 1);
        let inst = sake_cpu::exec::fetch_decode(&mut case.ram.clone(), CODE).unwrap();
        let sake_cpu::inst::Op::X87(op) = inst.op else { return Ok(()) };
        let Some(moves) = Lifted::new(op).map(Lifted::moves) else { return Ok(()) };
        let before = case.cpu.fpu.parts();
        // ST(i) の物理的な番号 (`top` は先頭)。
        let place = |top: u8, i: u8| usize::from(top.wrapping_add(i) & 7);
        let read: Vec<usize> = moves.reads.into_iter().flatten().map(|i| place(before.top, i)).collect();
        let run = |poison: u64| {
            let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
            let mut parts = before;
            for (at, reg) in parts.regs.iter_mut().enumerate() {
                if !read.contains(&at) {
                    reg.significand ^= poison;
                }
            }
            cpu.fpu.set_parts(parts);
            let ok = sake_cpu::exec::step_inst(&mut cpu, &mut ram, inst).is_ok();
            (ok, cpu, ram.bytes)
        };
        let ((ok, plain, memory), (again, poisoned, other)) = (run(0), run(poison));
        prop_assert_eq!((ok, &memory), (again, &other));
        let (after, twin) = (plain.fpu.parts(), poisoned.fpu.parts());
        prop_assert_eq!((after.status, after.top, after.empty), (twin.status, twin.top, twin.empty));
        // 隠していない例外は、値を書かずに止まる (命令ごとに、止まる前に動かしたかは参照実行器の試験が見る)。
        if !ok || after.status & !before.control & 0x3F != 0 {
            return Ok(());
        }
        // 角度が 2^63 以上の FSINCOS と FPTAN は、C2 を立てるだけで何も動かさない。
        if moves.push && matches!(op, sake_cpu::inst::x87::X87::Trig(_)) && after.status & sake_cpu::fpu::C2 != 0 {
            prop_assert_eq!((after.regs, after.top, after.empty), (before.regs, before.top, before.empty));
            return Ok(());
        }
        let pushed = before.top.wrapping_sub(u8::from(moves.push));
        prop_assert_eq!(usize::from(after.top), place(pushed, moves.pops));
        let mut written: Vec<usize> = moves.writes.into_iter().flatten().map(|i| place(pushed, i)).collect();
        if moves.push {
            written.push(place(pushed, 0));
        }
        for at in 0..8 {
            if written.contains(&at) {
                prop_assert_eq!(after.regs[at], twin.regs[at]);
            } else {
                prop_assert_eq!(after.regs[at], before.regs[at]);
            }
        }
    }

    /// バイトの列からの持ち上げは、そのバイトだけを読めるメモリからの持ち上げと同じ。
    #[test]
    fn bytes_lift_like_the_memory_that_holds_them(plan in plans(), kept in 0..200usize) {
        let case = made(plan);
        let bytes = &case.ram.bytes[..kept];
        prop_assert_eq!(lift_bytes(CODE, bytes, None, BlockLimit::MAX), lift(&mut sake_harness::Code { base: CODE, bytes }, CODE, None, BlockLimit::MAX));
    }

    /// 解読だけで決めた扱い・区切り・外形は、持ち上げの実際と同じ。
    #[test]
    fn decoding_alone_tells_where_a_block_ends(seed in any::<u64>()) {
        let mut rng = Rng::new(seed);
        super::support::support_is_lifted(&mut rng);
        super::support::extent_ends(&mut rng);
        super::support::outline_agrees(&mut rng);
        super::x64::reach_ends(sake_harness::wide::CODE, &mut rng);
        super::arm64::reach_ends(&mut rng);
        super::wide::outline_agrees::<x64::X64>(x64::lift::lift, x64::lift::outline, seed, &mut rng);
        super::wide::outline_agrees::<arm64::Arm64>(arm64::lift::lift, arm64::lift::outline, seed, &mut rng);
    }

    /// 要るビットの見積もりは健全で、遅延したフラグは壊すと拒まれ、MMX の命令は表のレジスタだけを読み書きする。
    #[test]
    fn the_summaries_of_a_block_are_sound(seed in any::<u64>()) {
        let mut rng = Rng::new(seed);
        super::lazy::demand_covers(seed, &mut rng);
        super::lazy::broken_flags(seed);
        super::mmx::registers_match(seed, rng.next());
    }

    /// 64 ビットの CPU のブロックとその変換も、参照実行器と同じに動く。
    #[test]
    fn wide_rewrites_match_the_reference(seed in any::<u64>(), count in 1..16usize) {
        let case = super::wide::case(super::x64::block, seed, count);
        super::wide::rewrites_match(super::x64::block, seed, &case);
        let case = super::wide::case(super::arm64::block, seed, count);
        let (block, _, _) = super::wide::rewrites_match(super::arm64::block, seed, &case);
        let kinds = block.kinds();
        prop_assert_eq!(kinds.len(), block.nodes.len());
        for step in &block.steps {
            prop_assert!(step.after.x.iter().chain([&step.after.sp, &step.after.nzcv]).all(|value| kinds[value.index()] == Kind::Word));
            prop_assert!(step.after.v.iter().all(|value| kinds[value.0.index()] == Kind::Vector));
        }
        // Arm64 の状態は、入口の状態ごとの値から元に戻る。
        prop_assert_eq!(with_values(&case.cpu, |input| Some(input.read(&case.cpu))), Some(case.cpu));
    }

    /// 一語と 128 ビットの演算の値は、整数の列で書いた定義と同じで、簡約はその値を変えない。
    #[test]
    fn operations_mean_their_definitions(seed in any::<u64>()) {
        let mut rng = Rng::new(seed);
        super::words::operations_hold::<u32>(&mut rng);
        super::words::operations_hold::<u64>(&mut rng);
        super::vectors::nodes_are_defined(&mut rng);
        super::vectors::folds_keep(&mut rng);
    }

    /// 定数で割る「掛ける数」は、どの被除数でも割り算と同じ商を作り、入口の状態の番号は一対一。
    #[test]
    fn a_multiplier_divides_every_word(n in any::<u64>(), divisor in any::<u64>(), shift in 0..64u32, number in any::<u8>()) {
        let divisor = divisor >> shift;
        super::words::multiplier_divides::<u64>(n, divisor);
        super::words::multiplier_divides::<u32>(n.low(), divisor.low());
        let input = arm64::Input::numbered(number);
        prop_assert_eq!(input.map(arm64::Input::number), (number < 71).then_some(number));
    }

    /// 遅延したフラグの演算の番号は一対一で、作った式は参照実行器の alu と同じ値になる。
    #[test]
    fn a_lazy_operation_becomes_its_formula(op in prop::sample::select(&LazyOp::ALL[..]), code in 0..40u32, a in any::<u32>(), b in any::<u32>(), prior in any::<u32>().prop_map(|bits| bits & !Flags::TF)) {
        prop_assert_eq!(LazyOp::from_code(op.code()), Some(op));
        prop_assert_eq!(LazyOp::from_code(code).map(LazyOp::code), (1..=18).contains(&code).then_some(code));
        prop_assert_eq!(op.defines() & Flags::CF == 0, op.keeps_carry);
        let mut cpu = sake_cpu::Cpu::new(0);
        cpu.set_reg(sake_ssa::lazy::A, a);
        cpu.set_reg(sake_ssa::lazy::B, if op.kind == LazyKind::Logic { 0 } else { b });
        cpu.flags = Flags::from_bits(prior);
        let block = materialize(op);
        let ran = eval(&block, &cpu, &mut sake_harness::Code { base: 0, bytes: &[] }).unwrap();
        prop_assert_eq!(ran.cpu.flags.bits(), op.apply(a, b, cpu.flags.bits()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 6, ..ProptestConfig::default() })]

    /// z3 に、無作為なブロックの簡約と重複ロードの削減、定数の割り算の置き換えが同値であることを確かめさせる。
    #[test]
    fn a_solver_agrees_that_rewrites_are_equivalent(plans in prop::collection::vec((plans(), any::<u64>(), 0..64u32), 8)) {
        let mut queries = Vec::new();
        for ((shape, seed, count), divisor, shift) in plans {
            let case = made((shape, seed, (count & 7).strict_add(1)));
            let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
            let simple = simplify(&block);
            queries.push(equivalence(&block, &simple).unwrap());
            queries.push(outcome(&simple, &dedupe_loads(&simple)).unwrap());
            let divisor = (divisor >> shift).max(1);
            for op in [Wide::DivU, Wide::DivS] {
                queries.push(super::words::division_query::<X86>(op, divisor.low()));
                queries.push(super::words::division_query::<x64::X64>(op, divisor));
            }
        }
        let answers = z3(&queries);
        prop_assert_eq!(answers, vec!["unsat"; queries.len()]);
    }
}
