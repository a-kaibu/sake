//! 試験の道具: メモリ、乱数、持ち上げる命令の列、参照実行器との比べ方、z3。

use std::io::Write;
use std::process::{Command, Stdio};

use sake_cpu::decode::decode;
use sake_cpu::exec::{Access, Bus, Cause, Exit, MemFault, step};
use sake_cpu::{Cpu, Flags, Reg};
use sake_ssa::eval::{Ran, eval};
use sake_ssa::ir::Block;
use sake_ssa::lift::{branches, lift};

pub(super) const CODE: u32 = 0x1000;
pub(super) const DATA: u32 = 0x3000;
pub(super) const END: u32 = 0x7000;

/// CODE から DATA の手前は読み出しと実行、DATA から END の手前は読み書きができる。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ram {
    pub(super) base: u32,
    pub(super) bytes: Vec<u8>,
    /// 書き込める最初のアドレス。
    pub(super) writable: u32,
    /// 命令の領域 (writable の手前) にも書けるか (自分を書き換えるプログラム)。
    pub(super) code_writable: bool,
}

impl Ram {
    pub(super) fn new() -> Ram {
        Ram { base: CODE, bytes: vec![0; usize::try_from(END.checked_sub(CODE).unwrap()).unwrap()], writable: DATA, code_writable: false }
    }

    fn check(&self, addr: u32, len: usize, access: Access) -> Result<usize, MemFault> {
        let end = self.base.checked_add(u32::try_from(self.bytes.len()).unwrap()).unwrap();
        for offset in 0..u32::try_from(len).unwrap() {
            let Some(at) = addr.checked_add(offset) else { return Err(MemFault { addr, access, cause: Cause::NotPresent }) };
            if !(self.base..end).contains(&at) {
                return Err(MemFault { addr: at, access, cause: Cause::NotPresent });
            }
            let denied = match access {
                Access::Read => false,
                Access::Write => at < self.writable && !self.code_writable,
                Access::Execute => at >= self.writable,
            };
            if denied {
                return Err(MemFault { addr: at, access, cause: Cause::Protection });
            }
        }
        Ok(usize::try_from(addr.checked_sub(self.base).unwrap()).unwrap())
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let start = self.check(addr, out.len(), Access::Read)?;
        out.copy_from_slice(&self.bytes[start..start.checked_add(out.len()).unwrap()]);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let start = self.check(addr, out.len(), Access::Execute)?;
        out.copy_from_slice(&self.bytes[start..start.checked_add(out.len()).unwrap()]);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let start = self.check(addr, data.len(), Access::Write)?;
        self.bytes[start..start.checked_add(data.len()).unwrap()].copy_from_slice(data);
        Ok(())
    }
}

/// 決まった種からの乱数。
pub(super) struct Rng(u64);

impl Rng {
    pub(super) const fn new(seed: u64) -> Rng {
        Rng(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.next().checked_rem(n).unwrap()
    }

    fn byte(&mut self) -> u8 {
        self.next().to_le_bytes()[0]
    }

    pub(super) fn word(&mut self) -> u32 {
        u32::try_from(self.next() >> 32).unwrap()
    }

    /// データの領域を指すことの多い値。
    fn value(&mut self) -> u32 {
        match self.below(4) {
            0 => self.word(),
            1 => u32::try_from(self.below(32)).unwrap(),
            _ => DATA.checked_add(u32::try_from(self.below(u64::from(END.checked_sub(DATA).unwrap()))).unwrap()).unwrap(),
        }
    }
}

/// 一つの命令だけを読ませるメモリ。
struct One<'a>(&'a [u8], u32);

impl Bus for One<'_> {
    fn load(&mut self, addr: u32, _: &mut [u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Read, cause: Cause::NotPresent })
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let fault = MemFault { addr, access: Access::Execute, cause: Cause::NotPresent };
        let start = usize::try_from(addr.checked_sub(self.1).ok_or(fault)?).unwrap();
        let part = self.0.get(start..start.checked_add(out.len()).ok_or(fault)?).ok_or(fault)?;
        out.copy_from_slice(part);
        Ok(())
    }

    fn store(&mut self, addr: u32, _: &[u8]) -> Result<(), MemFault> {
        Err(MemFault { addr, access: Access::Write, cause: Cause::NotPresent })
    }
}

