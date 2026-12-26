//! 記録の一つを [`sake_cpu::segmented`] で実行して、後の状態を比べる。

use crate::moo::{Slot, State, Test};
use sake_cpu::alu::Shift;
use sake_cpu::inst::{Count, Op};
use sake_cpu::exec::{Access, Bus, Cause, MemFault};
use sake_cpu::segmented::exec::{Stop, deliver_real, fetch_decode, step};
use sake_cpu::segmented::inst::SegOp;
use sake_cpu::segmented::{Exception, Mode, SegCpu, SegReg, Segment, World, select_real};
use sake_cpu::{Cpu, Flags, Reg, Width};

/// 実モードで届く線形番地 (FFFF:FFFF の次まで)。
const SPAN: usize = 0x11_0000;
/// 記録に無い番地の値。
const EMPTY: u8 = 0;
/// 一つの記録で実行する命令 (文字列命令は一回ずつ) の上限。
const STEPS: usize = 200_000;
/// 比べるフラグ: 割り込みと入出力の権限も含む、386 が持つもの全て (RF と予約を除く)。
const COMPARED: u32 = 0x7FD5;

/// 1 MiB と 64 KiB のメモリ。書いた番地を覚え、次の記録の前に戻す。
pub struct Machine {
    ram: Vec<u8>,
    touched: Vec<u32>,
}

impl Default for Machine {
    fn default() -> Machine {
        Machine { ram: vec![EMPTY; SPAN], touched: Vec::new() }
    }
}

impl Machine {
    fn range(&self, addr: u32, len: usize, access: Access) -> Result<std::ops::Range<usize>, MemFault> {
        let fault = MemFault { addr, access, cause: Cause::NotPresent };
        let start = usize::try_from(addr).map_err(|_| fault)?;
        let end = start.checked_add(len).filter(|&end| end <= self.ram.len()).ok_or(fault)?;
        Ok(start..end)
    }

    fn put(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = self.range(addr, data.len(), Access::Write)?;
        self.touched.extend((addr..).take(data.len()));
        self.ram[range].copy_from_slice(data);
        Ok(())
    }

    fn byte(&self, addr: u32) -> Option<u8> {
        usize::try_from(addr).ok().and_then(|at| self.ram.get(at)).copied()
    }

    fn clear(&mut self) {
        for at in std::mem::take(&mut self.touched) {
            if let Some(byte) = usize::try_from(at).ok().and_then(|at| self.ram.get_mut(at)) {
                *byte = EMPTY;
            }
        }
    }
}

impl Bus for Machine {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(&self.ram[self.range(addr, out.len(), Access::Read)?]);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        out.copy_from_slice(&self.ram[self.range(addr, out.len(), Access::Execute)?]);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.put(addr, data)
    }
}

impl World for Machine {
    fn mode(&self) -> Mode {
        Mode::Real
    }

    fn select(&mut self, _: SegReg, selector: u16, now: Segment) -> Result<Segment, Exception> {
        Ok(select_real(selector, now))
    }

    fn input(&mut self, port: u16, width: Width) -> u32 {
        // 記録を取った基板の口には何も繋がっておらず、全てのビットが 1 と読める。386EX の中にある
        // 番地の割り当ての設定 (REMAPCFG、22h) だけは 7Fh と読める。
        let byte = |at: u32| if u32::from(port) + at == 0x22 { 0x7F } else { 0xFF };
        u32::from_le_bytes([byte(0), byte(1), byte(2), byte(3)]) & width.mask()
    }

    fn output(&mut self, _: u16, _: Width, _: u32) {}
}

const GENERAL: [(Slot, Reg); 8] = [
    (Slot::Eax, Reg::Eax),
    (Slot::Ebx, Reg::Ebx),
    (Slot::Ecx, Reg::Ecx),
    (Slot::Edx, Reg::Edx),
    (Slot::Esi, Reg::Esi),
    (Slot::Edi, Reg::Edi),
    (Slot::Ebp, Reg::Ebp),
    (Slot::Esp, Reg::Esp),
];

const SEGMENTS: [(Slot, SegReg); 6] = [
    (Slot::Cs, SegReg::Cs),
    (Slot::Ds, SegReg::Ds),
    (Slot::Es, SegReg::Es),
    (Slot::Fs, SegReg::Fs),
    (Slot::Gs, SegReg::Gs),
    (Slot::Ss, SegReg::Ss),
];

