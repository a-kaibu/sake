//! 命令を続けて実行するときの性質。全ての番地が読めて、選んだ範囲だけが失敗するメモリの上で、でたらめな命令の並びを動かす。
//! 命令ごとの値の意味は checks/x86-oracle が実 CPU と比べる。

use sake_cpu::inst::StackOp;
use proptest::prelude::*;
use sake_cpu::decode::mmx::touches_mm;
use sake_cpu::decode::sse::{Mandatory, shift_group};
use sake_cpu::decode::x87::{memory, register};
use sake_cpu::decode::{Cursor, DecodeError, decode};
use sake_cpu::exec::{Access, Bus, Cause, Exit, Gate, MemFault, Ran, decode_at, fetch_decode, reported, run, step, step_decoded, step_inst};
use sake_cpu::fpu::Parts;
use sake_cpu::inst::mmx::{MmCount, Mmx};
use sake_cpu::inst::x87::{Layout, Operand, X87};
use sake_cpu::inst::{MemRef, Op, Place, Rep, StrOp, Trap};
use sake_cpu::{Cpu, Flags, Reg};

/// 命令の並びを置く番地。
const CODE: u32 = 0x40_0000;

/// どの番地も読めるメモリ。書いていない番地の中身は番地から決まり、`refused` を超える番地の読み書きは失敗する。
#[derive(Clone, Debug, PartialEq, Eq)]
struct World {
    code: Vec<u8>,
    written: Vec<(u32, u8)>,
    touched: Vec<(Access, u32)>,
    refused: bool,
}

impl World {
    const fn new(code: Vec<u8>) -> World {
        World { code, written: Vec::new(), touched: Vec::new(), refused: false }
    }

    fn byte(&self, addr: u32) -> u8 {
        if let Some((_, byte)) = self.written.iter().rev().find(|(at, _)| *at == addr) {
            return *byte;
        }
        let made = addr.wrapping_mul(0x9E37_79B1).to_be_bytes()[0];
        let Some(at) = addr.checked_sub(CODE) else { return made };
        usize::try_from(at).ok().and_then(|at| self.code.get(at).copied()).unwrap_or(made)
    }

    fn touch(&mut self, access: Access, addr: u32, len: usize) -> Result<(), MemFault> {
        self.touched.push((access, addr));
        let end = u64::from(addr).saturating_add(u64::try_from(len).unwrap_or(u64::MAX));
        if self.refused && access != Access::Execute || end > 1 << 32 {
            return Err(MemFault { addr, access, cause: Cause::NotPresent });
        }
        Ok(())
    }

    fn read(&self, addr: u32, out: &mut [u8]) {
        for (at, byte) in (addr..=u32::MAX).zip(out) {
            *byte = self.byte(at);
        }
    }
}

impl Bus for World {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.touch(Access::Read, addr, out.len())?;
        self.read(addr, out);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.touch(Access::Execute, addr, out.len())?;
        self.read(addr, out);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.touch(Access::Write, addr, data.len())?;
        self.written.extend((addr..=u32::MAX).zip(data.iter().copied()));
        Ok(())
    }
}

/// よく使う命令の先頭に寄せた、命令の並びのバイト。
fn code() -> impl Strategy<Value = Vec<u8>> {
    let byte = prop_oneof![
        4 => any::<u8>(),
        2 => 0x00..0x40u8,
        1 => 0x40..0x60u8,
        2 => 0x80..0x90u8,
        1 => prop::sample::select(&[0x0Fu8, 0x66, 0xF2, 0xF3, 0xA4, 0xA5, 0xA6, 0xAB, 0xAC, 0xAE, 0xD8, 0xD9, 0xDC, 0xDD, 0xDE][..]),
    ];
    prop::collection::vec(byte, 40)
}

/// 二バイトの番号の、読んで書き戻す命令とその仲間に寄せた、命令一つのバイト。
fn updating() -> impl Strategy<Value = Vec<u8>> {
    let opcode = prop::sample::select(&[0xA3u8, 0xAB, 0xB3, 0xBB, 0xBA, 0xA4, 0xAC, 0xB0, 0xB1, 0xC0, 0xC1, 0xC7][..]);
    (opcode, 0..8u8, 0..8u8, any::<[u8; 2]>()).prop_map(|(opcode, field, rm, [near, count])| vec![0x0F, opcode, 0x40 | field << 3 | rm, near, count, count])
}

