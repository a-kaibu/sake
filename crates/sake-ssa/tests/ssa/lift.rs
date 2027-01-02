//! 持ち上げの差分試験。

use sake_cpu::exec::BlockLimit;
use sake_ssa::eval::{Refused, eval};
use sake_ssa::ir::{Block, Node, Stop, Value};
use sake_ssa::lift::{lift, lift_recycling};
use sake_ssa::dedupe::{dedupe_loads, dedupe_loads_changed};
use sake_ssa::simplify::{simplify, simplify_dedupe_owned_recycling, simplify_owned, simplify_owned_recycling};

use sake_ssa::ir::{Effect, State, Step};

use sake_cpu::inst::Op;
use super::harness::{CODE, DATA, Case, Ram, Rng, case, compare, kind, length, sse_case, stack_case, x87_case};

mod operations;
mod refused;

/// 一つの命令で `effects` を行い、全てを値 0 にするブロック。
fn hand(nodes: Vec<Node>, effects: Vec<Effect>) -> Block {
    let end = u32::try_from(effects.len()).unwrap();
    let after = State { regs: [Value(0); 8], flags: Value(0), eip: Value(0) };
    Block { start: CODE, end: CODE, nodes, effects, steps: vec![Step { first: 0, end, after, atomicity: sake_cpu::inst::Atomicity::Plain, lazy: None }], stop: Stop::Branch }
}

/// 前のブロックの節や巨大な確保領域を、次のブロックの値として残さない。
#[test]
fn recycled_nodes_do_not_change_lift_or_simplify() {
    let mut reuse = vec![Node::Const(0xdead_beef); 31];
    let mut reused = 0;
    for seed in 0..256u64 {
        let case = case(seed, length(seed, 24));
        let expect = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
        let raw = lift_recycling(&mut case.ram.clone(), CODE, None, BlockLimit::MAX, core::mem::take(&mut reuse));
        assert_eq!(raw, expect);
        let capacity = raw.nodes.capacity();
        assert_eq!(simplify_owned_recycling(raw, Some(&mut reuse)), simplify_owned(expect));
        assert!(reuse.is_empty());
        assert!(reuse.capacity() <= 4096);
        if capacity <= 4096 {
            assert_eq!(reuse.capacity(), capacity);
            reused += 1;
        }
    }
    assert!(reused > 0);
    let sample = case(0, 2);
    let mut huge = Vec::with_capacity(8192);
    huge.push(Node::Const(u32::MAX));
    let raw = lift_recycling(&mut sample.ram.clone(), CODE, None, BlockLimit::MAX, huge);
    let expect = simplify_owned(raw.clone());
    let mut scratch = Vec::new();
    assert_eq!(simplify_owned_recycling(raw, Some(&mut scratch)), expect);
    assert_eq!(scratch.capacity(), 0);
    let mut broken = expect;
    broken.steps[0].after.eip = Value(u32::MAX);
    scratch.push(Node::Const(123));
    assert_eq!(simplify_owned_recycling(broken.clone(), Some(&mut scratch)), broken);
    assert_eq!(scratch, vec![Node::Const(123)]);
}

