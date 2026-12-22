//! セグメントのある参照実行器の契約: 拒まれた命令は状態を変えない、境界と割り込みで止まる、動く形 (実モードと利用者の
//! コード) と CS・SS の幅で変わるふるまい。命令ごとの値の意味は checks/sst が 80386 の記録と比べて確かめる。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod contract {
use proptest::prelude::*;
use sake_cpu::exec::{Access, Bus, Cause, Exit, Gate, MemFault};
use sake_cpu::inst::Trap;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::AddrSize;
use sake_cpu::segmented::exec::{FarGate, Ran, Stop, deliver_real, run, step};
use sake_cpu::segmented::{Exception, Mode, Rights, SegCpu, SegReg, Segment, Segments, World, select_real};
use sake_cpu::{Cpu, Flags, Reg, Width};

/// 線形番地 0 から 0x4_0000 のメモリ。0x3_0000 から先は書けない。
struct Machine {
    bytes: Vec<u8>,
    mode: Mode,
    /// 口への読み書き (口、値、書いたか)。
    ports: Vec<(u16, u32, bool)>,
}

const READ_ONLY: usize = 0x3_0000;
/// コードのセレクター。
const CODE: u16 = 0x1000;
/// スタックのセレクター。
const STACK: u16 = 0x2000;

/// 利用者のコードの試験の記述子: 16 ビットのコード、32 ビットのコード、短いデータ、不在のセグメント。
const CODE16: u16 = 0x0F;
const CODE32: u16 = 0x17;
const SHORT_DATA: u16 = 0x1F;
const ABSENT: u16 = 0x27;

impl Machine {
    fn new(mode: Mode, code: &[u8]) -> Machine {
        let mut bytes = vec![0; 0x4_0000];
        bytes[0x1_0000..0x1_0000 + code.len()].copy_from_slice(code);
        Machine { bytes, mode, ports: Vec::new() }
    }

    fn range(&self, addr: u32, len: usize, access: Access) -> Result<core::ops::Range<usize>, MemFault> {
        let start = usize::try_from(addr).unwrap();
        if start + len > self.bytes.len() {
            return Err(MemFault { addr, access, cause: Cause::NotPresent });
        }
        if access == Access::Write && start + len > READ_ONLY {
            return Err(MemFault { addr, access, cause: Cause::Protection });
        }
        Ok(start..start + len)
    }

    fn word(&self, addr: usize) -> u16 {
        u16::from_le_bytes([self.bytes[addr], self.bytes[addr + 1]])
    }
}

impl Bus for Machine {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(&self.bytes[self.range(addr, out.len(), Access::Read)?]);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(&self.bytes[self.range(addr, out.len(), Access::Execute)?]);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = self.range(addr, data.len(), Access::Write)?;
        self.bytes[range].copy_from_slice(data);
        Ok(())
    }
}

impl World for Machine {
    fn mode(&self) -> Mode {
        self.mode
    }

    fn select(&mut self, _: SegReg, selector: u16, now: Segment) -> Result<Segment, Exception> {
        let make = |base, limit, size, rights| Ok(Segment { selector, base, limit, size, rights });
        match (self.mode, selector) {
            (Mode::Real, _) => Ok(select_real(selector, now)),
            (Mode::User, CODE16) => make(0x1_0000, 0xFFFF, AddrSize::A16, Rights::Code { readable: true }),
            (Mode::User, CODE32) => make(0x1_0000, 0xFFFF, AddrSize::A32, Rights::Code { readable: true }),
            (Mode::User, SHORT_DATA) => make(0x2_0000, 0x0F, AddrSize::A16, Rights::Data { writable: true, down: false }),
            (Mode::User, ABSENT) => Err(Exception::NotPresent(ABSENT & !3)),
            (Mode::User, _) => Err(Exception::Protection(selector & !3)),
        }
    }

    fn input(&mut self, port: u16, width: Width) -> u32 {
        self.ports.push((port, 0, false));
        0x1234_5678 & width.mask()
    }

    fn output(&mut self, port: u16, _: Width, value: u32) {
        self.ports.push((port, value, true));
    }
}

/// `CODE:0` から始まり、スタックが `STACK:sp` の実モードの状態。
fn real(sp: u32) -> SegCpu {
    let mut cpu = SegCpu::real(CODE, 0);
    cpu.segments.ss = Segment::real(STACK);
    cpu.cpu.set_reg(Reg::Esp, sp);
    cpu
}

