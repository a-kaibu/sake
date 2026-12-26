//! 持ち上げの差分試験。

use sake_cpu::exec::BlockLimit;
use sake_cpu::exec::Bus;
use sake_ssa::eval::{Refused, eval};
use sake_ssa::ir::{Block, EffectId, Node, Stop, Value};
use sake_ssa::lift::{lift, lift_recycling};
use sake_ssa::dedupe::{dedupe_loads, dedupe_loads_changed};
use sake_ssa::simplify::{simplify, simplify_owned, simplify_owned_recycling};

use sake_cpu::{Reg, Width};
use sake_cpu::ieee::Size;
use sake_ssa::ir::{Effect, Float, Input, Span, State, Step};

use super::harness::{CODE, Ram, case, compare, kind, length, sse_case, stack_case, x87_case};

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
            seen.insert(kind(&inst.op));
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
        for (name, simplified) in [("簡約", &simple), ("重複ロードの削減", &deduped)] {
            if let Some(twice) = shared_twice(simplified) {
                panic!("種 {seed} ({name}): 同じ値 {twice:?} が二つ残った (共有の表が同じ値を見つけない)");
            }
        }
    }
    assert!(instructions > 10_000, "命令が {instructions} 個しか無い");
    // 簡約は値の 4 割より多くを除く (定数・幅の切り詰め・使わない式)。
    assert!(kept.wrapping_mul(5) < lifted.wrapping_mul(3), "値 {lifted} 個が {kept} 個にしか減らない");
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
    let deduped = simplify(&dedupe_loads(&simple));
    compare(&deduped, case).unwrap_or_else(|error| panic!("種 {seed} (重複ロードの削減): {error}"));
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

/// 読めない命令の前で終わる。
#[test]
fn a_block_stops_before_an_unreadable_instruction() {
    let mut ram = Ram::new(false);
    // データの領域の手前で 1 バイトの命令が終わり、次の命令は実行できない領域にある。
    let at = usize::try_from(super::harness::DATA.checked_sub(CODE).unwrap()).unwrap();
    ram.bytes[at.checked_sub(2).unwrap()..at].fill(0x90);
    let start = super::harness::DATA.checked_sub(2).unwrap();
    let block = lift(&mut ram, start, None, BlockLimit::MAX);
    assert_eq!((block.steps.len(), block.stop), (2, Stop::Undecodable));
    let mut probe = [0u8; 1];
    assert!(ram.fetch(super::harness::DATA, &mut probe).is_err());
}

