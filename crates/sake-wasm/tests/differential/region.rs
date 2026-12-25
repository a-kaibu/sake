//! 領域: 分岐でつながるブロックを一つの関数にまとめても、どの実行量・境界・失敗・書き換えでも参照実行器と等しい。
//! 選ぶブロックは、最適化の段が書ける形 (前への分岐と入口へ戻る分岐だけ) に収まる。

use proptest::prelude::*;
use sake_cpu::Reg;
use sake_cpu::exec::{BlockLimit, Exit, Gate};
use sake_cpu::segment::Selectors;
use sake_guestmem::{Page, PageOf};
use sake_harness::{entry, mmx_program, sse_program, x87_program};
use sake_ssa::lift::outline;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasm::region::{BLOCKS_MOST, INSTS_MOST, Regions, starts};
use sake_wasmi::Wasmi;

use super::harness::{CODE, Case, DATA, Jit, Ram, Rng, compare_case, direct, program, same_for};

/// 分岐の行き先。
#[derive(Clone, Copy, Debug)]
enum Jump {
    /// 条件 `cond` なら `to` 番目の列へ、でなければ次の列へ。
    If { cond: u8, to: usize },
    /// `to` 番目の列へ。
    Always(usize),
    /// 次の列へ続く。
    None,
}

/// 0 から `most` − 1 の無作為な数。
fn below(rng: &mut Rng, most: usize) -> usize {
    usize::try_from(rng.below(u64::try_from(most).unwrap())).unwrap()
}

/// `base` から `offset` バイト先の番地。
fn address(base: u32, offset: usize) -> u32 {
    base.wrapping_add(u32::try_from(offset).unwrap())
}

/// 列ごとの命令と分岐を続けて置いたコード (分岐は全て rel32)。最後は HLT。
fn assemble(parts: &[(Vec<u8>, Jump)]) -> Vec<u8> {
    let size = |jump: Jump| match jump {
        Jump::If { .. } => 6usize,
        Jump::Always(_) => 5,
        Jump::None => 0,
    };
    let mut at = vec![0usize];
    for (bytes, jump) in parts {
        at.push([bytes.len(), size(*jump)].iter().sum::<usize>().wrapping_add(*at.last().unwrap()));
    }
    let mut code = Vec::new();
    for (bytes, jump) in parts {
        code.extend(bytes);
        let end = code.len().wrapping_add(size(*jump));
        let to = |to: usize| i32::try_from(at[to]).unwrap().wrapping_sub(i32::try_from(end).unwrap()).to_le_bytes();
        match *jump {
            Jump::If { cond, to: target } => {
                code.extend([0x0F, 0x80 | (cond & 15)]);
                code.extend(to(target));
            }
            Jump::Always(target) => {
                code.push(0xE9);
                code.extend(to(target));
            }
            Jump::None => {}
        }
    }
    code.push(0xF4);
    code
}

/// フラグとレジスタを行き来させる短い整数の命令。フラグを残すもの・一部だけ変えるもの・全て変えるもの・読むもの、読み書き・
/// 文字列命令を含む。番地は EBX (データの領域)・ESI・EDI。
const SHORT: [&[u8]; 28] = [
    &[0x40],
    &[0x49],
    &[0x01, 0xC8],
    &[0x29, 0xCA],
    &[0x39, 0xD0],
    &[0x85, 0xC9],
    &[0x31, 0xD2],
    &[0x83, 0xC0, 0x7F],
    &[0x11, 0xC8],
    &[0x19, 0xD1],
    &[0x8B, 0xC1],
    &[0x92],
    &[0x87, 0xCA],
    &[0x0F, 0x94, 0xC1],
    &[0x0F, 0x4C, 0xC2],
    &[0x9F],
    &[0x9E],
    &[0xF9],
    &[0xF5],
    &[0xFC],
    &[0xFD],
    &[0x8B, 0x43, 0x08],
    &[0x89, 0x43, 0x0C],
    &[0xFF, 0x43, 0x10],
    &[0x0F, 0xB6, 0x4B, 0x03],
    &[0xAC],
    &[0xAA],
    &[0xD1, 0xE8],
];