/// 利用者のコード (16 ビットの CS、短い DS と SS)。
fn user(machine: &mut Machine, code: u16) -> SegCpu {
    let mut cpu = real(0x10);
    let now = cpu.segments.cs;
    let data = machine.select(SegReg::Ds, SHORT_DATA, now).unwrap();
    cpu.segments = Segments::all(data);
    cpu.segments.cs = machine.select(SegReg::Cs, code, now).unwrap();
    cpu
}

/// 実モードで命令を一つ動かす。
fn one(code: &[u8], prepare: impl FnOnce(&mut SegCpu)) -> (SegCpu, Machine, Result<(), Stop>) {
    let mut machine = Machine::new(Mode::Real, code);
    let mut cpu = real(0x100);
    prepare(&mut cpu);
    let done = step(&mut cpu, &mut machine).map(|_| ());
    (cpu, machine, done)
}

#[test]
fn refused_accesses_change_nothing() {
    let stack = Err(Stop::Exception(Exception::Stack(0)));
    let general = Err(Stop::Exception(Exception::Protection(0)));
    type Prepare = fn(&mut SegCpu);
    let cases: [(&[u8], Prepare, Result<(), Stop>); 9] = [
        // PUSH AX (SP = 1)、POP AX・POPA (SP = FFFF)、LEAVE (BP = FFFF)。
        (&[0x50], |cpu| cpu.cpu.set_reg(Reg::Esp, 1), stack),
        (&[0x58], |cpu| cpu.cpu.set_reg(Reg::Esp, 0xFFFF), stack),
        (&[0x61], |cpu| cpu.cpu.set_reg(Reg::Esp, 0xFFF7), stack),
        (&[0xC9], |cpu| cpu.cpu.set_reg(Reg::Ebp, 0xFFFF), stack),
        // MOV AX, [FFFF] と MOV AX, [BP] (BP = FFFF)。
        (&[0xA1, 0xFF, 0xFF], |_| (), general),
        (&[0x8B, 0x46, 0x00], |cpu| cpu.cpu.set_reg(Reg::Ebp, 0xFFFF), stack),
        // JMP EAX (0x66 付き、上限の外)。
        (&[0x66, 0xFF, 0xE0], |cpu| cpu.cpu.set_reg(Reg::Eax, 0x1_0000), general),
        // INSW: ES に書けなければ、口を読まない。
        (&[0x6D], |cpu| cpu.cpu.set_reg(Reg::Edi, 0xFFFF), general),
        // LOCK NOP。
        (&[0xF0, 0x90], |_| (), Err(Stop::Exception(Exception::InvalidOpcode))),
    ];
    for (code, prepare, expected) in cases {
        let mut before = real(0x100);
        prepare(&mut before);
        let (cpu, machine, done) = one(code, prepare);
        assert_eq!(done, expected, "{code:02x?}");
        assert_eq!(cpu, before, "{code:02x?}");
        assert!(machine.ports.is_empty(), "{code:02x?}");
        assert!(machine.bytes[0x2_0000..0x3_0000].iter().all(|&byte| byte == 0), "{code:02x?}");
    }
    // 線形番地のメモリの失敗も、CPU の状態を変えない (遠い CALL、割り込み)。
    let mut machine = Machine::new(Mode::Real, &[0x9A, 0, 0, 0, 0x10]);
    let mut cpu = real(0x10);
    cpu.segments.ss = Segment::real(0x3000);
    let before = cpu;
    let fault = MemFault { addr: 0x3_000E, access: Access::Write, cause: Cause::Protection };
    assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::Memory(fault)));
    assert_eq!(deliver_real(&mut cpu, &mut machine, 0x21), Err(Stop::Memory(fault)));
    assert_eq!(cpu, before);
}

/// 命令の途中で線形番地のメモリが尽きれば、メモリの失敗 (線形番地) で止まる。CS の上限が尽きれば #GP。
#[test]
fn a_fetch_past_memory_is_a_memory_fault_and_past_the_limit_is_a_protection_fault() {
    let mut machine = Machine::new(Mode::Real, &[]);
    machine.bytes[0x3_FFFF] = 0xB8;
    let mut cpu = SegCpu::real(0x3FFF, 0xF);
    let fault = MemFault { addr: 0x4_0000, access: Access::Execute, cause: Cause::NotPresent };
    assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::Memory(fault)));
    let mut machine = Machine::new(Mode::Real, &[]);
    machine.bytes[0x1_FFFF] = 0xB8;
    let mut cpu = SegCpu::real(CODE, 0xFFFF);
    assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::Exception(Exception::Protection(0))));
}