/// 無作為な命令の列を持ち上げたブロックと、それを簡約したブロックは、参照実行器と同じに動く。
#[test]
fn lifted_blocks_and_their_rewrites_match_the_reference() {
    let mut instructions = 0usize;
    let mut stops = [0usize; 6];
    let (mut lifted, mut kept) = (0usize, 0usize);
    let mut seen = sake_ordered::BTreeSet::new();
    for seed in 0..5000u64 {
        let case = case(seed, length(seed, 24));
        let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
        assert!(block.well_formed(), "種 {seed}: 約束が成り立たない");
        assert!(!block.steps.is_empty(), "種 {seed}: 一つも持ち上げなかった");
        instructions = instructions.wrapping_add(block.steps.len());
        let slot = match block.stop {
            Stop::Branch => 0,
            Stop::Unlifted => 1,
            Stop::Undecodable => 2,
            Stop::Limit => 3,
            Stop::Gate => 4,
            Stop::Shared => 5,
        };
        stops[slot] = stops[slot].wrapping_add(1);
        let mut eip = CODE;
        for _ in 0..block.steps.len() {
            let inst = sake_cpu::exec::fetch_decode(&mut case.ram.clone(), eip).unwrap();
            // スタックの命令は、下の型の名前で数える (どの積み下ろしに届いたかを見る)。
            seen.insert(if let Op::Stack(stack) = inst.op { kind(&stack) } else { kind(&inst.op) });
            eip = eip.wrapping_add(u32::from(inst.len));
        }
        compare(&block, &case).unwrap_or_else(|error| panic!("種 {seed} (持ち上げ): {error}"));
        let simple = simplify(&block);
        assert_eq!(simplify_owned(block.clone()), simple, "種 {seed}: 所有版と借用版の簡約");
        assert!(simple.well_formed(), "種 {seed}: 簡約で約束が崩れた");
        assert!(simple.nodes.len() <= block.nodes.len(), "種 {seed}: 簡約で値が増えた");
        lifted = lifted.wrapping_add(block.nodes.len());
        kept = kept.wrapping_add(simple.nodes.len());
        compare(&simple, &case).unwrap_or_else(|error| panic!("種 {seed} (簡約): {error}"));
        // 簡約は二度しても同じで、除く読み出しの無い重複ロードの削減は何も変えない (統括は、除いた
        // 読み出しが無ければ簡約し直さない)。
        let again = simplify(&simple);
        assert!(again == simple, "種 {seed}: 二度目の簡約でブロックが変わった\n{:?}\n{:?}", simple.nodes, again.nodes);
        let removed = match dedupe_loads_changed(&simple) {
            Some(removed) => {
                assert!(removed.effects.len() < simple.effects.len(), "種 {seed}: Some なのに読み出しが減らない");
                removed
            }
            None => simple.clone(),
        };
        assert!(removed.effects.len() < simple.effects.len() || removed == simple, "種 {seed}: 読み出しを除かずにブロックが変わった");
        let deduped = simplify(&removed);
        compare(&deduped, &case).unwrap_or_else(|error| panic!("種 {seed} (重複ロードの削減): {error}"));
        let (fused, fused_deduped) = simplify_dedupe_owned_recycling(block.clone(), None);
        assert_eq!(fused_deduped, removed.effects.len() < simple.effects.len(), "種 {seed}: 一括の読み出し除去の有無");
        assert!(fused.well_formed(), "種 {seed}: 一括の簡約で約束が崩れた");
        assert_eq!(fused.steps.len(), deduped.steps.len(), "種 {seed}: 一括の簡約で命令が変わった");
        assert_eq!(fused.effects.len(), deduped.effects.len(), "種 {seed}: 一括の簡約で作用が変わった");
        compare(&fused, &case).unwrap_or_else(|error| panic!("種 {seed} (一括の簡約と重複ロードの削減): {error}"));
        for (name, simplified) in [("簡約", &simple), ("重複ロードの削減", &deduped)] {
            if let Some(twice) = shared_twice(simplified) {
                panic!("種 {seed} ({name}): 同じ値 {twice:?} が二つ残った (共有の表が同じ値を見つけない)");
            }
        }
    }
    assert!(instructions > 10_000, "命令が {instructions} 個しか無い");
    // 持ち上げが式を共有するようになってから、簡約が除くのは畳める定数と使わない式だけ:
    // 率は小さくなったが、壊れればほぼ 0 になる (共有の前は 4 割、今は 705691 が 569538)。
    assert!(kept.wrapping_mul(10) < lifted.wrapping_mul(9), "値 {lifted} 個が {kept} 個にしか減らない");
    // 命令の生成は、持ち上げる全ての種類の命令に届く。
    let kinds = [
        "Alu", "Test", "Mov", "MovExtend", "Lea", "Xchg", "Unary", "Shift", "Setcc", "Cmov", "Push", "Pop", "Leave", "Lahf", "Sahf",
        "Flag", "Extend", "SignSplit", "Xlat", "Bswap", "Nop", "Jmp", "Jcc", "Call", "Ret", "Loop",
    ];
    let missing: Vec<&str> = kinds.into_iter().filter(|kind| !seen.contains(*kind)).collect();
    assert!(missing.is_empty(), "生成が届かない命令: {missing:?}");
    assert!(stops[0] > 100 && stops[1] > 100, "終わり方が偏っている: {stops:?}");
}