/// 動きだす所の状態。
fn start() -> impl Strategy<Value = Cpu> {
    let value = prop_oneof![3 => 0x1000..0x80_0000u32, 1 => 0..8u32, 1 => any::<u32>()];
    (prop::array::uniform8(value), any::<u32>()).prop_map(|(values, flags)| {
        let mut cpu = Cpu::new(CODE);
        for (reg, value) in Reg::ALL.into_iter().zip(values) {
            cpu.set_reg(reg, value);
        }
        cpu.flags = cpu.flags.popped(flags & !Flags::TF);
        cpu
    })
}

/// 接頭辞の無い、番地 `at` のメモリ一つを相手とする命令のバイト列。
fn absolute(opcode: &[u8], field: u8, at: u32, rest: [u8; 4]) -> Vec<u8> {
    let mut bytes = opcode.to_vec();
    bytes.push(field << 3 | 5);
    bytes.extend(at.to_le_bytes());
    bytes.extend(rest);
    bytes
}

/// 接頭辞のバイト。
const fn prefix_byte(prefix: Mandatory) -> Option<u8> {
    match prefix {
        Mandatory::None => None,
        Mandatory::Op => Some(0x66),
        Mandatory::Rep => Some(0xF3),
        Mandatory::Repne => Some(0xF2),
    }
}