/// 種 `seed` の、2 から 9 の列を分岐でつないだ場合。分岐は多くが前へ、残りが先頭へ、ときどきどこへでも (内側の周・自分)。
fn branchy(seed: u64, rewrite: bool) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = Ram::new(rewrite);
    let count = below(&mut rng, 8).wrapping_add(2);
    // 列ごとの命令の種類: 整数だけの場合を半分にし、残りに SSE・x87・MMX を混ぜる。
    let kinds = if rng.chance() { 1 } else { 4 };
    let mut parts = Vec::new();
    for index in 0..count {
        let bytes = match rng.below(kinds) {
            0 => (0..rng.below(5)).flat_map(|_| rng.pick(&SHORT).unwrap().to_vec()).collect(),
            1 => sse_program(&mut rng, 3),
            2 => x87_program(&mut rng, 3),
            _ => mmx_program(&mut rng, 2),
        };
        let to = match rng.below(8) {
            0..=4 => below(&mut rng, 3).wrapping_add(index).wrapping_add(1).min(count),
            5 | 6 => 0,
            _ => below(&mut rng, count.wrapping_add(1)),
        };
        let jump = match rng.below(8) {
            0 => Jump::None,
            1 => Jump::Always(to),
            _ => Jump::If { cond: rng.byte(), to },
        };
        // 最後の列は先頭へ戻る (HLT へ落ちることもある)。
        parts.push((bytes, if index.wrapping_add(1) == count { Jump::If { cond: rng.byte(), to: 0 } } else { jump }));
    }
    let code = assemble(&parts);
    let mut cpu = if kinds == 1 { entry(&mut rng, false, false) } else { sake_harness::x87_entry(&mut rng, &mut ram, &code) };
    ram.bytes[..code.len()].copy_from_slice(&code);
    if kinds == 1 {
        let near = |rng: &mut Rng| address(DATA, below(rng, 0x200).wrapping_add(0x100));
        for reg in [Reg::Ebx, Reg::Esi, Reg::Edi] {
            // ときどきそのまま (読めない番地で失敗する)。
            if rng.below(8) != 0 {
                cpu.set_reg(reg, near(&mut rng));
            }
        }
        if rewrite {
            cpu.set_reg(Reg::Edi, address(CODE, below(&mut rng, code.len())));
        }
    }
    let gate = (rng.below(8) == 0).then(|| {
        let at = address(CODE, below(&mut rng, code.len()));
        Gate { first: at, last: at }
    });
    let first = sake_cpu::decode::decode(&code, CODE).map(|inst| inst.op).unwrap();
    Case { ram, cpu, gate, budget: rng.below(300).wrapping_add(1), first }
}

/// 無作為な分岐のプログラムは、領域にまとめても (初めて入るときにまとめる形も、段を上げてまとめる形も) 参照実行器と等しい。
/// 半分以上の場合で、先頭の領域に二つ以上のブロックが入る。
#[test]
fn joined_programs_match_the_reference() {
    let mut joined = 0usize;
    for seed in 0..4_000u64 {
        let rewrite = seed % 4 == 0;
        for (index, mut translator) in [direct(), super::harness::eager()].into_iter().enumerate() {
            for _ in 0..3 {
                compare_case(seed, branchy(seed, rewrite), &mut translator).unwrap_or_else(|error| panic!("{index}: {error}"));
            }
            joined = joined.wrapping_add(usize::from(translator.block(CODE).is_some_and(|block| !block.joined.is_empty())));
        }
    }
    assert!(joined > 4_000, "領域になった場合 {joined}");
}