/// 完了しなかった命令は、割り込みを待たせる印を消さない。
#[test]
fn a_refused_instruction_keeps_holding_interrupts() {
    for (code, held) in [(&[0x8B, 0x06, 0xFF, 0xFF][..], true), (&[0x90], false)] {
        assert_eq!(one(code, |cpu| cpu.holds_interrupts = true).0.holds_interrupts, held, "{code:02x?}");
    }
}

/// 遠いポインタは、位置の後にセレクターを置く。二つ目の位置も番地の幅で回る。
#[test]
fn far_pointers_hold_the_offset_then_the_selector() {
    // JMP FAR [BX] / LES CX, [BX]。
    for bx in [0x40u16, 0xFFFE] {
        let start = |code: &[u8]| {
            let mut machine = Machine::new(Mode::Real, code);
            for (at, word) in [(bx, 0x1234u16), (bx.wrapping_add(2), 0x5678)] {
                let at = 0x2_0000 + usize::from(at);
                machine.bytes[at..at + 2].copy_from_slice(&word.to_le_bytes());
            }
            let mut cpu = real(0x100);
            cpu.segments.ds = Segment::real(STACK);
            cpu.cpu.set_reg(Reg::Ebx, u32::from(bx));
            step(&mut cpu, &mut machine).unwrap();
            cpu
        };
        let jumped = start(&[0xFF, 0x2F]);
        assert_eq!((jumped.segments.cs.selector, jumped.cpu.eip), (0x5678, 0x1234), "{bx:#x}");
        let loaded = start(&[0xC4, 0x0F]);
        assert_eq!((loaded.segments.es.selector, loaded.cpu.reg(Reg::Ecx)), (0x5678, 0x1234), "{bx:#x}");
    }
}

/// BOUND は、符号つきの下限と上限を含む範囲の外だけを #BR にする。上限の位置も番地の幅で回る。
#[test]
fn bound_refuses_only_indexes_outside_the_signed_range() {
    let refused = Err(Stop::Exception(Exception::Bound));
    for bx in [0x40u16, 0xFFFE] {
        for (index, expected) in [(0xFFFDu32, refused), (0xFFFE, Ok(())), (0, Ok(())), (5, Ok(())), (6, refused), (0x8000, refused)] {
            // BOUND AX, [BX] の範囲は -2 から 5。
            let mut machine = Machine::new(Mode::Real, &[0x62, 0x07]);
            for (at, word) in [(bx, 0xFFFEu16), (bx.wrapping_add(2), 5)] {
                let at = 0x2_0000 + usize::from(at);
                machine.bytes[at..at + 2].copy_from_slice(&word.to_le_bytes());
            }
            let mut cpu = real(0x100);
            cpu.segments.ds = Segment::real(STACK);
            cpu.cpu.set_reg(Reg::Eax, index);
            cpu.cpu.set_reg(Reg::Ebx, u32::from(bx));
            assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), expected, "{bx:#x} {index:#x}");
        }
    }
}

/// 10 進の補正は、AX とフラグと、仕様が値を定めていないフラグの印を書く。
#[test]
fn decimal_adjustments_write_the_accumulator_and_the_flags() {
    // AAM (45 = 4 と 5)。
    let mut machine = Machine::new(Mode::Real, &[0xD4, 0x0A]);
    let mut cpu = real(0x100);
    cpu.cpu.set_reg(Reg::Eax, 0x7777_002D);
    cpu.cpu.flags = Flags::from_bits(Flags::ZF);
    let done = step(&mut cpu, &mut machine).unwrap();
    assert_eq!((cpu.cpu.reg(Reg::Eax), done.undefined), (0x7777_0405, Flags::OF | Flags::AF | Flags::CF));
    assert!(cpu.cpu.flags.any(Flags::PF) && !cpu.cpu.flags.any(Flags::ZF));
}

/// セグメントの PUSH と POP は、セレクターを運ぶ。
#[test]
fn segment_pushes_and_pops_carry_the_selector() {
    // PUSH CS / POP ES。
    let mut machine = Machine::new(Mode::Real, &[0x0E, 0x07]);
    let mut cpu = real(0x100);
    cpu.segments.es = Segment::real(STACK);
    assert_eq!(run(&mut cpu, &mut machine, None, 2).stop, Stop::Budget);
    assert_eq!((cpu.segments.es, cpu.cpu.reg(Reg::Esp)), (Segment::real(CODE), 0x100));
}