fn prefix() -> impl Strategy<Value = Mandatory> {
    prop::sample::select(&[Mandatory::None, Mandatory::Op, Mandatory::Rep, Mandatory::Repne][..])
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 3_000, ..ProptestConfig::default() })]

    /// 続けて動かすことは、一つずつ動かすことと同じ。どこで区切っても、解読してから動かしても、状態とメモリと止まり方が同じ。
    #[test]
    fn a_run_is_its_steps(code in code(), cpu in start(), budget in 0..12u64, cut in 0..12u64) {
        let (mut whole, mut world) = (cpu, World::new(code));
        let (mut parts, mut parts_world) = (whole, world.clone());
        let (mut single, mut single_world) = (whole, world.clone());

        let ran = run(&mut whole, &mut world, None, budget);

        let first = run(&mut parts, &mut parts_world, None, budget.min(cut));
        let second = if first.exit == Exit::Budget {
            let left = run(&mut parts, &mut parts_world, None, budget.saturating_sub(first.steps));
            Ran { steps: first.steps.saturating_add(left.steps), ..left }
        } else {
            first
        };
        prop_assert_eq!(second, ran);
        prop_assert_eq!((parts, &parts_world), (whole, &world));

        let mut exit = Exit::Budget;
        let mut completed = 0u64;
        for _ in 0..budget {
            let mut plain = single;
            let mut plain_world = single_world.clone();
            let (mut given, mut given_world) = (single, single_world.clone());
            let expected = step(&mut plain, &mut plain_world);
            // 命令を解読しておいて渡しても、同じ命令になる。
            let read = fetch_decode(&mut given_world, given.eip);
            let done = read.and_then(|inst| step_inst(&mut given, &mut given_world, inst));
            prop_assert_eq!(done, expected);
            prop_assert_eq!((given, &given_world), (plain, &plain_world));

            let decoded = decode_at(&mut single_world, single.eip);
            prop_assert_eq!(decoded.inst(), read);
            let done = step_decoded(&mut single, &mut single_world, decoded);
            prop_assert_eq!(done, expected);
            prop_assert_eq!((single, &single_world), (plain, &plain_world));
            if let Err(why) = done {
                exit = why;
                // 命令を終えてから止まるものだけを数える。
                completed = completed.saturating_add(u64::from(matches!(why, Exit::Trap(Trap::Breakpoint | Trap::Overflow | Trap::Interrupt(_) | Trap::SingleStep))));
                break;
            }
            completed = completed.saturating_add(1);
        }
        prop_assert_eq!(ran.steps, completed);
        prop_assert_eq!((single, &single_world), (whole, &world));
        prop_assert_eq!(exit, ran.exit);
    }

    /// 境界は、その範囲の命令を読まずに止める。それまでの実行は、境界が無いときと同じ。
    #[test]
    fn a_gate_only_stops(code in code(), cpu in start(), from in 0..20u32, len in 1..8u32, budget in 0..12u64) {
        let gate = Gate { first: CODE.wrapping_add(from), last: CODE.wrapping_add(from).wrapping_add(len) };
        let (mut gated, mut world) = (cpu, World::new(code));
        let (mut free, mut free_world) = (gated, world.clone());
        let ran = run(&mut gated, &mut world, Some(gate), budget);
        if let Exit::Gate(at) = ran.exit {
            prop_assert!(gate.contains(at) && at == gated.eip);
            prop_assert_eq!(run(&mut free, &mut free_world, None, ran.steps), Ran { exit: Exit::Budget, steps: ran.steps });
            prop_assert!(world.touched.iter().all(|(access, addr)| *access != Access::Execute || !gate.contains(*addr)));
        } else {
            prop_assert!(!gate.contains(gated.eip) || ran.steps == budget || ran.exit != Exit::Budget);
            prop_assert_eq!(run(&mut free, &mut free_world, None, budget), ran);
        }
        prop_assert_eq!((gated, world), (free, free_world));
    }

    /// 読んで書き戻す命令だけが同じ番地を読んでから書く。その読み出しの失敗は、書き込みの失敗として報せる。
    #[test]
    fn only_updates_read_what_they_write(code in prop_oneof![code(), updating()], cpu in start()) {
        let mut world = World::new(code);
        let Ok(inst) = fetch_decode(&mut world, CODE) else { return Ok(()) };
        let updates = inst.op.writes_back_memory();
        world.touched.clear();

        let (mut open, mut open_world) = (cpu, world.clone());
        let done = step(&mut open, &mut open_world);
        let data: Vec<(Access, u32)> = open_world.touched.into_iter().filter(|(access, _)| *access != Access::Execute).collect();
        let shifts = matches!(inst.op, Op::Shift { .. } | Op::DoubleShift { .. });
        let moves = matches!(inst.op, Op::Str { .. } | Op::Stack(StackOp::Push { .. } | StackOp::Pop { .. }) | Op::Call { .. });
        if let [(Access::Read, from), (Access::Write, to)] = data.as_slice() && !moves {
            prop_assert_eq!(from, to);
            prop_assert!(updates, "{:?}", inst.op);
        } else if done.is_ok() && !shifts {
            prop_assert!(!updates, "{:?} {:?}", inst.op, data);
        }

        let (mut shut, mut shut_world) = (cpu, World { refused: true, ..world });
        if let Err(Exit::Fault(fault)) = step(&mut shut, &mut shut_world) {
            let Some((access, addr)) = shut_world.touched.iter().copied().find(|(access, _)| *access != Access::Execute) else {
                return Err(TestCaseError::fail("失敗したのに触れていない"));
            };
            let raw = MemFault { addr, access, cause: fault.cause };
            prop_assert_eq!(fault, reported(&mut shut_world, CODE, raw));
            prop_assert_eq!(fault, inst.op.reported(raw));
            prop_assert_eq!(fault.access, if updates { Access::Write } else { access });
        }
    }

    /// 文字列命令は、使う番地のレジスタだけを進める。比べる命令は、繰り返しの接頭辞の望む結果の間だけ続く。
    #[test]
    fn string_instructions_move_their_pointers(op in prop::sample::select(&[(0xA4u8, StrOp::Movs), (0xA6, StrOp::Cmps), (0xAA, StrOp::Stos), (0xAC, StrOp::Lods), (0xAE, StrOp::Scas)][..]), repeat in prop::sample::select(&[(None, Rep::None), (Some(0xF3u8), Rep::Rep), (Some(0xF2), Rep::Repne)][..]), from in 0x1000..0x2000u32, to in 0x5000..0x6000u32, count in 2..9u32, same in any::<bool>()) {
        let ((opcode, op), (byte, rep)) = (op, repeat);
        let mut world = World::new(byte.into_iter().chain([opcode]).collect());
        let mut cpu = Cpu::new(CODE);
        cpu.set_reg(Reg::Esi, from);
        cpu.set_reg(Reg::Edi, to);
        cpu.set_reg(Reg::Ecx, count);
        if same {
            cpu.set_reg(Reg::Eax, u32::from(world.byte(to)));
            world.written.push((from, world.byte(to)));
        }
        let before = cpu;
        let [al, ..] = cpu.reg(Reg::Eax).to_le_bytes();
        let equal = world.byte(to) == if op == StrOp::Cmps { world.byte(from) } else { al };
        prop_assert!(step(&mut cpu, &mut world).is_ok());
        let touched = |at| world.touched.iter().any(|(_, addr)| *addr == at);
        prop_assert_eq!(op.pointers(), (touched(from), touched(to)));
        prop_assert_eq!((cpu.reg(Reg::Esi) != from, cpu.reg(Reg::Edi) != to), op.pointers());
        // REPE は等しい間、REPNE は等しくない間だけ続く。比べない命令は、数が尽きるまで続く。
        let compares = matches!(op, StrOp::Cmps | StrOp::Scas);
        let wanted = match rep {
            Rep::None => None,
            Rep::Rep => compares.then_some(true),
            Rep::Repne => compares.then_some(false),
        };
        prop_assert_eq!(op.repeat_while(rep), wanted);
        prop_assert_eq!(cpu.eip != before.eip, rep == Rep::None || wanted.is_some_and(|wanted| wanted != equal));
    }

    /// 番地を替えた x87 の命令は、その番地で解読した命令と同じ。解読は番号と欄だけで決まる。
    #[test]
    fn x87_instructions_move_to_an_address(opcode in 0xD8..=0xDFu8, field in 0..8u8, i in 0..8u8, from in any::<u32>(), to in any::<u32>()) {
        let at = |addr| decode(&absolute(&[opcode], field, addr, [0; 4]), 0).map(|inst| inst.op);
        match (at(from), at(to)) {
            (Ok(Op::X87(near)), Ok(Op::X87(far))) => {
                prop_assert_eq!(near.at_address(to), far);
                if let (X87::Load(near) | X87::Arith { src: near, .. } | X87::Compare { src: near, .. } | X87::Store { dst: near, .. }, X87::Load(far) | X87::Arith { src: far, .. } | X87::Compare { src: far, .. } | X87::Store { dst: far, .. }) = (near, far) {
                    prop_assert_eq!(near.at_address(to), far);
                }
                let layout = if let X87::LoadEnv(_, layout) | X87::StoreEnv(_, layout) | X87::Save(_, layout) | X87::Restore(_, layout) = far { layout } else { Layout::Bits32 };
                prop_assert_eq!(memory(opcode, field, MemRef::absolute(to), layout), Ok(far));
            }
            (near, far) => {
                prop_assert_eq!(near, Err(DecodeError::Invalid));
                prop_assert_eq!(far, Err(DecodeError::Invalid));
            }
        }
        let direct = decode(&[opcode, 0xC0 | field << 3 | i], 0).map(|inst| inst.op);
        prop_assert_eq!(register(opcode, field, i).map(Op::X87), direct);
        prop_assert_eq!(Operand::St(i).at_address(to), Operand::St(i));
        if let Ok(Op::X87(op)) = direct {
            prop_assert_eq!(op.at_address(to), op);
        }
    }

    /// 番地を替えた MMX の命令は、その番地で解読した命令と同じ。MM レジスタに触れる番号だけが MMX の命令になる。
    #[test]
    fn mmx_instructions_move_to_an_address(prefix in prefix(), opcode in any::<u8>(), field in 0..8u8, rm in 0..8u8, rest in any::<[u8; 4]>(), from in any::<u32>(), to in any::<u32>()) {
        let start: Vec<u8> = prefix_byte(prefix).into_iter().chain([0x0F, opcode]).collect();
        let at = |addr| decode(&absolute(&start, field, addr, rest), 0).map(|inst| inst.op);
        let [first, second, third, fourth] = rest;
        let direct: Vec<u8> = start.iter().copied().chain([0xC0 | field << 3 | rm, first, second, third, fourth]).collect();
        let direct = decode(&direct, 0).map(|inst| inst.op);
        for op in [at(from), direct].into_iter().flatten() {
            prop_assert_eq!(matches!(op, Op::Mmx(_)), touches_mm(prefix, opcode), "{:?}", op);
        }
        if let (Ok(Op::Mmx(near)), Ok(Op::Mmx(far))) = (at(from), at(to)) {
            prop_assert_eq!(near.at_address(to), far);
        }
        match direct {
            Ok(Op::Mmx(Mmx::MoveToMm { mm, .. })) => prop_assert_eq!(Mmx::MoveToMm { mm, src: Place::Mem(MemRef::absolute(from)) }.at_address(to), Mmx::MoveToMm { mm, src: Place::Mem(MemRef::absolute(to)) }),
            Ok(Op::Mmx(Mmx::InsertWord { .. })) => {
                let (Ok(Op::Mmx(near)), Ok(Op::Mmx(far))) = (direct, at(to)) else { return Err(TestCaseError::fail("メモリの形が無い")) };
                prop_assert_eq!(near.at_address(to), far);
            }
            Ok(Op::Mmx(Mmx::MaskedStore { src, mask, .. })) => {
                let Ok(Op::Mmx(op)) = direct else { return Ok(()) };
                prop_assert_eq!(op.at_address(to), Mmx::MaskedStore { src, mask, at: MemRef::absolute(to) });
            }
            Ok(Op::Mmx(op)) => prop_assert_eq!(op.at_address(to), op),
            Ok(_) | Err(_) => {}
        }
        // 即値で動かす組は、番号と欄が決める。
        if prefix == Mandatory::None && (0x71..=0x73).contains(&opcode) {
            let expected = shift_group(opcode, field).map(|(op, lane)| Op::Mmx(Mmx::Shift { op, lane, dst: rm, count: MmCount::Imm(first) }));
            prop_assert_eq!(direct.ok(), expected);
        } else if !(0x71..=0x73).contains(&opcode) {
            prop_assert_eq!(shift_group(opcode, field), None);
        }
    }

    /// 隠していない例外が待っていれば、待つ命令だけが #MF で止まる。完了した MMX の命令は、MMX の状態に移る。
    #[test]
    fn waiting_instructions_meet_the_pending_error(mmx in any::<bool>(), prefix in prefix(), opcode in any::<u8>(), modrm in any::<u8>(), rest in prop::array::uniform8(any::<u8>()), pending in any::<bool>(), cpu in start()) {
        let head: Vec<u8> = if mmx { prefix_byte(prefix).into_iter().chain([0x0F, opcode]).collect() } else { vec![0xD8 | opcode & 7] };
        let mut world = World::new(head.into_iter().chain([modrm]).chain(rest).collect());
        let mut cpu = cpu;
        cpu.fpu.set_parts(Parts { top: 3, empty: 0x81, control: 0x037E, status: u16::from(pending), ..cpu.fpu.parts() });
        let Ok(inst) = fetch_decode(&mut world, CODE) else { return Ok(()) };
        let waits = if let Op::X87(op) = inst.op {
            op.waits()
        } else if let Op::Mmx(op) = inst.op {
            op.waits()
        } else {
            return Ok(());
        };
        let before = cpu.fpu.parts();
        let done = step(&mut cpu, &mut world);
        if pending {
            prop_assert_eq!(matches!(done, Err(Exit::Trap(Trap::FloatError(_)))), waits, "{:?} {:?}", inst.op, done);
        }
        if let (Op::Mmx(op), Ok(_)) = (inst.op, done) {
            let after = cpu.fpu.parts();
            let expected = match (op, op.enters()) {
                (Mmx::Empty, enters) => {
                    prop_assert!(!enters);
                    (0, 0xFF)
                }
                (_, true) => (0, 0),
                (_, false) => (before.top, before.empty),
            };
            prop_assert_eq!((after.top, after.empty), expected, "{:?}", op);
        }
    }

    /// 次のバイトを覗いても進まず、読んだ値と同じ。15 バイトを読み終えれば、続きがあっても長すぎる。
    #[test]
    fn peeking_does_not_advance(bytes in prop::collection::vec(any::<u8>(), 0..20)) {
        let mut cur = Cursor::new(&bytes);
        for at in 0..20usize {
            let seen = cur.peek();
            let expected = if at >= 15 { Err(DecodeError::TooLong) } else { bytes.get(at).copied().ok_or(DecodeError::Short) };
            prop_assert_eq!(seen, expected);
            prop_assert_eq!(cur.peek(), seen);
            if cur.u8() != seen {
                return Err(TestCaseError::fail("覗いた値と読んだ値が違う"));
            }
            if seen.is_err() {
                break;
            }
        }
    }
}