/// 種 `seed` の場合 `case` を持ち上げたブロックが約束を満たし、それと簡約・重複ロードの削減をしたブロックが参照実行器と
/// 同じに動く。持ち上げたブロックを返す。
pub(super) fn rewrites_match(seed: u64, case: &super::harness::Case) -> Block {
    let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
    assert!(block.well_formed(), "種 {seed}: 約束が成り立たない");
    compare(&block, case).unwrap_or_else(|error| panic!("種 {seed} (持ち上げ): {error}"));
    let simple = simplify(&block);
    compare(&simple, case).unwrap_or_else(|error| panic!("種 {seed} (簡約): {error}"));
    let removed = dedupe_loads_changed(&simple);
    let expect_deduped = removed.is_some();
    let deduped = simplify(&removed.unwrap_or_else(|| simple.clone()));
    compare(&deduped, case).unwrap_or_else(|error| panic!("種 {seed} (重複ロードの削減): {error}"));
    let (fused, fused_deduped) = simplify_dedupe_owned_recycling(block.clone(), None);
    assert_eq!(fused_deduped, expect_deduped, "種 {seed}: 一括の読み出し除去の有無");
    assert!(fused.well_formed(), "種 {seed}: 一括の簡約で約束が崩れた");
    compare(&fused, case).unwrap_or_else(|error| panic!("種 {seed} (一括の簡約と重複ロードの削減): {error}"));
    block
}

/// SSE の命令の列 (特別な浮動小数点の値・MXCSR の隠し・揃っていない番地・頁とメモリの終わりを跨ぐアクセス) を
/// 持ち上げたブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く (#XM で止まるときの MXCSR の
/// フラグまで)。
#[test]
fn sse_blocks_match_the_reference() {
    let (mut steps, mut simd, mut faults) = (0usize, 0usize, 0usize);
    for seed in 0..3000u64 {
        let case = sse_case(seed, length(seed, 12));
        let block = rewrites_match(seed, &case);
        steps = steps.wrapping_add(block.steps.len());
        match eval(&block, &case.cpu, &mut case.ram.clone()).unwrap().fault {
            Some(sake_ssa::eval::Fault::Trap(sake_cpu::inst::Trap::SimdError(_))) => simd = simd.wrapping_add(1),
            Some(_) => faults = faults.wrapping_add(1),
            None => {}
        }
    }
    assert!(steps > 10_000, "命令が {steps} 個しか無い");
    assert!(simd > 100 && faults > 100, "#XM {simd} 回、他の失敗 {faults} 回 (偏っている)");
}

/// x87 の命令の列 (特別な値・80 ビットだけの値・空きのレジスタ・隠していない例外・待っている例外・精度と丸めの制御・頁と
/// メモリの終わりを跨ぐアクセス) を持ち上げたブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く
/// (#MF で止まるとき、隠していない例外の FOP・FDP まで)。
#[test]
fn x87_blocks_match_the_reference() {
    let (mut steps, mut x87, mut traps, mut faults, mut unmasked) = (0usize, 0usize, 0usize, 0usize, 0usize);
    for seed in 0..4000u64 {
        let case = x87_case(seed, length(seed, 16));
        let block = rewrites_match(seed, &case);
        steps = steps.wrapping_add(block.steps.len());
        x87 = x87.wrapping_add(block.effects.iter().filter(|effect| matches!(effect, sake_ssa::ir::Effect::X87(_))).count());
        // EFLAGS を読むのは FCMOVcc だけ (ほかの命令に入口の EFLAGS を渡すと、最適化の段が遅延したフラグを毎回作る)。
        for effect in &block.effects {
            if let sake_ssa::ir::Effect::X87(step) = *effect
                && let sake_ssa::ir::Unit::X87(op) = step.op
                && !matches!(op.get(), sake_cpu::inst::x87::X87::MoveIf { .. })
            {
                let node = block.nodes.get(usize::try_from(step.flags.0).unwrap()).copied();
                assert_eq!(node, Some(Node::Const(0)), "種 {seed}: {:?} が EFLAGS を受け取る", op.get());
            }
        }
        let ran = eval(&block, &case.cpu, &mut case.ram.clone()).unwrap();
        match ran.fault {
            Some(sake_ssa::eval::Fault::Trap(sake_cpu::inst::Trap::FloatError(_))) => traps = traps.wrapping_add(1),
            Some(_) => faults = faults.wrapping_add(1),
            None => {}
        }
        if ran.cpu.fpu.pending() && !case.cpu.fpu.pending() {
            unmasked = unmasked.wrapping_add(1);
        }
    }
    assert!(x87 > 20_000, "x87 の命令が {x87} 個しか無い (命令は {steps} 個)");
    assert!(traps > 100 && faults > 100 && unmasked > 100, "#MF {traps} 回、他の失敗 {faults} 回、隠していない例外 {unmasked} 回 (偏っている)");
}

