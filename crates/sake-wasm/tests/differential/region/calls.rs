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

/// 積まれた戻り番地を `to` に書き換えてから戻る呼び出し先: `mov dword [esp], to; ret`。
fn returning_to(to: u32) -> Vec<u8> {
    let mut code = vec![0xc7, 0x04, 0x24];
    code.extend(to.to_le_bytes());
    code.push(0xc3);
    code
}

/// ESP を無い領域へ移してから戻り、戻り番地を読めなくする呼び出し先: `mov esp, 0xf0000000; ret`。
fn losing_the_stack() -> Vec<u8> {
    let mut code = vec![0xbc];
    code.extend(0xf000_0000u32.to_le_bytes());
    code.push(0xc3);
    code
}

/// `at` のコードの 1 バイトを `value` に書き換えて戻る呼び出し先: `mov byte [at], value; ret`。
fn rewriting(at: u32, value: u8) -> Vec<u8> {
    let mut code = vec![0xc6, 0x05];
    code.extend(at.to_le_bytes());
    code.extend([value, 0xc3]);
    code
}

/// Direct call inside a loop. The callee can return normally, pop arguments, change the
/// actual return address, or fault reading the stack. The continuation is only entered
/// on its actual address and carries the flags written by the callee.
#[test]
pub(super) fn guarded_call_continuations_keep_actual_stack_faults_flags_and_budget() {
    use sake_cpu::Flags;
    for (prefix, start, target, _) in guarded_call_shapes() {
        for callee in [vec![0x83, 0xc0, 1, 0xc3], vec![0x83, 0xc0, 1, 0xc2, 4, 0], returning_to(target.wrapping_add(6)), losing_the_stack(), rewriting(target.wrapping_add(2), 1)] {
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

/// 二頁目の先頭 ([`MAIN`]) から、一頁目の短い呼び出し先 `first` と `second` を first・second・first の順に呼んで ECX 回まわるコード。
/// 呼び出し先は入口より前にあるので、直接の分岐の領域には入らず、写しを挟んだ並びになる。
fn far_calls(first: &[u8], second: &[u8]) -> Vec<u8> {
    let call = |code: &mut Vec<u8>, to: u32| {
        let next = u32::try_from(code.len()).unwrap().wrapping_add(5);
        code.push(0xe8);
        code.extend(to.wrapping_sub(next).to_le_bytes());
    };
    let mut code = first.to_vec();
    code.resize(0x100, 0xcc);
    code.extend(second);
    code.resize(usize::try_from(MAIN).unwrap(), 0xcc);
    call(&mut code, 0);
    code.extend([0x83, 0xd0, 0x01]); // adc eax, 1
    call(&mut code, 0x100);
    code.extend([0x01, 0xc8]); // add eax, ecx
    call(&mut code, 0);
    code.extend([0x49, 0x75]); // dec ecx; jnz MAIN
    // jnz の次の番地は、今の末尾の 1 バイト先。
    let after = u32::try_from(code.len()).unwrap().wrapping_add(1);
    let back = MAIN.wrapping_sub(after).to_le_bytes()[0];
    code.extend([back, 0xf4]);
    code
}

/// [`far_calls`] の入口の、コードの先頭からの位置。
const MAIN: u32 = 0x1000;

/// 呼び出し先の写しを挟んだ領域は、全ての短い実行量で参照実行器と同じ状態になる。呼び出し先は、素直に戻る・分岐する・引数を
/// 捨てる・戻り番地を変える・別の呼び出し先を書き換える・スタックを読めなくする。
#[test]
pub(super) fn inlined_calls_match_the_reference_at_every_budget() {
    let start = CODE.wrapping_add(MAIN);
    let plain: &[u8] = &[0x83, 0xc0, 0x03, 0xc3];
    // inc eax; test al, 1; jz ret; add eax, 2; ret
    let forked: &[u8] = &[0x40, 0xa8, 0x01, 0x74, 0x03, 0x83, 0xc0, 0x02, 0xc3];
    let popping: &[u8] = &[0x83, 0xe8, 0x01, 0xc2, 0x00, 0x00];
    // 一つ目の呼び出し先の足す数を書き換える。adc を飛ばして戻る。
    let (writes, skips, faults) = (rewriting(CODE.wrapping_add(2), 9), returning_to(start.wrapping_add(8)), losing_the_stack());
    for (first, second) in [(plain, forked), (forked, popping), (plain, writes.as_slice()), (forked, skips.as_slice()), (plain, faults.as_slice())] {
        let code = far_calls(first, second);
        let (ram, mut cpu, mut translator) = guarded_call_budgets(&code, 3, start);
        cpu.set_reg(Reg::Ecx, 200);
        same_for(&mut translator, &ram, cpu, None, 5_000);
        let mut fresh = direct();
        same_for(&mut fresh, &ram, cpu, None, 1);
        let joined = &fresh.block(start).unwrap().joined;
        assert!(joined.contains(&CODE), "{joined:?}");
    }
}