/// ENTER は、深さ 0 なら BP だけを積み、深さ 1 なら新しい枠も、深さ 2 なら外側の枠も積む。
#[test]
fn enter_copies_as_many_frames_as_its_level() {
    for (level, stack) in [(0u8, &[0x200u16][..]), (1, &[0x200, 0xFE]), (2, &[0x200, 0xABCD, 0xFE])] {
        let mut machine = Machine::new(Mode::Real, &[0xC8, 0x10, 0x00, level]);
        machine.bytes[0x2_01FE..0x2_0200].copy_from_slice(&0xABCDu16.to_le_bytes());
        let mut cpu = real(0x100);
        cpu.cpu.set_reg(Reg::Ebp, 0x200);
        step(&mut cpu, &mut machine).unwrap();
        let sp = 0x100 - 2 * stack.len();
        let pushed: Vec<u16> = (0..stack.len()).map(|at| machine.word(0x2_00FE - 2 * at)).collect();
        assert_eq!(pushed, stack, "{level}");
        assert_eq!((cpu.cpu.reg(Reg::Ebp), cpu.cpu.reg(Reg::Esp)), (0xFE, u32::try_from(sp - 0x10).unwrap()), "{level}");
    }
}

/// CALL 5000:0123 は戻る番地を積んで移り、境界の中の命令は読まない。
#[test]
fn a_far_call_into_the_gate_stops_before_running_it() {
    let mut machine = Machine::new(Mode::Real, &[0x40, 0x9A, 0x23, 0x01, 0x00, 0x50]);
    let mut cpu = real(0x100);
    let gate = FarGate { selector: 0x5000, offsets: Gate { first: 0x100, last: 0x1FF } };
    assert_eq!(run(&mut cpu, &mut machine, Some(gate), 100), Ran { stop: Stop::Gate(0x123), steps: 2 });
    assert_eq!((cpu.segments.cs.selector, cpu.cpu.eip, cpu.cpu.reg(Reg::Esp)), (0x5000, 0x123, 0xFC));
    assert_eq!((machine.word(0x2_00FC), machine.word(0x2_00FE)), (6, CODE));
    // 同じ位置でも、セレクターが違えば止まらない。
    let mut machine = Machine::new(Mode::Real, &[0x90; 8]);
    let elsewhere = FarGate { selector: 0x5000, offsets: Gate { first: 0, last: 0xFFFF } };
    let mut cpu = real(0x100);
    assert_eq!(run(&mut cpu, &mut machine, Some(elsewhere), 3), Ran { stop: Stop::Budget, steps: 3 });
    assert_eq!(cpu.cpu.eip, 3);
}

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
    for (mode, kept) in [(Mode::User, Flags::IF), (Mode::Real, Flags::IOPL | Flags::NT)] {
        let mut machine = Machine::new(mode, &[0x9D]);
        machine.bytes[0x2_0000..0x2_0002].copy_from_slice(&[0x01, 0x70]);
        let mut cpu = real(0);
        cpu.cpu.flags = Flags::from_bits(Flags::IF);
        step(&mut cpu, &mut machine).unwrap();
        assert_eq!(cpu.cpu.flags, Flags::from_bits(Flags::CF | kept), "{mode:?}");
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

/// REP は一回ごとに止まれて (同じ命令の先頭へ戻る)、割り込みの後で続きから再開できる。
#[test]
fn repeated_strings_advance_one_iteration_at_a_time() {
    let mut machine = Machine::new(Mode::Real, &[0xF3, 0xAA, 0xF4]);
    let mut cpu = real(0x100);
    cpu.segments.es = Segment::real(STACK);
    cpu.cpu.set_reg(Reg::Eax, 0x5A);
    cpu.cpu.set_reg(Reg::Ecx, 0x9999_0003);
    cpu.cpu.set_reg(Reg::Edi, 0xFFFF);
    assert_eq!(run(&mut cpu, &mut machine, None, 2), Ran { stop: Stop::Budget, steps: 2 });
    assert_eq!((cpu.cpu.eip, cpu.cpu.reg(Reg::Ecx), cpu.cpu.reg(Reg::Edi)), (0, 0x9999_0001, 1));
    assert_eq!(run(&mut cpu, &mut machine, None, 10), Ran { stop: Stop::Halt, steps: 2 });
    assert_eq!((machine.bytes[0x2_FFFF], machine.word(0x2_0000)), (0x5A, 0x5A5A));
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

/// XABORT・XBEGIN の番号は、16 ビットのコードの動く CPU では定義されていない。
#[test]
fn transaction_opcodes_are_invalid() {
    for code in [[0xC6, 0xF8, 0, 0], [0xC7, 0xF8, 0, 0]] {
        assert_eq!(one(&code, |_| ()).2, Err(Stop::Exception(Exception::InvalidOpcode)));
    }
}

/// 実モードの x87 は、命令とデータの番地を線形番地で覚え、FNSTENV の実モードの形で書く。利用者のコードは位置のまま。
#[test]
fn real_mode_x87_remembers_linear_addresses() {
    // NOP / FDIV dword [BX] (0 で割る、隠していない) / FNSTENV [SI]。
    let code = [0x90, 0xD8, 0x37, 0xD9, 0x34];
    let run_with = |mode, control, budget| {
        let mut machine = Machine::new(mode, &code);
        let mut cpu = match mode {
            Mode::Real => real(0x100),
            Mode::User => user(&mut machine, CODE16),
        };
        if mode == Mode::Real {
            cpu.segments.ds = Segment::real(0x2001);
        }
        cpu.cpu.fpu.set_control(control);
        cpu.cpu.fpu.set_st(0, sake_cpu::f80::F80::ONE);
        cpu.cpu.set_reg(Reg::Ebx, 4);
        cpu.cpu.set_reg(Reg::Esi, 0x40);
        assert_eq!(run(&mut cpu, &mut machine, None, budget).stop, Stop::Budget);
        (cpu, machine)
    };
    let (cpu, machine) = run_with(Mode::Real, 0x037B, 3);
    assert_eq!((cpu.cpu.fpu.last_ip, cpu.cpu.fpu.last_opcode, cpu.cpu.fpu.last_data), (0x1_0001, 0x037, 0x2_0014));
    let env: Vec<u16> = (0..7).map(|at| machine.word(0x2_0050 + at * 2)).collect();
    assert_eq!(env[3..], [0x0001, 0x1037, 0x0014, 0x2000]);
    // 隠した例外では、データの番地は変わらない。
    let (cpu, _) = run_with(Mode::Real, 0x037F, 2);
    assert_eq!((cpu.cpu.fpu.last_ip, cpu.cpu.fpu.last_data), (0x1_0001, 0));
    let (mut cpu, mut machine) = run_with(Mode::User, 0x037B, 2);
    assert_eq!((cpu.cpu.fpu.last_ip, cpu.cpu.fpu.last_data), (1, 4));
    // 待っている例外は、次の待つ命令 (FWAIT) が #MF にする。
    machine.bytes[0x1_0003] = 0x9B;
    let pending: FloatPending = cpu.cpu.fpu.pending_error();
    assert_eq!(step(&mut cpu, &mut machine).map(|_| ()), Err(Stop::Exception(Exception::Float(pending))));
}

/// CPU の共通の状態は、平らな実行器と同じ型を使う (セグメントの無い命令は同じ答えになる)。
#[test]
fn flat_instructions_share_the_flat_state() {
    let (cpu, _, done) = one(&[0x01, 0xD8], |cpu| {
        cpu.cpu.set_reg(Reg::Eax, 0x1_FFFF);
        cpu.cpu.set_reg(Reg::Ebx, 1);
    });
    let flat: Cpu = cpu.cpu;
    assert_eq!((done, flat.reg(Reg::Eax)), (Ok(()), 0x1_0000));
    assert!(flat.flags.any(Flags::ZF) && flat.flags.any(Flags::CF));
}

/// 平らなセグメント (基底 0、上限 4 GiB、32 ビット)。
fn flat_segment(selector: u16) -> Segment {
    Segment { selector, base: 0, limit: u32::MAX, size: AddrSize::A32, rights: Rights::Data { writable: true, down: false } }
}

/// どのセレクターも平らなセグメントを指す、利用者のコードの世界。
struct FlatWorld(Machine);

impl Bus for FlatWorld {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.0.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.0.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.0.store(addr, data)
    }
}

impl World for FlatWorld {
    fn mode(&self) -> Mode {
        Mode::User
    }

    fn select(&mut self, _: SegReg, selector: u16, _: Segment) -> Result<Segment, Exception> {
        Ok(flat_segment(selector))
    }

    fn input(&mut self, _: u16, _: Width) -> u32 {
        panic!("利用者のコードが口を読んだ")
    }

    fn output(&mut self, _: u16, _: Width, _: u32) {
        panic!("利用者のコードが口へ書いた")
    }
}

/// 平らな実行器の止まり方を、セグメントのある実行器の言葉で言う。平らな実行器だけが扱わない命令は `None`。
fn stop_of(exit: Exit) -> Option<Stop> {
    let exception = |why| Some(Stop::Exception(why));
    match exit {
        Exit::Budget | Exit::Gate(_) => panic!("一命令の実行は実行量と境界で止まらない: {exit:?}"),
        Exit::Fault(fault) => Some(Stop::Memory(fault)),
        Exit::Unsupported(_) => None,
        Exit::TimeStamp => Some(Stop::TimeStamp),
        Exit::Trap(trap) => match trap {
            Trap::DivideError(why) => exception(Exception::Divide(why)),
            Trap::InvalidOpcode => exception(Exception::InvalidOpcode),
            Trap::Privileged | Trap::TooLong | Trap::Protection => exception(Exception::Protection(0)),
            Trap::FloatError(pending) => exception(Exception::Float(pending)),
            Trap::SimdError(unmasked) => exception(Exception::Simd(unmasked)),
            Trap::Breakpoint => Some(Stop::Interrupt(3)),
            Trap::Overflow => Some(Stop::Interrupt(4)),
            Trap::Interrupt(vector) => Some(Stop::Interrupt(vector)),
            Trap::SingleStep => Some(Stop::SingleStep),
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 10_000, ..ProptestConfig::default() })]

    /// 平らなセグメントでは、平らな実行器の扱う全ての命令が、平らな実行器と同じ状態・メモリ・止まり方になる。
    #[test]
    fn flat_segments_behave_like_the_flat_interpreter(
        code in prop::collection::vec(any::<u8>(), 15),
        registers in prop::array::uniform8(prop_oneof![4 => 0x2_0000u32..0x2_1000, 1 => 0x2_FFF0u32..0x3_0010, 1 => 0u32..40, 1 => any::<u32>()]),
        flags in any::<u32>(),
    ) {
        let mut machine = Machine::new(Mode::User, &code);
        for (at, byte) in machine.bytes[0x2_0000..].iter_mut().enumerate() {
            *byte = ((at * 0x9D) >> 3).to_le_bytes()[0];
        }
        let mut flat = Cpu::new(0x1_0000);
        for (reg, value) in Reg::ALL.into_iter().zip(registers) {
            flat.set_reg(reg, value);
        }
        flat.flags = flat.flags.with(Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::DF | Flags::OF | Flags::TF, flags);
        let mut segmented = SegCpu { cpu: flat, segments: Segments::all(flat_segment(0)), holds_interrupts: false };
        let mut flat_world = FlatWorld(Machine { bytes: machine.bytes.clone(), mode: Mode::User, ports: Vec::new() });

        let expected = sake_cpu::exec::step(&mut flat, &mut machine);
        let actual = step(&mut segmented, &mut flat_world);
        let expected = match expected {
            Ok(done) => Ok(done),
            Err(exit) => match stop_of(exit) {
                Some(stop) => Err(stop),
                None => return Ok(()),
            },
        };
        prop_assert_eq!(segmented.cpu, flat);
        // 続けて積む命令 (PUSHA・ENTER) は、途中で失敗すると積んだ分が残る (80386 の記録と同じ)。平らな実行器は
        // 先に全ての範囲を確かめるので、失敗の番地と残るメモリだけは比べない。
        // 4 GiB の端をまたぐ範囲は、メモリより先にセグメントの上限が拒む。
        match (actual, expected) {
            (Err(Stop::Memory(actual)), Err(Stop::Memory(expected))) => {
                prop_assert_eq!((actual.access, actual.cause), (expected.access, expected.cause));
            }
            (Err(Stop::Exception(Exception::Stack(0) | Exception::Protection(0))), Err(Stop::Memory(expected)))
                if expected.addr >= u32::MAX - 0x200 => {}
            _ => {
                prop_assert_eq!(actual, expected);
                prop_assert!(flat_world.0.bytes == machine.bytes, "メモリが違う");
            }
        }
    }
}
}