/// `at` に置く、持ち上げる命令一つ (分岐なら `true` も返す)。分岐は `last` のときだけ選ぶ。
fn instruction(rng: &mut Rng, at: u32, last: bool) -> (Vec<u8>, bool) {
    loop {
        let mut bytes = Vec::new();
        for _ in 0..rng.below(3) {
            bytes.push([0x66, 0x64, 0x65, 0x2E, 0x3E][usize::try_from(rng.below(5)).unwrap()]);
        }
        if rng.below(5) == 0 {
            bytes.push(0x0F);
        }
        for _ in 0..12 {
            bytes.push(rng.byte());
        }
        let Ok(inst) = decode(&bytes, at) else { continue };
        bytes.truncate(usize::from(inst.len));
        // 持ち上げる命令かを、その命令だけを読めるメモリでの持ち上げそのもので決める。
        if lift(&mut One(&bytes, at), at, None).steps.len() == 1 && (last || !branches(inst.op)) {
            return (bytes, branches(inst.op));
        }
    }
}

/// 一つの場合: メモリと入口の状態。
pub(super) struct Case {
    pub(super) ram: Ram,
    pub(super) cpu: Cpu,
}

/// 種 `seed` から、持ち上げる命令が最大 `count` 個 (最後は分岐のこともある) の場合を作る。
pub(super) fn case(seed: u64, count: usize) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = Ram::new();
    // 命令の列の後は HLT (利用者のコードには許されない命令。持ち上げない) で埋める。
    ram.bytes[..usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap()].fill(0xF4);
    let mut at = 0usize;
    for index in 1..=count {
        let addr = CODE.checked_add(u32::try_from(at).unwrap()).unwrap();
        let (bytes, branch) = instruction(&mut rng, addr, index == count);
        let end = at.checked_add(bytes.len()).unwrap();
        ram.bytes[at..end].copy_from_slice(&bytes);
        at = end;
        if branch {
            break;
        }
    }
    let mut cpu = Cpu::new(CODE);
    for reg in Reg::ALL {
        cpu.set_reg(reg, rng.value());
    }
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x2000 | (rng.word() & 0x0FFC)).unwrap());
    cpu.fs_base = rng.value();
    cpu.gs_base = rng.value();
    let df = if rng.below(4) == 0 { Flags::DF } else { 0 };
    cpu.flags = Flags::from_bits((rng.word() & Flags::STATUS) | df | Flags::IF);
    for byte in &mut ram.bytes[usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap()..] {
        *byte = rng.byte();
    }
    Case { ram, cpu }
}

/// 書き込みの範囲を覚える Ram。
struct Watched<'a> {
    ram: &'a mut Ram,
    /// `start..end` に重なる書き込みがあったか。
    code: (u32, u32),
    wrote: bool,
}

impl Bus for Watched<'_> {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.load(addr, out)
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.ram.fetch(addr, out)
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.ram.store(addr, data)?;
        let last = u64::from(addr).wrapping_add(u64::try_from(data.len()).unwrap());
        self.wrote |= u64::from(addr) < u64::from(self.code.1) && u64::from(self.code.0) < last;
        Ok(())
    }
}

/// 参照実行器で `steps` 個の命令を実行する (作用の失敗で止まる)。命令が `code` の範囲を書いたら、
/// その命令の後で止まる (ブロックの残りは古い命令から作ったもの)。
pub(super) fn reference(cpu: &Cpu, ram: &mut Ram, steps: usize, code: (u32, u32)) -> Result<Ran, String> {
    let mut cpu = *cpu;
    let mut bus = Watched { ram, code, wrote: false };
    for done in 0..steps {
        match step(&mut cpu, &mut bus) {
            Ok(_) if bus.wrote => return Ok(Ran { steps: done.wrapping_add(1), cpu, fault: None, rewritten: true }),
            Ok(_) => {}
            Err(Exit::Fault(fault)) => return Ok(Ran { steps: done, cpu, fault: Some(fault), rewritten: false }),
            Err(other) => return Err(format!("{done} 個目の命令で参照実行器が止まった: {other:?}")),
        }
    }
    Ok(Ran { steps, cpu, fault: None, rewritten: false })
}

