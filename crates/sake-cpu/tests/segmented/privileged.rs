//! 割り込み、権限の違い、記述子の拒否の契約。

use crate::machine::{STACK, ABSENT, CODE16, CODE32, Machine};
use sake_cpu::inst::AddrSize;
use sake_cpu::segmented::exec::{Ran, Stop, deliver_real, run, step};
use sake_cpu::segmented::{Exception, Mode, Segment};
use sake_cpu::{Flags, Reg};
use crate::contract::{real, user, one};

/// INT 21h は命令を終えてから止まり、届けた割り込みから IRET で戻ると、フラグも元に戻る。
#[test]
fn interrupts_push_the_next_instruction_and_iret_returns() {
    let mut machine = Machine::new(Mode::Real, &[0xCD, 0x21, 0xF4]);
    machine.bytes[0x84..0x88].copy_from_slice(&[0x10, 0x00, 0x00, 0x10]);
    machine.bytes[0x1_0010] = 0xCF;
    let mut cpu = real(0x100);
    let flags = Flags::from_bits(Flags::IF | Flags::CF | Flags::DF);
    cpu.cpu.flags = flags;
    assert_eq!(run(&mut cpu, &mut machine, None, 10), Ran { stop: Stop::Interrupt(0x21), steps: 1 });
    deliver_real(&mut cpu, &mut machine, 0x21).unwrap();
    assert_eq!((cpu.cpu.eip, cpu.cpu.reg(Reg::Esp)), (0x10, 0xFA));
    assert!(!cpu.cpu.flags.any(Flags::IF) && cpu.cpu.flags.any(Flags::DF));
    assert_eq!(run(&mut cpu, &mut machine, None, 10), Ran { stop: Stop::Halt, steps: 2 });
    assert_eq!((cpu.cpu.eip, cpu.cpu.reg(Reg::Esp), cpu.cpu.flags), (3, 0x100, flags));
}

/// SS を書いた命令と、割り込みを許した STI の後の一命令は、割り込みも一命令ごとのトラップも待たせる。
#[test]
fn loading_the_stack_segment_holds_interrupts_for_one_instruction() {
    // MOV SS, AX / MOV SP, 0x80 / NOP。
    let mut machine = Machine::new(Mode::Real, &[0x8E, 0xD0, 0xBC, 0x80, 0x00, 0x90]);
    let mut cpu = real(0x100);
    cpu.cpu.set_reg(Reg::Eax, 0x2100);
    cpu.cpu.flags = Flags::from_bits(Flags::TF);
    assert!(step(&mut cpu, &mut machine).is_ok());
    assert!(cpu.holds_interrupts);
    assert_eq!(cpu.segments.ss.base, 0x2_1000);
    assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::SingleStep));
    assert_eq!((cpu.holds_interrupts, cpu.cpu.reg(Reg::Esp)), (false, 0x80));
    // STI (IF = 0 から) は待たせ、IF = 1 からは待たせない。DS を書いても待たせない。
    let held = |code: &[u8], flags| one(code, |cpu| cpu.cpu.flags = Flags::from_bits(flags)).0.holds_interrupts;
    assert!(held(&[0xFB], 0));
    assert!(!held(&[0xFB], Flags::IF));
    assert!(!held(&[0x8E, 0xD8], 0));
}

/// 利用者のコードでは、入出力と割り込みの許可は #GP、POPF と IRET は IF・IOPL を変えない。
#[test]
fn user_code_cannot_touch_ports_or_the_interrupt_flag() {
    for code in [&[0xFAu8][..], &[0xFB], &[0xF4], &[0xE4, 0x60], &[0xEE], &[0x6C], &[0xF3, 0x6E], &[0x0F, 0x06]] {
        let mut machine = Machine::new(Mode::User, code);
        let mut cpu = user(&mut machine, CODE16);
        let before = cpu;
        assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::Exception(Exception::Protection(0))), "{code:02x?}");
        assert_eq!((cpu, machine.ports.len()), (before, 0), "{code:02x?}");
        // 実モードでは許す。
        assert!(!matches!(one(code, |_| ()).2, Err(Stop::Exception(_))), "{code:02x?}");
    }
    for (mode, kept) in [(Mode::User, Flags::IF), (Mode::Real, Flags::IOPL)] {
        let mut machine = Machine::new(mode, &[0x9D]);
        machine.bytes[0x2_0000..0x2_0002].copy_from_slice(&[0x01, 0x70]);
        let mut cpu = real(0);
        cpu.cpu.flags = Flags::from_bits(Flags::IF);
        step(&mut cpu, &mut machine).unwrap();
        assert_eq!(cpu.cpu.flags, Flags::from_bits(Flags::CF | Flags::NT | kept), "{mode:?}");
    }
}

