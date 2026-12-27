//! 呼び出しをまたぐ領域の試験。

use sake_cpu::Reg;
use sake_cpu::exec::{Exit, Gate};
use crate::harness::{CODE, Jit, Ram, direct, program, same_for};

/// 復帰先を確かめる領域を、キャリーを含む初期状態から全ての短い実行量で参照実行器と比べる。
pub(super) fn guarded_call_budgets(code: &[u8], count: u32, start: u32) -> (Ram, sake_cpu::Cpu, Jit) {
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
pub(super) fn guarded_call_shapes() -> [(Vec<u8>, u32, u32, u64); 3] {
    let ordinary = [0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4].to_vec();
    let earlier = vec![0xf4, 0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf4, 0xf4];
    let inner = vec![0x85, 0xc0, 0x74, 0x0c, 0x90, 0xe8, 7, 0, 0, 0, 0x83, 0xd2, 0, 0x49, 0x75, 0xf5, 0xf4];
    [(ordinary, CODE, CODE.wrapping_add(5), 2), (earlier, CODE.wrapping_add(1), CODE.wrapping_add(6), 2), (inner, CODE, CODE.wrapping_add(10), 3)]
}

/// Direct call inside a loop. The callee can return normally, pop arguments, change the
/// actual return address, or fault reading the stack. The continuation is only entered
/// on its actual address and carries the flags written by the callee.
#[test]
pub(super) fn guarded_call_continuations_keep_actual_stack_faults_flags_and_budget() {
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
pub(super) fn a_matched_call_return_keeps_the_loop_in_one_region() {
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
pub(super) fn a_continuation_with_a_forward_successor_keeps_its_existing_edge() {
    // call +3; dec ecx; jnz entry; fall through directly to callee.
    let code = [0xe8, 3, 0, 0, 0, 0x49, 0x75, 0xf8, 0x83, 0xc0, 1, 0xc3];
    let (_, _, translator) = guarded_call_budgets(&code, 3, CODE);
    let joined = &translator.block(CODE).unwrap().joined;
    assert!(joined.contains(&CODE.wrapping_add(5)));
    assert!(joined.contains(&CODE.wrapping_add(8)));
}