/// 値の番号の約束を崩したブロックは、約束の検査と実行が拒む。
#[test]
fn malformed_blocks_are_refused() {
    let case = case(7, 8);
    let block = lift(&mut case.ram.clone(), CODE, None, BlockLimit::MAX);
    assert!(block.well_formed());
    assert_eq!(block.checked_times(), block.times());
    let mut breaks: Vec<Block> = Vec::new();
    // 後の値を使う値。
    let mut forward = block.clone();
    let last = Value(u32::try_from(forward.nodes.len()).unwrap());
    forward.nodes.push(Node::Bin(sake_ssa::ir::Bin::Add, last, last));
    breaks.push(forward);
    // 作用の範囲が全ての作用を覆わない。
    let mut uncovered = block.clone();
    uncovered.effects.push(Effect::Load { width: Width::W8, addr: Value(0) });
    breaks.push(uncovered);
    // statepoint が無い値を指す。
    let mut dangling = block.clone();
    dangling.steps[0].after.eip = Value(u32::MAX);
    breaks.push(dangling);
    // 作用の無い読み出しの値。
    let mut orphan = block;
    orphan.nodes.push(Node::Load(EffectId(u32::MAX)));
    breaks.push(orphan);
    // 読み出しの番地が、その読み出しの値を使う。
    let own = Effect::Load { width: Width::W32, addr: Value(1) };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(0))], vec![own]));
    // 命令の書き込みの後に読み出しがある (命令の途中でメモリが変わる)。
    let store = Effect::Store { width: Width::W8, addr: Value(0), value: Value(0) };
    let load = Effect::Load { width: Width::W8, addr: Value(0) };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![store, load]));
    // 前に広い読み出しの無い欄の読み出し。
    let lane = Effect::LoadLane { of: EffectId(0), lane: 0 };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![load, lane]));
    // 広い読み出しの欄の数の外の欄。
    let wide = Effect::LoadWide { addr: Value(0), span: Span::Eight };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![wide, Effect::LoadLane { of: EffectId(0), lane: 2 }]));
    // XMM を書いた後に止まりうる作用 (命令が途中で止まると XMM の書き込みが残る)。
    let xmm = Effect::XmmStore { xmm: 1, lane: 0, value: Value(0) };
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(1))], vec![xmm, load]));
    // メモリへの書き込みの後の XMM の書き込み (書き込みが実行中の命令を変えると、最適化の段はその場で抜ける)。
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax))], vec![store, xmm]));
    // 浮動小数点の作用 (XMM へ書く) の後の浮動小数点の作用。
    let float = Effect::Float(Float::FromInt { size: Size::Double, dst: 0, value: Value(0) });
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax))], vec![float, float]));
    // 値を返さない作用 (書き込み) の値を読む。
    breaks.push(hand(vec![Node::Input(Input::Reg(Reg::Eax)), Node::Load(EffectId(0))], vec![store]));
    for (at, broken) in breaks.iter().enumerate() {
        assert_eq!(broken.checked_times(), None, "時の表を返した: {at}");
        assert!(!broken.well_formed(), "{at} 番目の崩し方を受け入れた");
        assert_eq!(simplify_owned(broken.clone()), *broken, "不正なブロックの所有版: {at}");
        assert_eq!(eval(broken, &case.cpu, &mut case.ram.clone()), Err(Refused::Malformed), "{at}");
        assert_eq!(dedupe_loads_changed(broken), None, "不正なブロックを変えた: {at}");
        assert_eq!(dedupe_loads(broken), *broken, "不正なブロックの戻り値: {at}");
    }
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

/// BSF・BSR (32 ビットと 16 ビット、レジスタとメモリ) は、調べる値が 0 なら宛先を変えず ZF だけを立て、
/// 0 でなければ最も下・上の 1 のビットの位置を書く。どの値でも持ち上げたブロックと簡約したブロックは
/// 参照実行器と同じに動く (無作為な列では調べる値が 0 になることがほとんど無いので、ここで 0 を選ぶ)。
#[test]
fn bit_scans_keep_the_destination_when_the_source_is_zero() {
    use sake_cpu::Cpu;
    use sake_harness::DATA;
    // bsf eax, ecx / bsr eax, ecx / bsf ax, cx / bsr ax, cx / bsf eax, [esi] / bsr eax, [esi]
    let scans: [&[u8]; 6] = [&[0x0F, 0xBC, 0xC1], &[0x0F, 0xBD, 0xC1], &[0x66, 0x0F, 0xBC, 0xC1], &[0x66, 0x0F, 0xBD, 0xC1], &[0x0F, 0xBC, 0x06], &[0x0F, 0xBD, 0x06]];
    for bytes in scans {
        for source in [0u32, 1, 0x8000_0000, 0x0001_0000, 0x0000_8000, 0x00F0_0F00, u32::MAX] {
            let mut ram = Ram::new(false);
            ram.code_mut().fill(0xF4);
            ram.bytes[..bytes.len()].copy_from_slice(bytes);
            let mut cpu = Cpu::new(CODE);
            cpu.set_reg(Reg::Eax, 0x1234_5678);
            cpu.set_reg(Reg::Ecx, source);
            cpu.set_reg(Reg::Esi, DATA);
            ram.data_mut()[..4].copy_from_slice(&source.to_le_bytes());
            let block = lift(&mut ram.clone(), CODE, None, BlockLimit::MAX);
            assert_eq!(block.steps.len(), 1, "{bytes:02X?}");
            matches_after_lifting_and_simplifying(&block, ram, cpu, &format!("{bytes:02X?} {source:#x}"));
        }
    }
}