/// 一周に十のブロックを通る周 (PNG の Paeth の予測と同じ形): 差の絶対値を分岐で作り、小さい方を選んで書く。
///
/// ```text
/// head: mov al, [esi]; mov dl, [esi+1]; sub eax, edx; jns a; neg eax
/// a:    cmp eax, 40; jg b; cmp eax, 10; jl c; add eax, 3; jmp d
/// b:    sub eax, 7; jmp d
/// c:    xor eax, 5
/// d:    mov [edi], al; inc esi; inc edi; dec ecx; jnz head; hlt
/// ```
fn paeth(rounds: u32) -> (Ram, sake_cpu::Cpu) {
    let parts = [
        (vec![0x8A, 0x06, 0x8A, 0x56, 0x01, 0x29, 0xD0], Jump::If { cond: 9, to: 2 }),
        (vec![0xF7, 0xD8], Jump::None),
        (vec![0x83, 0xF8, 40], Jump::If { cond: 15, to: 5 }),
        (vec![0x83, 0xF8, 10], Jump::If { cond: 12, to: 6 }),
        (vec![0x83, 0xC0, 3], Jump::Always(7)),
        (vec![0x83, 0xE8, 7], Jump::Always(7)),
        (vec![0x83, 0xF0, 5], Jump::None),
        (vec![0x88, 0x07, 0x46, 0x47, 0x49], Jump::If { cond: 5, to: 0 }),
    ];
    let (mut ram, mut cpu) = program(&assemble(&parts));
    ram.randomize_data(&mut Rng::new(7));
    cpu.set_reg(Reg::Ecx, rounds);
    cpu.set_reg(Reg::Esi, DATA);
    cpu.set_reg(Reg::Edi, DATA + 0x800);
    (ram, cpu)
}

/// 周は一つの領域になり、ホストからは一度呼ぶだけで、別のブロックへつながずに回り切る。
#[test]
fn a_loop_of_many_blocks_is_one_region() {
    let (ram, cpu) = paeth(200);
    let mut translator = direct();
    let (ran, _) = same_for(&mut translator, &ram, cpu, None, 10_000);
    assert!(matches!(ran.exit, Exit::Trap(_)), "{ran:?}");
    let block = translator.block(CODE).unwrap();
    // 先頭の他に 7 つのブロック (落ちて次へ続くだけの所は、一つのブロックの続き)。
    assert_eq!(block.joined.len(), 7, "{:x?}", block.joined);
    let stats = translator.stats();
    // 領域と、回り終わった後の HLT (baseline) だけ。
    assert_eq!((stats.translated, stats.calls), (2, 2), "{stats:?}");
}

/// 領域の途中のどのブロックで実行量が尽きても、参照実行器と同じ所で止まる。
#[test]
fn a_region_stops_at_every_budget() {
    let (ram, cpu) = paeth(6);
    let mut translator = direct();
    for budget in 0..=110 {
        same_for(&mut translator, &ram, cpu, None, budget);
    }
}

/// 周の途中のブロックが、後のブロックの即値を書き換える: 書き換えた後の命令を実行する。
///
/// ```text
/// head: test cl, 1; jz b
/// a:    mov [imm], cl
/// b:    add eax, imm; dec ecx; jnz head; hlt
/// ```
#[test]
fn a_region_that_rewrites_its_later_block_runs_the_new_code() {
    let parts = |to: u32| {
        let mut store = vec![0x88, 0x0D];
        store.extend(to.to_le_bytes());
        [(vec![0xF6, 0xC1, 0x01], Jump::If { cond: 4, to: 2 }), (store, Jump::None), (vec![0x83, 0xC0, 0x00, 0x49], Jump::If { cond: 5, to: 0 })]
    };
    // head は 3 + 6 バイト、a は 6 バイト、add の即値はその 2 バイト後。
    let code = assemble(&parts(CODE + 9 + 6 + 2));
    let (ram, mut cpu) = program(&code);
    cpu.set_reg(Reg::Ecx, 8);
    let mut translator = direct();
    for budget in 0..=60 {
        same_for(&mut translator, &ram, cpu, None, budget);
    }
    let (_, after) = same_for(&mut translator, &ram, cpu, None, 1000);
    // 8 と 7 で 0・7、6 と 5 で 7・5、… と、奇数の回に書いた即値を次の偶数の回も足す。
    assert_eq!(after.reg(Reg::Eax), [7, 7, 5, 5, 3, 3, 1].iter().sum::<u32>());
}

