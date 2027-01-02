//! 遠い分岐、呼び出し、復帰、IRET は命令の前で止まり、記述子の表を渡して終える。

#[cfg(test)]
mod contract {
use proptest::prelude::{prop_assert, prop_assert_eq, proptest};
use sake_cpu::Flags;
use sake_cpu::segment::LinuxTable;
use sake_harness::Flat;
use sake_x64::exec::{Exit, FarRequest, FarStop, step};
use sake_x64::inst::Trap;
use sake_x64::{Cpu, Reg};

const BASE: u64 = 0x7_0000_1000;
const STACK: u64 = BASE + 0x800;

/// `code` を置き、スタックに `words` を並べた状態で一つ動かす。
fn stopped(code: &[u8], words: &[u64]) -> (Cpu, Flat, FarRequest) {
    let mut bytes = vec![0; 0x1000];
    bytes.get_mut(..code.len()).expect("命令は 1 頁より短い").copy_from_slice(code);
    let (slots, _) = bytes.get_mut(0x800..).expect("頁の中").as_chunks_mut::<8>();
    for (slot, word) in slots.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
    let mut ram = Flat { base: BASE, read_only: BASE + 0x1000, bytes };
    let mut cpu = Cpu::new(BASE);
    cpu.set_reg(Reg::Rsp, STACK);
    cpu.set_reg(Reg::Rax, STACK);
    let before = cpu;
    let Err(Exit::Far(request)) = step(&mut cpu, &mut ram) else { panic!("{code:02x?} は止まる") };
    assert_eq!(cpu, before, "{code:02x?}");
    (cpu, ram, request)
}

proptest! {
    /// ljmpq・retfq・iretq は 0x33 の 64 ビットのコードへ移り、移れないセレクタでは状態を変えない。
    #[test]
    fn far_transfers_follow_the_descriptor_table(selector in 0_u16..0x80, target in 0_u64..0x7FFF_0000_0000) {
        let low = u64::from(selector);
        // rex.W jmp far [rax] (オフセットとセレクタは [rax]・[rax+8])、retfq、iretq。
        for (code, words, popped) in [
            (&[0x48_u8, 0xFF, 0x28][..], [target, low, 0, 0, 0], 0),
            (&[0x48, 0xCB][..], [target, low, 0, 0, 0], 16),
            (&[0x48, 0xCF][..], [target, low, 0x2, 0x1234, 0x2B], 40),
        ] {
            let (mut cpu, mut ram, request) = stopped(code, &words);
            let before = cpu;
            let moved = cpu.transfer_far(&mut ram, &LinuxTable, request);
            let usable = selector == 0x33 || popped == 0 && selector >> 2 == 0xC;
            let compatibility = selector == 0x23 || popped == 0 && selector >> 2 == 8;
            if usable {
                prop_assert_eq!(moved, Ok(None));
                prop_assert_eq!(cpu.rip, target);
                let rsp = match popped { 0 => STACK, 16 => STACK + 16, _ => 0x1234 };
                prop_assert_eq!(cpu.reg(Reg::Rsp), rsp);
            } else {
                let stop = if compatibility { FarStop::Compatibility(selector) } else { FarStop::Selector(selector) };
                prop_assert_eq!(moved, Err(stop));
                prop_assert!(cpu == before);
            }
        }
    }

    /// 表を持たない統括は、null のセレクタへの移動だけを #GP に決め、他は遠い命令のまま残す。
    #[test]
    fn only_a_null_selector_is_decided_without_a_table(selector in 0_u16..0x80) {
        let (mut cpu, mut ram, request) = stopped(&[0x48, 0xCB], &[BASE, u64::from(selector)]);
        let before = cpu;
        let settled = cpu.settle_untabled_far(&mut ram, Exit::Far(request));
        let want = if selector < 4 { Exit::Trap(Trap::Protection) } else { Exit::Far(request) };
        prop_assert_eq!(settled, want);
        prop_assert!(cpu == before);
        prop_assert_eq!(cpu.settle_untabled_far(&mut ram, Exit::Syscall), Exit::Syscall);
    }

    /// 呼び出しは CS と次の番地を積む。正準でない分岐先では、積んだ語を残して #GP になり、RSP は進まない。
    #[test]
    fn far_calls_push_before_checking_the_target(target in proptest::prelude::any::<u64>()) {
        // rex.W call far [rax]
        let (mut cpu, mut ram, request) = stopped(&[0x48, 0xFF, 0x18], &[target, 0x33]);
        cpu.set_reg(Reg::Rsp, STACK);
        let moved = cpu.transfer_far(&mut ram, &LinuxTable, request);
        let pushed = |at: usize| u64::from_le_bytes(*ram.bytes.get(at..).and_then(|rest| rest.first_chunk::<8>()).expect("頁の中"));
        prop_assert_eq!((pushed(0x7F8), pushed(0x7F0)), (0x33, BASE + 3));
        if sake_x64::canonical(target) {
            prop_assert_eq!(moved, Ok(None));
            prop_assert_eq!((cpu.rip, cpu.reg(Reg::Rsp)), (target, STACK - 16));
        } else {
            prop_assert_eq!(moved, Err(FarStop::Trap(Trap::Protection)));
            prop_assert_eq!((cpu.rip, cpu.reg(Reg::Rsp)), (BASE, STACK));
        }
    }
}

#[test]
fn interrupt_returns_refuse_the_nested_task_flag_and_step_once() {
    let words = [BASE, 0x33, 0x302, STACK, 0x2B];
    let (mut cpu, mut ram, request) = stopped(&[0x48, 0xCF], &words);
    cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: Flags::NT, value: Flags::NT });
    assert_eq!(cpu.transfer_far(&mut ram, &LinuxTable, request), Err(FarStop::Trap(Trap::Protection)));
    // 積んである TF は次の命令から効き、命令の前から立っている TF はこの命令の後に効く。
    for traced in [false, true] {
        let (mut cpu, mut ram, request) = stopped(&[0x48, 0xCF], &words);
        cpu.flags = cpu.flags.with(sake_cpu::Masked { mask: Flags::TF, value: if traced { Flags::TF } else { 0 } });
        assert_eq!(cpu.transfer_far(&mut ram, &LinuxTable, request), Ok(traced.then_some(Trap::SingleStep)));
        assert!(cpu.flags.any(Flags::TF));
    }
}
}