/// 不在のセグメントの読み込みと、上限の短いセグメントの外への書き込みは、命令の前の状態のまま例外になる。
#[test]
fn descriptor_refusals_reach_the_guest_as_exceptions() {
    // MOV DS, AX / MOV [BX], AX / PUSH AX。
    let cases: [(&[u8], u32, u32, Exception); 4] = [
        (&[0x8E, 0xD8], u32::from(ABSENT), 0, Exception::NotPresent(0x24)),
        (&[0x8E, 0xD8], 0x33, 0, Exception::Protection(0x30)),
        (&[0x89, 0x07], 0, 0x0F, Exception::Protection(0)),
        // CS は書けない。
        (&[0x2E, 0x89, 0x07], 0, 0, Exception::Protection(0)),
    ];
    for (code, ax, bx, expected) in cases {
        let mut machine = Machine::new(Mode::User, code);
        let mut cpu = user(&mut machine, CODE16);
        cpu.cpu.set_reg(Reg::Eax, ax);
        cpu.cpu.set_reg(Reg::Ebx, bx);
        let before = cpu;
        assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::Exception(expected)), "{code:02x?}");
        assert_eq!(cpu, before);
    }
}

/// CS の既定の幅が、同じバイト列の幅を決める。SS の幅は、スタックの位置が SP か ESP かを決める。
#[test]
fn the_code_segment_picks_the_width_and_the_stack_segment_picks_the_pointer() {
    // B8 は 16 ビットで 3 バイト、32 ビットで 5 バイト。
    for (code, eax, len) in [(CODE16, 0xFFFF_2211, 3), (CODE32, 0x4433_2211, 5)] {
        let mut machine = Machine::new(Mode::User, &[0xB8, 0x11, 0x22, 0x33, 0x44]);
        let mut cpu = user(&mut machine, code);
        cpu.cpu.set_reg(Reg::Eax, u32::MAX);
        step(&mut cpu, &mut machine).unwrap();
        assert_eq!((cpu.cpu.reg(Reg::Eax), cpu.cpu.eip), (eax, len));
    }
    // PUSH AX: 16 ビットのスタックは ESP の上位を無視して保つ。
    let (cpu, machine, done) = one(&[0x50], |cpu| {
        cpu.cpu.set_reg(Reg::Eax, 0xBEEF);
        cpu.cpu.set_reg(Reg::Esp, 0x7777_0000);
    });
    assert_eq!((done, cpu.cpu.reg(Reg::Esp), machine.word(0x2_FFFE)), (Ok(()), 0x7777_FFFE, 0xBEEF));
    let (cpu, _, done) = one(&[0x50], |cpu| {
        cpu.segments.ss = Segment { size: AddrSize::A32, limit: u32::MAX, ..Segment::real(0) };
        cpu.cpu.set_reg(Reg::Esp, 0x2_0000);
    });
    assert_eq!((done, cpu.cpu.reg(Reg::Esp)), (Ok(()), 0x1_FFFE));
}

/// 入出力は、口の番号・幅・値をそのまま外へ渡す。
#[test]
fn ports_receive_the_number_the_width_and_the_value() {
    let (cpu, machine, done) = one(&[0xE5, 0x60], |cpu| cpu.cpu.set_reg(Reg::Eax, u32::MAX));
    assert_eq!((done, cpu.cpu.reg(Reg::Eax), machine.ports), (Ok(()), 0xFFFF_5678, vec![(0x60, 0, false)]));
    let (_, machine, done) = one(&[0x66, 0xEF], |cpu| {
        cpu.cpu.set_reg(Reg::Eax, 0x8765_4321);
        cpu.cpu.set_reg(Reg::Edx, 0xFFFF_01A2);
    });
    assert_eq!((done, machine.ports), (Ok(()), vec![(0x1A2, 0x8765_4321, true)]));
}

/// REP の文字列の入出力は、数えて繰り返す。REP が無ければ一回で、CX を変えない。
#[test]
fn string_ports_repeat_only_under_rep() {
    for (code, count, left, times) in [(&[0x6E, 0xF4][..], 1, 3, 1), (&[0xF3, 0x6E, 0xF4], 3, 0, 3), (&[0x6C, 0xF4], 1, 3, 1), (&[0xF3, 0x6C, 0xF4], 3, 0, 3)] {
        let mut machine = Machine::new(Mode::Real, code);
        let mut cpu = real(0x100);
        cpu.segments.es = Segment::real(STACK);
        cpu.cpu.set_reg(Reg::Ecx, 3);
        cpu.cpu.set_reg(Reg::Edx, 0x60);
        assert_eq!(run(&mut cpu, &mut machine, None, 10), Ran { stop: Stop::Halt, steps: times + 1 }, "{code:02x?}");
        assert_eq!((machine.ports.len(), cpu.cpu.reg(Reg::Ecx)), (count, left), "{code:02x?}");
        assert!(machine.ports.iter().all(|port| port.0 == 0x60), "{code:02x?}");
    }
}