/// 命令の数の上限 (渡したもの) でブロックが終わり、その次から続けられる。
#[test]
fn a_long_run_stops_at_the_limit() {
    let mut ram = Ram::new(false);
    // NOP (0x90) を並べる。
    ram.bytes[..0x200].fill(0x90);
    for count in [1u8, 8, 16, 32, 64] {
        let limit = BlockLimit::new(usize::from(count)).unwrap();
        let block = lift(&mut ram, CODE, None, limit);
        assert_eq!((block.steps.len(), block.stop), (usize::from(count), Stop::Limit), "上限 {count}");
        let ran = eval(&block, &sake_cpu::Cpu::new(CODE), &mut ram).unwrap();
        assert_eq!(ran.cpu.eip, CODE.checked_add(u32::from(count)).unwrap(), "上限 {count}");
    }
    assert_eq!((BlockLimit::new(0), BlockLimit::new(65)), (None, None));
    let block = lift(&mut ram, CODE, None, BlockLimit::MAX);
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.eip = 0;
    assert_eq!(eval(&block, &cpu, &mut ram), Err(Refused::Elsewhere));
    cpu.eip = CODE;
    cpu.flags = sake_cpu::Flags::from_bits(sake_cpu::Flags::TF);
    assert_eq!(eval(&block, &cpu, &mut ram), Err(Refused::SingleStep));
}



/// スタックの枠を読み書きする命令の列で、重複ロードを除いたブロックは参照実行器と同じに動き、
/// 読み出しの作用が減る。
#[test]
fn deduplicated_loads_match_the_reference() {
    let (mut before, mut after) = (0usize, 0usize);
    for seed in 0..3000u64 {
        let case = stack_case(seed);
        let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
        let deduped = simplify(&dedupe_loads(&block));
        assert!(deduped.well_formed(), "種 {seed}");
        before = before.wrapping_add(block.effects.len());
        after = after.wrapping_add(deduped.effects.len());
        compare(&deduped, &case).unwrap_or_else(|error| panic!("種 {seed}: {error}"));
    }
    assert!(after.wrapping_mul(10) < before.wrapping_mul(9), "作用が {before} 個から {after} 個にしか減らない");
}

/// メモリを HLT で埋め、先頭に命令の列 `code` を置く。
fn halt_after(code: &[u8]) -> Ram {
    let mut ram = Ram::new(false);
    ram.code_mut().fill(0xF4);
    ram.bytes[..code.len()].copy_from_slice(code);
    ram
}

/// ブロックの、一語の読み出しの作用の数。
fn word_loads(block: &Block) -> usize {
    block.effects.iter().filter(|effect| matches!(effect, sake_ssa::ir::Effect::Load { .. })).count()
}

/// 列 `code` を入口の状態 `cpu` と種 `seed` のメモリから持ち上げ、簡約して削減と転送を掛けたブロック
/// (整っていることと参照実行器との一致も確かめる) と、掛ける前のブロック。
fn deduped_case(code: &[u8], cpu: sake_cpu::Cpu, seed: u64, what: &str) -> (Block, Block) {
    let mut ram = halt_after(code);
    ram.randomize_data(&mut Rng::new(seed));
    let case = Case { ram, cpu };
    let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
    let deduped = simplify(&dedupe_loads(&block));
    assert!(deduped.well_formed());
    compare(&deduped, &case).unwrap_or_else(|error| panic!("{what}: {error}"));
    (block, deduped)
}