fn load(state: &State) -> Result<SegCpu, String> {
    let reg = |slot: Slot| state.reg(slot).ok_or_else(|| format!("記録に前の {slot:?} が無い"));
    let mut cpu = SegCpu::real(sake_cpu::segmented::Start { selector: 0, ip: 0 });
    for (slot, name) in GENERAL {
        cpu.cpu.regs.set_reg(name, reg(slot)?);
    }
    for (slot, name) in SEGMENTS {
        let selector = u16::try_from(reg(slot)?).map_err(|_| format!("{slot:?} が 16 ビットでない"))?;
        cpu.segments.set(name, select_real(selector, *cpu.segments.get(name)));
    }
    cpu.cpu.regs.eip = reg(Slot::Eip)?;
    let flags = reg(Slot::Eflags)?;
    cpu.cpu.regs.flags = Flags::from_bits(flags & COMPARED);
    Ok(cpu)
}

/// 仕様が値を定めていないために、記録と比べないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unspecified {
    /// 結果そのもの: 幅を超える回数の SHLD・SHRD。
    Result,
    /// フラグのビット。
    Flags(u32),
    /// ESP の上の 16 ビット: 16 ビットのスタックの POPAD は、80386 だけがスタックの値を入れ、後の CPU は変えない。
    StackHigh,
}

/// 命令の、仕様が値を定めていないもの (SDM vol.2 の各命令の「Flags Affected」)。実行器が知らせる分
/// ([`sake_cpu::exec::Stepped::undefined`]) のほかの、例外で終わったときの分と、幅を超える回数の分。
fn unspecified(op: SegOp, cpu: &Cpu, exception: Option<u8>) -> Unspecified {
    let status = Flags::CF | Flags::PF | Flags::AF | Flags::ZF | Flags::SF | Flags::OF;
    let count = |count: Count| match count {
        Count::Imm(count) => u32::from(count) % 32,
        Count::Cl => cpu.regs.reg(Reg::Ecx) % 32,
    };
    match op {
        // DIV・IDIV・AAM が #DE を起こすとき、フラグは全て定まっていない。
        _ if exception == Some(0) => Unspecified::Flags(status),
        SegOp::Flat(Op::Shift { op: Shift::Shl | Shift::Shr | Shift::Sar, width, count: by, .. }) if count(by) >= width.bits() => {
            Unspecified::Flags(Flags::CF)
        }
        SegOp::Flat(Op::DoubleShift { width, count: by, .. }) if count(by) > width.bits() => Unspecified::Result,
        SegOp::PopAll { width: Width::W32 } if exception.is_none() => Unspecified::StackHigh,
        _ => Unspecified::Flags(0),
    }
}

/// 命令を実行し、HLT で止まるまで進める。最初の命令の、値の定まらないフラグを返す。
fn drive(cpu: &mut SegCpu, machine: &mut Machine, seen: &mut Option<u8>) -> Result<u32, String> {
    let mut undefined = 0;
    for _ in 0..STEPS {
        let vector = match step(cpu, machine) {
            Ok(done) => {
                undefined |= done.undefined;
                continue;
            }
            Err(Stop::Halt) => return Ok(undefined),
            Err(Stop::Interrupt(vector)) => {
                seen.get_or_insert(vector);
                vector
            }
            Err(Stop::SingleStep) => 1,
            Err(Stop::Exception(exception)) => {
                seen.get_or_insert(exception.vector());
                exception.vector()
            }
            Err(stop) => return Err(format!("止まった: {stop:x?}")),
        };
        deliver_real(cpu, machine, vector).map_err(|stop| format!("割り込み {vector} を届けられない: {stop:x?}"))?;
    }
    Err("HLT に着かない".to_owned())
}

/// 比べた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 記録と同じ。
    Same,
    /// 仕様が結果を定めていない (理由)。
    Unspecified(&'static str),
    /// 違う (違いの全て)。
    Different(String),
}

/// 記録の一つを実行して比べる。
pub fn check(machine: &mut Machine, test: &Test) -> Outcome {
    if scales_nothing(&test.bytes) {
        return Outcome::Unspecified("添字の無い SIB に倍率がある (80386 は基底に掛け、後の CPU は掛けない)");
    }
    let result = compare(machine, test);
    machine.clear();
    result.unwrap_or_else(Outcome::Different)
}

