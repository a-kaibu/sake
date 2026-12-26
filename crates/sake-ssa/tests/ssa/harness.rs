//! 試験の道具: メモリ、乱数、持ち上げる命令の列、参照実行器との比べ方、z3。

use sake_cpu::exec::BlockLimit;
use std::io::Write;
use std::process::{Command, Stdio};

use sake_cpu::decode::decode;
use sake_cpu::exec::{Exit, step};
use sake_cpu::{Cpu, Flags, Reg};
use sake_cpu::inst::Trap;
use sake_ssa::eval::{Fault, Ran, eval};
use sake_ssa::ir::Block;
use sake_ssa::lift::lift;
use sake_ssa::support::{Support, support};

pub(super) use sake_harness::{CODE, DATA, Ram, Rng};
use sake_harness::{Code, entry, instruction_bytes};

/// `at` に置く、持ち上げる命令一つ (分岐なら `true` も返す)。分岐は `last` のときだけ選ぶ。
fn instruction(rng: &mut Rng, at: u32, last: bool) -> (Vec<u8>, bool) {
    loop {
        let mut bytes = instruction_bytes(rng, &[0x66, 0x64, 0x65, 0x2E, 0x3E], 5);
        let Ok(inst) = decode(&bytes, at) else { continue };
        bytes.truncate(usize::from(inst.len));
        // 持ち上げる命令かを、その命令だけを読めるメモリでの持ち上げそのもので決める。
        let branch = support(inst.op) == Support::Branch;
        if lift(&mut Code { base: at, bytes: &bytes }, at, None, BlockLimit::MAX).steps.len() == 1 && (last || !branch) {
            return (bytes, branch);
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
    let mut ram = halting();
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
    let cpu = entry(&mut rng, false, false);
    ram.randomize_data(&mut rng);
    Case { ram, cpu }
}

/// 種 `seed` から、持ち上げる SSE の命令 (ときどき持ち上げない命令) を最大 `count` 個並べた場合: XMM・MXCSR・
/// メモリに特別な浮動小数点の値を置く ([`sake_harness::sse_entry`])。
pub(super) fn sse_case(seed: u64, count: usize) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = halting();
    let code = sake_harness::sse_program(&mut rng, count);
    let cpu = sake_harness::sse_entry(&mut rng, &mut ram, &code);
    Case { ram, cpu }
}

/// 種 `seed` から、持ち上げる x87 の命令 (ときどき持ち上げない命令と EFLAGS を変える命令) を最大 `count` 個並べた場合:
/// x87 の状態とメモリに特別な値を置く ([`sake_harness::x87_entry`])。
pub(super) fn x87_case(seed: u64, count: usize) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = halting();
    let code = sake_harness::x87_program(&mut rng, count);
    let cpu = sake_harness::x87_entry(&mut rng, &mut ram, &code);
    Case { ram, cpu }
}

/// 種 `seed` から、MMX の命令だけを `count` 個並べた場合 ([`sake_harness::mmx_run`]・[`sake_harness::mmx_entry`])。
pub(super) fn mmx_case(seed: u64, count: usize) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = halting();
    let code = sake_harness::mmx_run(&mut rng, count);
    let cpu = sake_harness::mmx_entry(&mut rng, &mut ram, &code);
    Case { ram, cpu }
}

/// 種 `seed` から、MMX と XMM の間の変換だけを `count` 個並べた場合 ([`sake_harness::mmx_conversion_program`])。
pub(super) fn conversion_case(seed: u64, count: usize) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = halting();
    let code = sake_harness::mmx_conversion_program(&mut rng, count);
    let cpu = sake_harness::mmx_conversion_entry(&mut rng, &mut ram, &code);
    Case { ram, cpu }
}

/// 命令の領域を HLT (利用者のコードには許されない命令。持ち上げない) で埋めたメモリ。
fn halting() -> Ram {
    let mut ram = Ram::new(false);
    ram.code_mut().fill(0xF4);
    ram
}

/// 種 `seed` のブロックの命令の数: 1 から `most` を順に回る。
pub(super) fn length(seed: u64, most: u64) -> usize {
    usize::try_from(seed.checked_rem(most).unwrap()).unwrap().wrapping_add(1)
}

/// 四回に一回は 1 から 4 個、他は最大の、ブロックの命令の数の上限。
pub(super) fn some_limit(rng: &mut Rng) -> BlockLimit {
    if rng.below(4) == 0 { BlockLimit::new(length(rng.next(), 4)).unwrap() } else { BlockLimit::MAX }
}

/// 命令 `op` の種類の名前。
pub(super) fn kind(op: &impl core::fmt::Debug) -> String {
    format!("{op:?}").chars().take_while(char::is_ascii_alphanumeric).collect()
}

/// 参照実行器で `steps` 個の命令を実行する (作用の失敗で止まる)。命令が `code` の範囲を書いたら、
/// その命令の後で止まる (ブロックの残りは古い命令から作ったもの)。
pub(super) fn reference(cpu: &Cpu, ram: &mut Ram, steps: usize, code: (u32, u32)) -> Result<Ran, String> {
    let mut cpu = *cpu;
    // `code` の範囲に重なる書き込みがあったか。
    let wrote = core::cell::Cell::new(false);
    let mut bus = sake_harness::Observed {
        bus: ram,
        seen: |seen, addr: u32, len: usize, done| {
            let last = u64::from(addr).wrapping_add(u64::try_from(len).unwrap());
            if seen == sake_harness::Seen::Store && done && u64::from(addr) < u64::from(code.1) && u64::from(code.0) < last {
                wrote.set(true);
            }
        },
    };
    for done in 0..steps {
        match step(&mut cpu, &mut bus) {
            Ok(_) if wrote.get() => return Ok(Ran { steps: done.wrapping_add(1), cpu, fault: None, rewritten: true }),
            Ok(_) => {}
            Err(Exit::Fault(fault)) => return Ok(Ran { steps: done, cpu, fault: Some(Fault::Memory(fault)), rewritten: false }),
            Err(Exit::Trap(trap @ (Trap::DivideError(_) | Trap::SimdError(_) | Trap::FloatError(_) | Trap::Protection))) => return Ok(Ran { steps: done, cpu, fault: Some(Fault::Trap(trap)), rewritten: false }),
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
    // 問いは互いに独立 (一つずつ `(reset)` する) なので、CPU の数に分けて別々の z3 に並べて解かせ、
    // 答えを問いの順に繋ぐ。
    let workers = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let size = queries.len().div_ceil(workers).max(1);
    let answers: Vec<String> = std::thread::scope(|scope| {
        let solving: Vec<_> = queries.chunks(size).map(|chunk| scope.spawn(|| z3_one(chunk))).collect();
        solving.into_iter().flat_map(|solver| solver.join().unwrap()).collect()
    });
    assert!(answers.iter().all(|answer| answer == "sat" || answer == "unsat"), "z3 が問いを読めない: {answers:?}");
    answers
}

/// 一つの z3 に `queries` を順に解かせた答え。
fn z3_one(queries: &[String]) -> Vec<String> {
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
    String::from_utf8(output.stdout).unwrap().lines().map(str::to_owned).collect()
}

/// スタックの枠を読み書きする命令の列 (同じ番地の読み出しと、重なる・重ならない書き込みが多い)。
/// EBP と EBX はデータの領域の同じ所か近くを指す。
pub(super) fn stack_case(seed: u64) -> Case {
    let mut rng = Rng::new(seed);
    let mut ram = halting();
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
    ram.randomize_data(&mut rng);
    Case { ram, cpu }
}
