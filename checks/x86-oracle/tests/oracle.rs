//! 参照実行器と実 CPU の差分試験。
//!
//! 乱数で作った命令を、同じバイト列・同じレジスタ・同じフラグ・同じメモリで両方に実行させ、
//! 命令の後のレジスタ、フラグ (仕様が定めていないビットを除く)、メモリを比べる。
#![cfg(all(target_arch = "x86_64", target_os = "linux"))]

use proptest::prelude::*;
use sake_cpu::exec::{Bus, Cause, Exit, MemFault, step};
use sake_cpu::inst::Trap;
use sake_cpu::{Cpu, Flags, Reg};
use x86_oracle::{Native, PAGE, State};

#[path = "oracle/x64.rs"]
mod x64;
#[path = "oracle/x87.rs"]
mod x87;
#[path = "oracle/sse.rs"]
mod sse;
#[path = "oracle/mmx.rs"]
mod mmx;
#[path = "oracle/ieee.rs"]
mod ieee;

/// 命令を置く、ゲストから見たアドレス。
const CODE: u32 = 0x1000;
/// 比べるフラグ。
const COMPARED: u32 = Flags::STATUS | Flags::DF;

/// 決定的な乱数列 (差分試験の共通の [`sake_harness::Rng`] に、命令を作るための値の選び方を足す)。
struct Rng(sake_harness::Rng);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0.next()
    }

    fn below(&mut self, n: u32) -> u32 {
        u32::try_from(self.0.below(u64::from(n))).unwrap()
    }

    /// `n` より小さいバイト。
    fn small(&mut self, n: u8) -> u8 {
        u8::try_from(self.below(u32::from(n))).unwrap()
    }

    /// `items` の一つ。
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[usize::try_from(self.below(u32::try_from(items.len()).unwrap())).unwrap()]
    }

    /// 32 ビットの値 (乱数の下位 32 ビット)。
    fn word(&mut self) -> u32 {
        u32::try_from(self.next() & u64::from(u32::MAX)).unwrap()
    }

    fn byte(&mut self) -> u8 {
        self.0.byte()
    }

    fn chance(&mut self) -> bool {
        self.0.chance()
    }

    /// 境界の値に寄せた 32 ビットの値。
    fn value(&mut self) -> u32 {
        const EDGES: [u32; 14] = [
            0, 1, 2, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFE,
            0xFFFF_FFFF,
        ];
        match self.below(4) {
            0 => self.pick(&EDGES),
            1 => self.word() & 0xFF,
            _ => self.word(),
        }
    }

    /// ESP 以外のレジスタの番号。
    fn reg(&mut self) -> u8 {
        self.pick(&[0, 1, 2, 3, 5, 6, 7])
    }
}

/// 作った命令と、その実行に要る条件。
struct Case {
    bytes: Vec<u8>,
    /// EBX が `scratch` の中央を指す必要があるか (メモリのオペランド、XLAT)。
    ebx_points: bool,
    /// ESI・EDI が `scratch` の中を指す必要があるか (文字列命令)。
    string: bool,
    /// 割り算 (`F6`/`F7` の /6・/7)。
    divide: Option<(bool, u8)>,
    /// EDX:EAX を `[ebx + 変位]` の 8 バイトと同じにするなら、その変位 (CMPXCHG8B の等しい場合)。
    equal_pair: Option<i8>,
}

/// ModRM を作る。メモリの形は `[ebx + disp8]` だけを使う。返す真偽はメモリの形かどうか。
fn modrm(rng: &mut Rng, reg: u8, allow_memory: bool, bytes: &mut Vec<u8>) -> (bool, u8) {
    if allow_memory && rng.below(3) == 0 {
        bytes.push(0x40 | (reg << 3) | 3);
        bytes.push((rng.below(96).cast_signed() - 48) as u8);
        (true, 3)
    } else {
        let rm = rng.reg();
        bytes.push(0xC0 | (reg << 3) | rm);
        (false, rm)
    }
}

fn imm(rng: &mut Rng, narrow: bool, wide: bool, bytes: &mut Vec<u8>) {
    let value = rng.value();
    let len = if !wide {
        1
    } else if narrow {
        2
    } else {
        4
    };
    bytes.extend_from_slice(&value.to_le_bytes()[..len]);
}