/// 命令のアドレスが、添字の無い SIB に倍率を付けているか。
fn scales_nothing(bytes: &[u8]) -> bool {
    let is_prefix = |byte: &u8| matches!(byte, 0x26 | 0x2E | 0x36 | 0x3E | 0x64 | 0x65 | 0x66 | 0x67 | 0xF0 | 0xF2 | 0xF3);
    let (prefixes, rest) = bytes.split_at(bytes.iter().position(|byte| !is_prefix(byte)).unwrap_or(bytes.len()));
    let rest = rest.strip_prefix(&[0x0F]).unwrap_or(rest);
    let &[opcode, modrm, sib, ..] = rest else { return false };
    // ModR/M を持たない、番地の幅の付く命令 (直の番地の MOV)。
    let direct = matches!(opcode, 0xA0..=0xA3) && rest.len() == bytes.len() - prefixes.len();
    prefixes.contains(&0x67) && !direct && modrm < 0xC0 && modrm % 8 == 4 && sib >> 3 & 7 == 4 && sib >= 0x40
}

fn compare(machine: &mut Machine, test: &Test) -> Result<Outcome, String> {
    for &(at, value) in &test.before.ram {
        machine.put(at, &[value]).map_err(|fault| format!("記録の番地が範囲の外: {fault:x?}"))?;
    }
    let mut cpu = load(&test.before)?;
    let mut exception = None;
    let first = fetch_decode(&cpu, machine);
    let before = cpu.cpu;
    let mut undefined = drive(&mut cpu, machine, &mut exception)?;
    let mut stack = u32::MAX;
    match first.map_or(Unspecified::Flags(0), |inst| unspecified(inst.op, &before, exception)) {
        Unspecified::Result => return Ok(Outcome::Unspecified("SHLD・SHRD の回数が幅を超える")),
        Unspecified::Flags(flags) => undefined |= flags,
        Unspecified::StackHigh => stack = 0xFFFF,
    }
    let mut wrong = Vec::new();
    let mut differ = |name: String, got: u32, want: u32, mask: u32| {
        if (got ^ want) & mask != 0 {
            wrong.push(format!("{name} = {got:x} (実機 {want:x})"));
        }
    };
    let want = |slot: Slot| test.after.reg(slot).or_else(|| test.before.reg(slot)).unwrap_or(0);
    if exception != test.exception.map(|(vector, _)| vector) {
        differ(format!("例外 {exception:?}、実機 {:?}", test.exception), 0, 1, 1);
    }
    for (slot, name) in GENERAL {
        differ(format!("{name:?}"), cpu.cpu.regs.reg(name), want(slot), if name == Reg::Esp { stack } else { u32::MAX });
    }
    for (slot, name) in SEGMENTS {
        differ(format!("{name:?}"), u32::from(cpu.segments.get(name).selector), want(slot), u32::MAX);
    }
    differ("Eip".to_owned(), cpu.cpu.regs.eip, want(Slot::Eip), u32::MAX);
    differ("Flags".to_owned(), cpu.cpu.regs.flags.pushed(), want(Slot::Eflags), COMPARED & !undefined);
    let mut addresses: Vec<u32> = machine.touched.iter().copied().chain(test.after.ram.iter().map(|&(at, _)| at)).collect();
    addresses.sort_unstable();
    addresses.dedup();
    for at in addresses {
        let last = |ram: &[(u32, u8)]| ram.iter().rev().find(|&&(address, _)| address == at).map(|&(_, value)| value);
        let want = last(&test.after.ram).or_else(|| last(&test.before.ram)).unwrap_or(EMPTY);
        if last(&test.after.ram).is_none() && last(&test.before.ram).is_none() {
            differ(format!("[{at:x}] に書いた、記録に無い"), 0, 1, 1);
        }
        // 例外が積んだ FLAGS の、値の定まらないビット。
        let mask = match test.exception {
            Some((_, flags)) if at.wrapping_sub(flags) < 2 => !(undefined >> (8 * at.wrapping_sub(flags))) & 0xFF,
            _ => 0xFF,
        };
        differ(format!("[{at:x}]"), u32::from(machine.byte(at).unwrap_or(EMPTY)), u32::from(want), mask);
    }
    if wrong.is_empty() { Ok(Outcome::Same) } else { Err(wrong.join("、")) }
}