/// 二つの列 `parts` の領域を、ESI の指す読めない番地で失敗するまで走らせ、参照実行器と等しいことを確かめて、入口と失敗の状態を返す。
fn faulted(parts: [(Vec<u8>, Jump); 2]) -> (sake_cpu::Cpu, sake_cpu::Cpu) {
    let (ram, mut cpu) = program(&assemble(&parts));
    cpu.set_reg(Reg::Eax, 0x1111);
    cpu.set_reg(Reg::Ebx, 0x2222);
    cpu.set_reg(Reg::Ecx, 3);
    cpu.set_reg(Reg::Esi, 0xF000_0000);
    let mut translator = direct();
    let (ran, after) = same_for(&mut translator, &ram, cpu, None, 100);
    assert!(!translator.block(CODE).unwrap().joined.is_empty(), "領域になっていない");
    assert!(matches!(ran.exit, Exit::Fault(_)), "{ran:?}");
    (cpu, after)
}

/// 命令の途中で入口と違う値を持ち、ブロックの終わりで元へ戻るレジスタも、途中の失敗では失敗の前の命令の値で出る。
///
/// ```text
/// head: xchg eax, ebx; mov edx, [esi]; xchg eax, ebx; test ecx, ecx; jz end
/// a:    dec ecx; jnz head
/// end:  hlt
/// ```
#[test]
fn a_fault_between_two_swaps_leaves_the_swapped_registers() {
    let (_, after) = faulted([(vec![0x93, 0x8B, 0x16, 0x93, 0x85, 0xC9], Jump::If { cond: 4, to: 2 }), (vec![0x49], Jump::If { cond: 5, to: 0 })]);
    assert_eq!((after.reg(Reg::Eax), after.reg(Reg::Ebx)), (0x2222, 0x1111));
}

/// 命令の途中で変わり、ブロックの終わりで元へ戻る EFLAGS も、途中の失敗では失敗の前の命令の値で出る。領域の他のブロックは
/// EFLAGS を変えない。
///
/// ```text
/// head: cmc; mov edx, [esi]; cmc; jz end
/// a:    mov ecx, eax; jmp head
/// end:  hlt
/// ```
#[test]
fn a_fault_between_two_carry_flips_leaves_the_flipped_flags() {
    let (before, after) = faulted([(vec![0xF5, 0x8B, 0x16, 0xF5], Jump::If { cond: 4, to: 2 }), (vec![0x8B, 0xC8], Jump::Always(0))]);
    assert_ne!(after.flags, before.flags);
}

/// head: add eax,ecx; jmp b
/// b: lahf; [mov edx,[esi]]; mov eax,0; sub ecx,1; jnz head; hlt
fn intermediate_flags_loop(effect: bool) -> (Ram, sake_cpu::Cpu) {
    let mut second = vec![0x9F];
    if effect {
        second.extend([0x8B, 0x16]);
    }
    second.extend([0xB8, 0, 0, 0, 0, 0x83, 0xE9, 1]);
    let code = assemble(&[
        (vec![0x01, 0xC8], Jump::Always(1)),
        (second, Jump::If { cond: 5, to: 0 }),
    ]);
    let (ram, mut cpu) = program(&code);
    cpu.set_reg(Reg::Eax, 0x7FFF_FFFE);
    cpu.set_reg(Reg::Ecx, 4);
    (ram, cpu)
}