/// 書き込んだ番地をそのまま読む列で、読み出しは書いた値に転送されて作用が減り、参照実行器と同じに動く。
#[test]
fn forwarded_loads_match_the_reference() {
    // mov [DATA], eax; mov ecx, [DATA]; mov edx, [DATA]; hlt — 読み出しは両方とも転送できる。
    let data = DATA.to_le_bytes();
    let code = [0xA3, data[0], data[1], data[2], data[3], 0x8B, 0x0D, data[0], data[1], data[2], data[3], 0x8B, 0x15, data[0], data[1], data[2], data[3]];
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(sake_cpu::Reg::Eax, 0x1234_5678);
    let (block, deduped) = deduped_case(&code, cpu, 7, "転送");
    assert_eq!((word_loads(&block), word_loads(&deduped)), (2, 0), "読み出しは両方とも転送で除ける");
}

/// 間に書き込みのある読み出しは転送しない (別名の頁で元の番地を変えうる)。広い書き込みと読み出しも同じ。
#[test]
fn forwarding_does_not_cross_an_intervening_store() {
    // mov [DATA], eax; mov [DATA+4], ebx; mov ecx, [DATA]; hlt — 間の書き込みが別名で重なりうるので転送できない。
    let data = DATA.to_le_bytes();
    let next = DATA.checked_add(4).unwrap().to_le_bytes();
    let code = [
        vec![0xA3, data[0], data[1], data[2], data[3]],
        vec![0x89, 0x1D, next[0], next[1], next[2], next[3]],
        vec![0x8B, 0x0D, data[0], data[1], data[2], data[3]],
    ]
    .concat();
    let ram = halt_after(&code);
    let case = Case { ram, cpu: sake_cpu::Cpu::new(CODE) };
    let block = simplify(&lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX));
    let deduped = simplify(&dedupe_loads(&block));
    assert_eq!(word_loads(&deduped), word_loads(&block), "間に書き込みがあれば転送しない");
    compare(&deduped, &case).unwrap_or_else(|error| panic!("転送しない: {error}"));
}

/// 広い書き込み (movsd の 8 バイト) をそのまま広く読む列で、読み出しと欄は転送されて参照実行器と同じに動く。
#[test]
fn forwarded_wide_loads_match_the_reference() {
    // movsd [esp-16], xmm1; movsd xmm2, [esp-16]; hlt
    let code: Vec<u8> = vec![0xF2, 0x0F, 0x11, 0x4C, 0x24, 0xF0, 0xF2, 0x0F, 0x10, 0x54, 0x24, 0xF0];
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(sake_cpu::Reg::Esp, DATA.checked_add(0x2000).unwrap());
    cpu.sse.xmm[1] = 0xEFCD_AB89u128 << 32 | 0x6745_2301;
    let (block, deduped) = deduped_case(&code, cpu, 11, "広い転送");
    let wides = |block: &Block| block.effects.iter().filter(|effect| matches!(effect, sake_ssa::ir::Effect::LoadWide { .. })).count();
    assert_eq!((wides(&block), wides(&deduped)), (1, 0), "広い読み出しは転送で除ける");
}

/// 簡約したブロックに二つ以上ある、読み出しでない同じ値 (簡約は全て一つに共有する)。
fn shared_twice(block: &sake_ssa::ir::Block) -> Option<sake_ssa::ir::Node> {
    let mut seen = sake_ordered::BTreeSet::new();
    block.nodes.iter().copied().filter(|node| !matches!(node, sake_ssa::ir::Node::Load(_))).find(|node| !seen.insert(*node))
}

/// ブロックと簡約したブロックが、入口の状態 `cpu` とメモリ `ram` から参照実行器と同じに動く。
fn matches_after_lifting_and_simplifying(block: &Block, ram: Ram, cpu: sake_cpu::Cpu, what: &str) {
    let case = super::harness::Case { ram, cpu };
    compare(block, &case).unwrap_or_else(|error| panic!("{what}: {error}"));
    compare(&simplify(block), &case).unwrap_or_else(|error| panic!("{what} (簡約): {error}"));
}