fn generate(seed: u64) -> Case {
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let mut bytes = Vec::new();
    let narrow = rng.below(4) == 0;
    if narrow {
        bytes.push(0x66);
    }
    let wide = rng.chance();
    let w = u8::from(wide);
    let mut case = Case { bytes: Vec::new(), ebx_points: false, string: false, divide: None, equal_pair: None };
    let reg = rng.reg();
    match rng.below(30) {
        0 | 1 => {
            // 二項演算: r/m と r の 4 つの形。
            bytes.push((rng.small(8)) << 3 | (rng.small(2)) << 1 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        2 => {
            // 二項演算: 累算器と即値。
            bytes.push((rng.small(8)) << 3 | 4 | w);
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        3 | 4 => {
            // 二項演算: r/m と即値 (0x80・0x81・0x83)。
            let short = wide && rng.chance();
            bytes.push(if short { 0x83 } else { 0x80 | w });
            let digit = rng.small(8);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
            imm(&mut rng, narrow, wide && !short, &mut bytes);
        }
        5 => {
            bytes.push(0x84 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        6 => {
            bytes.push(0xF6 | w);
            let digit = rng.small(2);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        7 => {
            bytes.push(0x88 | (rng.small(2)) << 1 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        8 => {
            bytes.push(0xC6 | w);
            case.ebx_points = modrm(&mut rng, 0, true, &mut bytes).0;
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        9 => {
            // MOVZX・MOVSX。
            bytes.extend_from_slice(&[0x0F, rng.pick(&[0xB6, 0xB7, 0xBE, 0xBF])]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        10 => {
            // LEA: `[base + index * scale + disp32]`。
            let (base, index) = (rng.reg(), rng.reg());
            bytes.extend_from_slice(&[0x8D, 0x80 | (reg << 3) | 4, (rng.small(4)) << 6 | index << 3 | base]);
            bytes.extend_from_slice(&rng.value().to_le_bytes());
        }
        11 => {
            bytes.push(0x86 | w);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        12 => {
            // INC・DEC・NOT・NEG。
            let (opcode, digit) = rng.pick(&[(0xFE, 0), (0xFE, 1), (0xF6, 2), (0xF6, 3)]);
            bytes.push(opcode | w);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
        }
        13 | 14 => {
            // 累算器の掛け算・割り算。
            let digit = 4 + rng.small(4);
            bytes.push(0xF6 | w);
            let (memory, rm) = modrm(&mut rng, digit, true, &mut bytes);
            case.ebx_points = memory;
            if digit >= 6 {
                case.divide = Some((digit == 7, if memory { 0xFF } else { rm }));
            }
        }
        15 => {
            // IMUL の 2 オペランド・3 オペランドの形。
            match rng.below(3) {
                0 => {
                    bytes.extend_from_slice(&[0x0F, 0xAF]);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                }
                1 => {
                    bytes.push(0x69);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                    imm(&mut rng, narrow, true, &mut bytes);
                }
                _ => {
                    bytes.push(0x6B);
                    case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
                    bytes.push(rng.byte());
                }
            }
        }
        16..=18 => {
            // シフト・回転。
            let form = rng.below(3);
            bytes.push([0xC0, 0xD0, 0xD2][form as usize] | w);
            let digit = rng.small(8);
            case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
            if form == 0 {
                bytes.push(if rng.chance() { rng.small(34) } else { rng.byte() });
            }
        }
        19 => {
            // SHLD・SHRD。16 ビットで回数が 16 を超えると結果が定まらないので作らない。
            let by_cl = rng.chance();
            bytes.extend_from_slice(&[0x0F, if rng.chance() { 0xA4 } else { 0xAC } | u8::from(by_cl)]);
            case.ebx_points = modrm(&mut rng, reg, !by_cl, &mut bytes).0;
            if !by_cl {
                bytes.push(if narrow { rng.small(17) } else { rng.byte() });
            } else if narrow {
                // 回数が CL から来る形は 32 ビットだけにする。
                bytes.remove(0);
            }
        }
        20 => {
            // ビット検査。メモリが相手のときは、隣の語へ出ない即値の番号だけを使う。
            if rng.chance() {
                bytes.extend_from_slice(&[0x0F, rng.pick(&[0xA3, 0xAB, 0xB3, 0xBB])]);
                modrm(&mut rng, reg, false, &mut bytes);
            } else {
                bytes.extend_from_slice(&[0x0F, 0xBA]);
                let digit = 4 + rng.small(4);
                case.ebx_points = modrm(&mut rng, digit, true, &mut bytes).0;
                bytes.push(rng.byte());
            }
        }
        21 => {
            bytes.extend_from_slice(&[0x0F, 0xBC | u8::from(rng.chance())]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        22 => {
            // BSWAP は 32 ビットだけ。
            bytes.clear();
            bytes.extend_from_slice(&[0x0F, 0xC8 | rng.reg()]);
        }
        23 if rng.below(3) == 0 => {
            // CMPXCHG8B (メモリの形だけ)。LOCK の有無を混ぜる。
            if rng.chance() {
                bytes.insert(0, 0xF0);
            }
            let at = (rng.below(96).cast_signed() - 48) as i8;
            bytes.extend_from_slice(&[0x0F, 0xC7, 0x4B, at.cast_unsigned()]);
            case.ebx_points = true;
            case.equal_pair = rng.chance().then_some(at);
        }
        23 => {
            // XADD・CMPXCHG。
            bytes.extend_from_slice(&[0x0F, if rng.chance() { 0xC0 } else { 0xB0 } | w]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        24 => {
            bytes.extend_from_slice(&[0x0F, 0x90 | rng.small(16)]);
            case.ebx_points = modrm(&mut rng, 0, true, &mut bytes).0;
        }
        25 => {
            bytes.extend_from_slice(&[0x0F, 0x40 | rng.small(16)]);
            case.ebx_points = modrm(&mut rng, reg, true, &mut bytes).0;
        }
        26 => {
            // オペランドを持たない命令。
            let opcode = rng.pick(&[0x98, 0x99, 0x9E, 0x9F, 0xF5, 0xF8, 0xF9, 0xFC, 0xFD, 0x90, 0xD7]);
            bytes.push(opcode);
            case.ebx_points = opcode == 0xD7;
        }
        27 => {
            bytes.push(0x90 | rng.reg());
        }
        28 => {
            bytes.push(0xB0 | u8::from(wide) << 3 | if wide { rng.reg() } else { rng.small(8) });
            imm(&mut rng, narrow, wide, &mut bytes);
        }
        _ => {
            // 文字列命令。繰り返しの接頭辞は 66 より前に置く。
            let opcode = rng.pick(&[0xA4, 0xA6, 0xAA, 0xAC, 0xAE]) | w;
            match rng.below(3) {
                0 => {}
                1 => bytes.insert(0, 0xF3),
                _ => bytes.insert(0, 0xF2),
            }
            bytes.push(opcode);
            case.string = true;
        }
    }
    case.bytes = bytes;
    case
}

/// 参照実行器から見たメモリ: 命令と、実 CPU と同じアドレスに置いた一ページ。
struct Model {
    code: Vec<u8>,
    scratch: Vec<u8>,
    scratch_at: u32,
}

impl Model {
    fn slice(&mut self, addr: u32, len: usize) -> Option<&mut [u8]> {
        let (base, bytes) = if addr >= self.scratch_at { (self.scratch_at, &mut self.scratch) } else { (CODE, &mut self.code) };
        let start = usize::try_from(addr.checked_sub(base)?).ok()?;
        bytes.get_mut(start..start.checked_add(len)?)
    }
}

impl Bus for Model {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let fault = MemFault { addr, access: sake_cpu::exec::Access::Read, cause: Cause::NotPresent };
        out.copy_from_slice(self.slice(addr, out.len()).ok_or(fault)?);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let fault = MemFault { addr, access: sake_cpu::exec::Access::Execute, cause: Cause::NotPresent };
        out.copy_from_slice(self.slice(addr, out.len()).ok_or(fault)?);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let fault = MemFault { addr, access: sake_cpu::exec::Access::Write, cause: Cause::NotPresent };
        self.slice(addr, data.len()).ok_or(fault)?.copy_from_slice(data);
        Ok(())
    }
}

/// 割り算が例外になるかを、実行器とは別の書き方で求める。
fn divide_faults(signed: bool, bits: u32, low: u32, high: u32, divisor: u32) -> bool {
    let mask = if bits == 32 { u64::from(u32::MAX) } else { (1u64 << bits) - 1 };
    let dividend = ((u64::from(high) & mask) << bits) | (u64::from(low) & mask);
    let divisor = u64::from(divisor) & mask;
    if divisor == 0 {
        return true;
    }
    if !signed {
        return dividend / divisor > mask;
    }
    let extend = |value: u64, bits: u32| (value << (64 - bits)).cast_signed() >> (64 - bits);
    let dividend = if bits == 32 { dividend.cast_signed() } else { extend(dividend, bits * 2) };
    let quotient = i128::from(dividend) / i128::from(extend(divisor, bits));
    quotient < -(1i128 << (bits - 1)) || quotient >= (1i128 << (bits - 1))
}

/// x87・SSE の差分試験で、状態の像を置く所 (EBX からの距離)。
const IMAGE: i32 = -0x700;

/// x87・SSE の差分試験の汎用レジスタと状態のフラグ: EBX は scratch のページの中央 `ebx`、他は無作為。
/// SIMD の試験のレジスタ: EBX は scratch のページの中央 (オペランドは EBX ± 128)、EDI は MASKMOVQ・MASKMOVDQU の書く
/// scratch の後ろ寄り。返すのは (レジスタ, EFLAGS, scratch の番地)。
fn simd_regs(rng: &mut Rng, native: &Native) -> ([u32; 8], u32, u32) {
    let scratch_at = native.scratch_addr();
    let (mut regs, flags) = state_regs(rng, scratch_at + (PAGE as u32) / 2);
    regs[7] = scratch_at + 3072 + rng.below(512);
    (regs, flags, scratch_at)
}

fn state_regs(rng: &mut Rng, ebx: u32) -> ([u32; 8], u32) {
    let mut regs = [0u32; 8];
    for reg in &mut regs {
        *reg = rng.value();
    }
    regs[3] = ebx;
    (regs, rng.word() & Flags::STATUS)
}

/// 実 CPU で走らせる命令の列: EBX + IMAGE の像を読み込む命令 `load`、命令 `bytes`、像を EBX + IMAGE へ
/// 書き出す命令 `save` (どちらも ModRM の後に 32 ビットの距離を置く)。
fn around_image(load: &[u8], bytes: &[u8], save: &[u8]) -> Vec<u8> {
    let mut program = load.to_vec();
    program.extend_from_slice(&IMAGE.to_le_bytes());
    program.extend_from_slice(bytes);
    program.extend_from_slice(save);
    program.extend_from_slice(&IMAGE.to_le_bytes());
    program
}

/// SSE・MMX の命令の r/m: 半分はメモリ `[ebx + disp8]` (半分は 16 の倍数)、半分はレジスタ (reg の欄も無作為)。
fn simd_operand(rng: &mut Rng, bytes: &mut Vec<u8>) {
    let reg = rng.below(8) as u8;
    if rng.chance() {
        bytes.push(0x43 | (reg << 3));
        let disp = if rng.chance() { (rng.below(16).cast_signed() - 8) * 16 } else { rng.below(240).cast_signed() - 120 };
        bytes.push(disp as u8);
    } else {
        bytes.push(0xC0 | (reg << 3) | rng.below(8) as u8);
    }
}

/// 試験を動かす CPU が Intel のものか (CPUID の葉 0 の作り手の名前が GenuineIntel)。
fn intel() -> bool {
    // CPUID は x86-64 の全ての CPU にある (標準は __cpuid を安全な関数にした)。
    let leaf = std::arch::x86_64::__cpuid(0);
    [leaf.ebx, leaf.edx, leaf.ecx] == [u32::from_le_bytes(*b"Genu"), u32::from_le_bytes(*b"ineI"), u32::from_le_bytes(*b"ntel")]
}

/// SSE・MMX の差分試験の命令の後の汎用レジスタ (ESP を除く)・状態のフラグ・メモリ (状態の像 `image_at` からの像の欄を
/// 除く。実 CPU の側の `scratch`) を比べる。
fn compare_rest(cpu: &Cpu, model: &Model, state: &State, scratch: &[u8], memory: &[u8], image_at: usize, what: &str) -> Result<(), String> {
    use sake_cpu::context::FX_BYTES;
    for (reg, expected) in Reg::ALL.into_iter().zip(state.regs) {
        if reg != Reg::Esp && cpu.reg(reg) != expected {
            return Err(format!("{reg:?} 参照 {:#x}、実 CPU {expected:#x} {what}", cpu.reg(reg)));
        }
    }
    if cpu.flags.bits() & Flags::STATUS != state.flags as u32 & Flags::STATUS {
        return Err(format!("フラグ 参照 {:#x}、実 CPU {:#x} {what}", cpu.flags.bits() & Flags::STATUS, state.flags as u32 & Flags::STATUS));
    }
    let mut expected_memory = scratch.to_vec();
    expected_memory[image_at..image_at + FX_BYTES].copy_from_slice(&memory[image_at..image_at + FX_BYTES]);
    if model.scratch != expected_memory {
        let at = model.scratch.iter().zip(&expected_memory).position(|(a, b)| a != b).unwrap_or(0);
        return Err(format!("メモリ +{at:#x} 参照 {:02x?}、実 CPU {:02x?} {what}", &model.scratch[at..(at + 16).min(PAGE)], &expected_memory[at..(at + 16).min(PAGE)]));
    }
    Ok(())
}

/// 種 0 から `cases` 未満の全てで `check` を走らせ、違いが無いことを確かめる (違いは先頭の 16 件を見せる)。
fn all(check: fn(u64, &mut Native, bool) -> Result<(), String>, cases: u64, unmask: bool) {
    let mut native = Native::new();
    let mut failures = Vec::new();
    for seed in 0..cases {
        if let Err(failure) = check(seed, &mut native, unmask) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{} 件違う\n{}", failures.len(), failures.iter().take(16).cloned().collect::<Vec<_>>().join("\n"));
}

/// 実 CPU で、EBX + IMAGE の像を FXRSTOR で入れてから命令 `bytes` を一度実行し、FXSAVE で像を書き戻す (scratch のページは
/// `memory` から始める)。#MF・#XM (SIGFPE) なら命令を飛ばして FXSAVE (待たない命令) から続け、`true`。
///
/// # Safety
///
/// [`Native::run_catching`] と同じ: 命令は SSE か MMX の命令一つで、メモリのオペランドは EBX ± 128 か EDI (scratch のページの中)
/// だけ、揃っていない番地 (#GP) の命令でなく、分岐しない。
unsafe fn run_between_fx(native: &mut Native, memory: &[u8], bytes: &[u8], regs: [u32; 8], flags: u32) -> (bool, State) {
    let program = around_image(&[0x0F, 0xAE, 0x8B], bytes, &[0x0F, 0xAE, 0x83]);
    native.scratch().copy_from_slice(memory);
    let mut state = State { regs, flags: u64::from(flags | 2) };
    // SAFETY: 呼び出し側の約束どおり。FXRSTOR は 7 バイトで、命令の後の FXSAVE から続ける。
    let trapped = unsafe { native.run_catching(&program, 7 + bytes.len(), &mut state) };
    (trapped, state)
}

/// 試験の仕組みが使うレジスタに触れない命令か: 命令の後の FXSAVE は EBX を使うので、EBX を書く命令 (`written`) は除き、
/// ESP は実 CPU の側では試験の仕組みのスタックを指すので、読み書きする命令 (`shown` に ESP が現れる) も除く。
fn keeps_harness_registers(written: Option<Reg>, shown: &str) -> bool {
    !matches!(written, Some(Reg::Ebx | Reg::Esp)) && !shown.contains("Esp")
}

/// 小さな値に寄せた、無作為な scratch のページ。
fn scratch_memory(rng: &mut Rng) -> Vec<u8> {
    let mut memory = vec![0u8; PAGE];
    for byte in &mut memory {
        *byte = if rng.below(4) == 0 { rng.byte() } else { rng.small(3) };
    }
    memory
}

/// 命令 `bytes` を CODE に置き、レジスタとフラグを入れた参照実行器と、そのメモリ。
fn reference(bytes: &[u8], regs: [u32; 8], flags: u32, memory: &[u8], scratch_at: u32) -> (Cpu, Model) {
    let mut cpu = Cpu::new(CODE);
    for (reg, value) in Reg::ALL.into_iter().zip(regs) {
        cpu.set_reg(reg, value);
    }
    cpu.flags = Flags::from_bits(flags);
    let mut code = bytes.to_vec();
    code.resize(bytes.len() + 16, 0x90);
    (cpu, Model { code, scratch: memory.to_vec(), scratch_at })
}

fn check(seed: u64, native: &mut Native) -> Result<(), TestCaseError> {
    let case = generate(seed);
    let mut rng = Rng(sake_harness::Rng::new(seed ^ 0xA5A5_5A5A_0F0F_F0F0));
    let scratch_at = native.scratch_addr();
    let mut regs = [0u32; 8];
    for reg in &mut regs {
        *reg = rng.value();
    }
    let mut flags = rng.word() & Flags::STATUS;
    if case.ebx_points {
        regs[3] = scratch_at + (PAGE as u32) / 2;
    }
    if case.string {
        regs[6] = scratch_at + 1024 + rng.below(1024);
        regs[7] = scratch_at + 1024 + rng.below(1024);
        regs[1] = rng.below(9);
        if rng.chance() {
            flags |= Flags::DF;
        }
    }
    let memory = scratch_memory(&mut rng);
    if let Some(at) = case.equal_pair {
        let at = (PAGE / 2).wrapping_add_signed(isize::from(at));
        regs[0] = u32::from_le_bytes([memory[at], memory[at + 1], memory[at + 2], memory[at + 3]]);
        regs[2] = u32::from_le_bytes([memory[at + 4], memory[at + 5], memory[at + 6], memory[at + 7]]);
    }

    // 参照実行器。
    let (mut cpu, mut model) = reference(&case.bytes, regs, flags, &memory, scratch_at);
    let end = CODE + case.bytes.len() as u32;
    let mut undefined = 0;
    let mut steps = 0;
    let trapped = loop {
        match step(&mut cpu, &mut model) {
            Ok(stepped) => undefined |= stepped.undefined,
            Err(Exit::Trap(Trap::DivideError(_))) => break true,
            Err(other) => return Err(TestCaseError::fail(format!("{:02x?}: {other:?}", case.bytes))),
        }
        steps += 1;
        prop_assert!(steps <= 16, "{:02x?}: 終わらない", case.bytes);
        if cpu.eip != CODE {
            break false;
        }
    };
    prop_assert!(trapped || cpu.eip == end, "{:02x?}: 長さが違う (EIP = {:#x})", case.bytes, cpu.eip);

    if let Some((signed, rm)) = case.divide {
        let narrow = case.bytes[0] == 0x66;
        let bits = if case.bytes[usize::from(narrow)] & 1 == 0 { 8 } else if narrow { 16 } else { 32 };
        let divisor = if rm == 0xFF {
            // メモリの形は `[ebx + disp8]` で、変位は命令の最後のバイトにある。
            let at = (PAGE / 2).wrapping_add_signed(isize::from(case.bytes[case.bytes.len() - 1].cast_signed()));
            u32::from_le_bytes([memory[at], memory[at + 1], memory[at + 2], memory[at + 3]])
        } else if bits == 8 && rm >= 4 {
            regs[usize::from(rm - 4)] >> 8
        } else {
            regs[usize::from(rm)]
        };
        let (low, high) = if bits == 8 { (regs[0], regs[0] >> 8) } else { (regs[0], regs[2]) };
        let expected = divide_faults(signed, bits, low, high, divisor);
        prop_assert_eq!(trapped, expected, "{:02x?}: 割り算の例外", &case.bytes);
        if expected {
            return Ok(());
        }
    }
    prop_assert!(!trapped, "{:02x?}: 例外にならないはず", case.bytes);

    // 実 CPU。
    native.scratch().copy_from_slice(&memory);
    let mut state = State { regs, flags: u64::from(flags | 2) };
    // SAFETY: 参照実行器が同じレジスタ・フラグ・メモリで、命令のページと scratch のページ
    // だけを置いたメモリ (Model) の上で命令を実行し、例外無しに命令列の終わりへ進んだ (上で
    // trapped と EIP を確かめた)。命令は scratch のページの外に触れず、分岐も例外も起こさない。
    unsafe { native.run(&case.bytes, &mut state) };

    for (reg, expected) in Reg::ALL.into_iter().zip(state.regs) {
        if reg != Reg::Esp {
            prop_assert_eq!(cpu.reg(reg), expected, "{:02x?}: {:?} (入力 {:x?} フラグ {:#x})", &case.bytes, reg, regs, flags);
        }
    }
    let mask = COMPARED & !undefined;
    prop_assert_eq!(
        cpu.flags.bits() & mask,
        state.flags as u32 & mask,
        "{:02x?}: フラグ (入力 {:x?} フラグ {:#x})",
        &case.bytes,
        regs,
        flags
    );
    prop_assert!(model.scratch == native.scratch(), "{:02x?}: メモリ (入力 {:x?})", case.bytes, regs);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200_000, ..ProptestConfig::default() })]

    #[test]
    fn the_reference_interpreter_matches_the_real_cpu(seed in any::<u64>()) {
        thread_local! {
            static NATIVE: std::cell::RefCell<Native> = std::cell::RefCell::new(Native::new());
        }
        NATIVE.with(|native| check(seed, &mut native.borrow_mut()))?;
    }
}