/// ブロックを実行して、参照実行器と比べる。
pub(super) fn compare(block: &Block, case: &Case) -> Result<(), String> {
    let mut expected_ram = case.ram.clone();
    let expected = reference(&case.cpu, &mut expected_ram, block.steps.len(), (block.start, block.end))?;
    let mut got_ram = case.ram.clone();
    let got = eval(block, &case.cpu, &mut got_ram).map_err(|refused| format!("{refused:?}"))?;
    if expected != got || expected_ram != got_ram {
        return Err(format!("参照 {expected:?}、ブロック {got:?}、メモリの一致 {}", expected_ram == got_ram));
    }
    Ok(())
}

/// z3 に問いを渡し、答えを行ごとに返す。
pub(super) fn z3(queries: &[String]) -> Vec<String> {
    let mut child = Command::new("z3")
        .arg("-in")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("z3 が要る (apt-get install z3)");
    {
        let mut stdin = child.stdin.take().unwrap();
        for query in queries {
            stdin.write_all(query.as_bytes()).unwrap();
            stdin.write_all(b"(reset)\n").unwrap();
        }
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "z3 が失敗した: {}", String::from_utf8_lossy(&output.stdout));
    let answers: Vec<String> = String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect();
    assert!(answers.iter().all(|answer| answer == "sat" || answer == "unsat"), "z3 が問いを読めない: {answers:?}");
    answers
}

/// スタックの枠を読み書きする命令の列 (同じ番地の読み出しと、重なる・重ならない書き込みが多い)。
/// EBP と EBX はデータの領域の同じ所か近くを指す。
pub(super) fn stack_case(seed: u64) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = Ram::new();
    ram.bytes[..usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap()].fill(0xF4);
    let mut code = Vec::new();
    for _ in 0..(4u64.wrapping_add(rng.below(20))) {
        // EAX・ECX・EDX・ESI・EDI のどれか (基底のレジスタは書かないことが多い)。
        let choices = if rng.below(8) == 0 { 6 } else { 5 };
        let reg = [0u8, 1, 2, 6, 7, 3][usize::try_from(rng.below(choices)).unwrap()];
        let (base, disp) = (if rng.below(8) == 0 { 3u8 } else { 5u8 }, [0u8, 1, 2, 4, 8, 0xFC][usize::try_from(rng.below(6)).unwrap()]);
        let modrm = 0x40 | (reg << 3) | base;
        let inst: Vec<u8> = match rng.below(10) {
            0..=3 => vec![0x8B, modrm, disp],
            4 => vec![0x89, modrm, disp],
            5 | 6 => vec![0x03, modrm, disp],
            7 => vec![0x01, modrm, disp],
            8 => vec![0x0F, 0xB6, modrm, disp],
            _ => vec![0x88, modrm, disp],
        };
        code.extend(inst);
    }
    ram.bytes[..code.len()].copy_from_slice(&code);
    let mut cpu = Cpu::new(CODE);
    for reg in Reg::ALL {
        cpu.set_reg(reg, rng.word());
    }
    let frame = DATA.checked_add(0x100).unwrap();
    cpu.set_reg(Reg::Ebp, frame);
    cpu.set_reg(Reg::Ebx, frame.checked_add(u32::try_from(rng.below(3)).unwrap().checked_mul(4).unwrap()).unwrap());
    cpu.set_reg(Reg::Esp, DATA.checked_add(0x2000).unwrap());
    cpu.flags = Flags::from_bits((rng.word() & Flags::STATUS) | Flags::IF);
    for byte in &mut ram.bytes[usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap()..] {
        *byte = rng.byte();
    }
    Case { ram, cpu }
}