/// 純粋なブロックの途中だけで読むフラグは、その結果を上書きすれば終端で要らない。
/// 足りない実行量でブロックへ入れない場合も、直前のブロックが作った遅延フラグを正しく返す。
#[test]
fn overwritten_intermediate_flags_in_a_pure_region_are_unneeded() {
    let (ram, cpu) = intermediate_flags_loop(false);
    for budget in 1..=32 {
        let mut translator = direct();
        let _ = same_for(&mut translator, &ram, cpu, None, budget);
        if budget == 32 {
            assert!(!translator.block(CODE).unwrap().joined.is_empty());
            assert!(translator.stats().optimized_steps > 0);
        }
    }
}

/// すぐ後の作用が失敗するなら、終端では上書きされる LAHF の結果も必要になる。
/// 領域を抜ける時点における EAX と EFLAGS を参照実行器と照合する。
#[test]
fn intermediate_flags_before_an_effect_are_still_needed() {
    let (ram, mut cpu) = intermediate_flags_loop(true);
    for (address, faults) in [(DATA, false), (0xF000_0000, true)] {
        cpu.set_reg(Reg::Esi, address);
        let mut translator = direct();
        let (ran, _) = same_for(&mut translator, &ram, cpu, None, 100);
        assert_eq!(matches!(ran.exit, Exit::Fault(_)), faults);
        assert!(!translator.block(CODE).unwrap().joined.is_empty());
    }
}

/// 記録を取る間は、走った命令をブロックごとに数えるので、まとめない。
#[test]
fn coverage_keeps_blocks_apart() {
    let (ram, cpu) = paeth(20);
    let mut translator: Jit = Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZED_AT_ONCE, Limits::DEFAULT).with_coverage();
    same_for(&mut translator, &ram, cpu, None, 10_000);
    assert_eq!(translator.block(CODE).unwrap().joined, Vec::<u32>::new());
    // まとめない形でも同じ。
    let mut single: Jit = Translator::new(Wasmi::new().unwrap(), TargetProfile { regions: Regions::Single, ..TargetProfile::OPTIMIZED_AT_ONCE }, Limits::DEFAULT);
    same_for(&mut single, &ram, cpu, None, 10_000);
    assert_eq!(single.block(CODE).unwrap().joined, Vec::<u32>::new());
    assert!(single.stats().links > 5, "{:?}", single.stats());
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]

    /// どのブロックも二つのレジスタを入れ替え、読み、また入れ替える領域で、どの読み出しが失敗しても参照実行器と等しい。
    #[test]
    fn registers_restored_by_their_block_are_right_at_every_fault(
        parts in proptest::collection::vec((0u8..8, 0u8..8, 0u8..8, any::<u8>()), 2..6),
        regs in proptest::array::uniform8((any::<bool>(), 0u32..0x400)),
    ) {
        let last = parts.len().wrapping_sub(1);
        let code: Vec<_> = parts.iter().enumerate().map(|(index, &(a, b, base, cond))| {
            let swap = [0x87, 0xC0 | (a << 3) | b];
            // test [base + disp32], eax (base が ESP なら SIB を付ける)。
            let mut bytes = swap.to_vec();
            bytes.extend([0x85, 0x80 | base]);
            bytes.extend((base == 4).then_some(0x24));
            bytes.extend([0; 4]);
            bytes.extend(swap);
            (bytes, Jump::If { cond, to: if index == last { 0 } else { index.wrapping_add(2).min(last) } })
        }).collect();
        let (ram, mut cpu) = program(&assemble(&code));
        for (reg, (mapped, at)) in Reg::ALL.into_iter().zip(regs) {
            cpu.set_reg(reg, if mapped { DATA.wrapping_add(at) } else { 0xF000_0000 | at });
        }
        same_for(&mut direct(), &ram, cpu, None, 60);
    }

    /// 選んだ先頭は、書ける形に収まる: 昇順で重ならず、入口が最初、二つの頁の中、境界の外で、どれも入口から前への分岐で
    /// たどれ、領域の中の後ろへの分岐は入口へのものだけ。二度選んでも同じ。
    #[test]
    fn a_region_holds_only_blocks_the_tier_can_join(seed in any::<u64>()) {
        let case = branchy(seed, false);
        let mut ram = case.ram;
        let chosen = starts(&mut ram, CODE, case.gate, Selectors::WINDOWS.empty(), BlockLimit::MAX);
        prop_assert_eq!(chosen.first(), Some(&CODE));
        prop_assert!(chosen.windows(2).all(|pair| pair[0] < pair[1]), "{:x?}", chosen);
        prop_assert!(chosen.len() <= BLOCKS_MOST);
        let outlines: Vec<_> = chosen.iter().map(|start| outline(&mut ram, *start, case.gate, BlockLimit::MAX)).collect();
        prop_assert!(outlines.iter().skip(1).map(|part| part.insts).sum::<usize>() <= INSTS_MOST);
        let mut reached = vec![CODE];
        for part in &outlines {
            prop_assert!(reached.contains(&part.start), "{:x} へたどれない", part.start);
            for target in part.targets.into_iter().flatten().filter(|target| chosen.contains(target)) {
                prop_assert!(target == CODE || target > part.start, "{:x} から {target:x} へ戻る", part.start);
                reached.push(target);
            }
            prop_assert!(part.start == CODE || (part.insts > 0 && !case.gate.is_some_and(|gate| gate.contains(part.start))));
            prop_assert!(part.start == CODE || [Page::of(CODE), Page::of(CODE).after()].contains(&Page::of(part.end.wrapping_sub(1))));
        }
        prop_assert_eq!(starts(&mut ram, CODE, case.gate, Selectors::WINDOWS.empty(), BlockLimit::MAX), chosen);
    }
}