/// ROL・ROR (8・16・32 ビット、即値と CL) は、どの回数でも持ち上げたブロックと簡約したブロックが参照実行器と同じに
/// 動く: 回数は 32 で割った余りで、0 ならフラグを変えず、0 でなければ幅で割り切れても CF と OF を変える (無作為な列では
/// 幅の倍数の回数がまれなので、ここで全ての回数を通す)。
#[test]
fn rotates_match_the_reference_for_every_count() {
    use sake_cpu::{Cpu, Flags};
    // /0 は ROL、/1 は ROR。
    for modrm in [0xC0u8, 0xC8] {
        for count in 0..=40u8 {
            // 即値 (C0・C1) と CL (D2・D3)。66 は 16 ビット。
            let forms: [Vec<u8>; 6] = [vec![0xC0, modrm, count], vec![0x66, 0xC1, modrm, count], vec![0xC1, modrm, count], vec![0xD2, modrm], vec![0x66, 0xD3, modrm], vec![0xD3, modrm]];
            for bytes in forms {
                for value in [0u32, 1, 0x8000_0000, 0x1234_5678, 0x8000_8081, u32::MAX] {
                    for flags in [0u32, Flags::CF | Flags::OF | Flags::ZF] {
                        let mut ram = Ram::new(false);
                        ram.code_mut().fill(0xF4);
                        ram.bytes[..bytes.len()].copy_from_slice(&bytes);
                        let mut cpu = Cpu::new(CODE);
                        cpu.set_reg(Reg::Eax, value);
                        cpu.set_reg(Reg::Ecx, u32::from(count));
                        cpu.flags = Flags::from_bits(flags);
                        let block = lift(&mut ram.clone(), CODE, None, BlockLimit::MAX);
                        assert_eq!(block.steps.len(), 1, "{bytes:02X?}");
                        matches_after_lifting_and_simplifying(&block, ram, cpu, &format!("{bytes:02X?} {value:#x}"));
                    }
                }
            }
        }
    }
}

/// LOCK CMPXCHG8B (宛先は ESI の番地。データの端・頁の境・メモリの外を含み、半分は EDX:EAX が宛先と等しい) を持ち上げた
/// ブロックと、簡約・重複ロードの削減をしたブロックは、参照実行器と同じに動く。
#[test]
fn cmpxchg8b_blocks_match_the_reference() {
    let (mut equal, mut unequal, mut faults) = (0usize, 0usize, 0usize);
    for seed in 0..3000u64 {
        let mut rng = sake_harness::Rng::new(seed);
        let mut case = case(seed, 1);
        case.ram.code_mut().fill(0xF4);
        // lock cmpxchg8b [esi]
        case.ram.bytes[..4].copy_from_slice(&[0xF0, 0x0F, 0xC7, 0x0E]);
        let size = u32::try_from(case.ram.bytes.len()).unwrap();
        let offset = if rng.below(4) == 0 { size.wrapping_sub(u32::from(rng.byte() & 15)) } else { size / 2 + u32::from(rng.half() & 0x1FFF) };
        case.cpu.set_reg(Reg::Esi, CODE.wrapping_add(offset));
        if let Some(found) = usize::try_from(offset).ok().and_then(|at| case.ram.bytes.get(at..at + 8))
            && rng.chance()
        {
            let found = u64::from_le_bytes(found.try_into().unwrap());
            case.cpu.set_reg(Reg::Eax, sake_cpu::alu::low32(found));
            case.cpu.set_reg(Reg::Edx, sake_cpu::alu::low32(found >> 32));
        }
        let block = rewrites_match(seed, &case);
        assert_eq!(block.steps.len(), 1, "種 {seed}");
        let ran = eval(&block, &case.cpu, &mut case.ram.clone()).unwrap();
        match ran.fault {
            Some(_) => faults += 1,
            None if ran.cpu.flags.any(sake_cpu::Flags::ZF) => equal += 1,
            None => unequal += 1,
        }
    }
    assert!(equal > 500 && unequal > 500 && faults > 200, "等しい {equal}、違う {unequal}、失敗 {faults}");
}