/// 先頭の比較が外への分岐を選び、残る道が周へ戻る場合。逆向きの条件もバイト読み出し、フラグ、
/// どの実行量で止めても参照実行器と一致する。
#[test]
fn inverted_region_branches_preserve_flags_faults_and_budgets() {
    for condition in [4, 5] { // JZ / JNZ to the outside HLT.
        let bytes = assemble(&[
            (vec![0x8a, 0x06, 0x46, 0x84, 0xc0], Jump::If { cond: condition, to: 2 }),
            (vec![0x49], Jump::If { cond: 5, to: 0 }),
        ]);
        let (mut ram, mut cpu) = program(&bytes);
        ram.data_mut()[..4].copy_from_slice(&[0, 0x80, 0xff, 1]);
        for address in [DATA, DATA + 1, 0xF000_0000] {
            cpu.set_reg(Reg::Esi, address);
            cpu.set_reg(Reg::Ecx, 3);
            let mut translator = direct();
            for budget in 0..=24 {
                same_for(&mut translator, &ram, cpu, None, budget);
            }
            assert!(!translator.block(CODE).unwrap().joined.is_empty());
        }
    }
}

/// 復帰先を確かめる領域を、キャリーを含む初期状態から全ての短い実行量で参照実行器と比べる。
fn guarded_call_budgets(code: &[u8], count: u32, start: u32) -> (Ram, sake_cpu::Cpu, Jit) {
    let (ram, mut cpu) = program(code);
    cpu.eip = start;
    cpu.set_reg(Reg::Ecx, count);
    cpu.set_reg(Reg::Eax, u32::MAX);
    let mut translator = direct();
    for budget in 0..=48 {
        same_for(&mut translator, &ram, cpu, None, budget);
    }
    (ram, cpu, translator)
}

/// 直接 call が入口、同じ頁の外向きの後方分岐、または領域内の入口でないブロックにある三つの形。
fn guarded_call_shapes() -> [(Vec<u8>, u32, u32, u64); 3] {
    let ordinary = [0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4].to_vec();
    let earlier = vec![0xf4, 0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf4, 0xf4];
    let inner = vec![0x85, 0xc0, 0x74, 0x0c, 0x90, 0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4];
    [(ordinary, CODE, CODE.wrapping_add(5), 2), (earlier, CODE.wrapping_add(1), CODE.wrapping_add(6), 2), (inner, CODE, CODE.wrapping_add(10), 3)]
}

/// Direct call inside a loop. The callee can return normally, pop arguments, change the
/// actual return address, or fault reading the stack. The continuation is only entered
/// on its actual address and carries the flags written by the callee.
#[test]
fn guarded_call_continuations_keep_actual_stack_faults_flags_and_budget() {
    use sake_cpu::Flags;
    for (prefix, start, target, _) in guarded_call_shapes() {
        let mut changed_return = vec![0xc7, 0x04, 0x24];
        changed_return.extend(target.wrapping_add(6).to_le_bytes());
        changed_return.push(0xc3);
        let mut fault_return = vec![0xbc]; // mov esp, unmapped; ret
        fault_return.extend(0xf000_0000u32.to_le_bytes());
        fault_return.push(0xc3);
        let mut changed_code = vec![0xc6, 0x05]; // Rewrite a byte in the continuation.
        changed_code.extend(target.wrapping_add(2).to_le_bytes());
        changed_code.extend([1, 0xc3]);
        for callee in [vec![0x83, 0xc0, 1, 0xc3], vec![0x83, 0xc0, 1, 0xc2, 4, 0], changed_return, fault_return, changed_code] {
            let mut code = prefix.clone();
            code.extend(callee);
            let (ram, cpu, _) = guarded_call_budgets(&code, 4, start);
            // The guarded return is in the entry module; a backward branch to another block stays external.
            let mut translator = direct();
            same_for(&mut translator, &ram, cpu, None, 1);
            let joined = &translator.block(start).unwrap().joined;
            assert!(joined.contains(&target));
            assert!(!joined.contains(&CODE));
            // A gate at the continuation excludes it from the region.
            let gate = Gate { first: target, last: target };
            let mut translator = direct();
            same_for(&mut translator, &ram, cpu, Some(gate), 1);
            assert!(!translator.block(start).unwrap().joined.contains(&target));
            same_for(&mut translator, &ram, cpu, Some(gate), 32);
            let mut tf = cpu;
            tf.flags = Flags::from_bits(Flags::TF);
            same_for(&mut direct(), &ram, tf, None, 3);
            // The conditional entry may avoid the call entirely.
            let mut skip = cpu;
            skip.set_reg(Reg::Eax, 0);
            same_for(&mut direct(), &ram, skip, None, 32);
        }
    }
}

/// The matched return must not instantiate a separate continuation block in the hot loop.
#[test]
fn a_matched_call_return_keeps_the_loop_in_one_region() {
    for (mut code, start, target, translated) in guarded_call_shapes() {
        code.extend([0x83, 0xc0, 1, 0xc3]);
        let (ram, mut cpu) = program(&code);
        cpu.eip = start;
        cpu.set_reg(Reg::Ecx, 100);
        cpu.set_reg(Reg::Eax, u32::MAX);
        let mut translator = direct();
        let (ran, _) = same_for(&mut translator, &ram, cpu, None, 1_000);
        assert!(matches!(ran.exit, Exit::Trap(_)));
        assert!(translator.block(start).unwrap().joined.contains(&target));
        assert!(translator.block(target).is_none());
        assert_eq!(translator.stats().translated, translated);
    }
}

/// 継続先のもう一方の枝が既存領域の前方へ入る場合、末尾へ移さず従来の再開経路を保つ。
#[test]
fn a_continuation_with_a_forward_successor_keeps_its_existing_edge() {
    // call +3; dec ecx; jnz entry; fall through directly to callee.
    let code = [0xe8, 3, 0, 0, 0, 0x49, 0x75, 0xf8, 0x83, 0xc0, 1, 0xc3];
    let (_, _, translator) = guarded_call_budgets(&code, 3, CODE);
    let joined = &translator.block(CODE).unwrap().joined;
    assert!(joined.contains(&CODE.wrapping_add(5)));
    assert!(joined.contains(&CODE.wrapping_add(8)));
}
