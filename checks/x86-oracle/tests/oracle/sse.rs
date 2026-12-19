//! SSE・SSE2 の命令の差分試験: 参照実行器と実 CPU で同じ状態から一つの命令を実行し、命令の後の XMM0 から
//! XMM7・MXCSR・汎用レジスタ・EFLAGS・メモリを比べる。
//!
//! 実 CPU では、命令の前に FXRSTOR で XMM と MXCSR を入れ、命令の後に FXSAVE で取り出す。例外は全て隠す
//! (丸めの方向・FTZ・DAZ と例外のフラグは無作為)。揃っていない番地 (#GP) と MXCSR の予約のビット (#GP) は、
//! 参照実行器がそう答えた命令を実 CPU で動かさない。
//!
//! RCPPS・RCPSS・RSQRTPS・RSQRTSS の近似の値は CPU の作り手ごとに違う (Intel の SDM は相対誤差
//! 1.5 × 2^-12 以下だけを決める)。sake は Intel の CPU の値を使うので、Intel の CPU では同じ値を、他の CPU
//! では NaN・無限大・0 が同じで、二つの値の差が 3 × 2^-12 以下 (どちらも真の値から 1.5 × 2^-12 以下) で
//! あることを確かめる。表が誤差の範囲に入ることは sake-cpu の ieee::approx の試験が全ての入力で確かめる。

use sake_cpu::context::{FX_BYTES, fx_restore, fx_saved};
use sake_cpu::decode::{DecodeError, decode};
use sake_cpu::exec::{Exit, step};
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::sse::Sse as Op;
use sake_cpu::inst::{Op as Any, Trap};
use sake_cpu::sse::Sse;
use sake_cpu::{Flags, Reg};
use x86_oracle::{Native, PAGE, State};

use super::{CODE, IMAGE, Rng, around_image, reference, scratch_memory, state_regs};

/// 試験を動かす CPU が Intel のものか (CPUID の葉 0 の作り手の名前が GenuineIntel)。
fn intel() -> bool {
    // CPUID は x86-64 の全ての CPU にある (標準は __cpuid を安全な関数にした)。
    let leaf = std::arch::x86_64::__cpuid(0);
    [leaf.ebx, leaf.edx, leaf.ecx] == [u32::from_le_bytes(*b"Genu"), u32::from_le_bytes(*b"ineI"), u32::from_le_bytes(*b"ntel")]
}

/// 近似の命令 (RCP・RSQRT) か。
fn approximate(op: &Any) -> bool {
    matches!(op, Any::Sse(Op::Float { op: sake_cpu::inst::sse::Float::Rcp | sake_cpu::inst::sse::Float::Rsqrt, .. }))
}

/// 誤差の範囲で比べるか: 近似の命令 (RCP・RSQRT) を Intel でない CPU の上で比べるときだけ。Intel の CPU の上では、
/// 参照実行器の表が Intel の値と全てのビットで同じかを確かめる (exact-on-intel)。
fn loosely(op: &Any, intel: bool) -> bool {
    approximate(op) && !intel
}

/// 二つの単精度の近似の値が、作り手の違う CPU の近似として合うか: 同じビットか、どちらも有限で 0 でない同じ
/// 符号の値で、差が 3 × 2^-12 以下。
fn close_approximations(ours: u32, theirs: u32) -> bool {
    if ours == theirs {
        return true;
    }
    let (a, b) = (f64::from(f32::from_bits(ours)), f64::from(f32::from_bits(theirs)));
    a.is_finite() && b.is_finite() && a != 0.0 && b != 0.0 && a.is_sign_negative() == b.is_sign_negative() && (a - b).abs() <= 3.0 * 2f64.powi(-12) * b.abs()
}

/// XMM の値が実 CPU と合うか (近似の命令を Intel 以外の CPU で比べるときは欄ごとに誤差の範囲で)。
fn xmm_matches(ours: u128, theirs: u128, loose: bool) -> bool {
    if !loose {
        return ours == theirs;
    }
    (0..4).all(|lane| close_approximations((ours >> (lane * 32)) as u32, (theirs >> (lane * 32)) as u32))
}

/// 試す命令の数。
const CASES: u64 = 200_000;
/// MXCSR の位置。
const MXCSR_AT: usize = 24;
/// XMM0 の位置。
const XMM_AT: usize = 160;

/// 浮動小数点として境界に寄せた 32 ビット・64 ビットの値を混ぜた XMM の値。
fn xmm_value(rng: &mut Rng) -> u128 {
    let mut value = 0u128;
    let double = rng.chance();
    for lane in 0..(if double { 2 } else { 4 }) {
        let bits = if double { double_value(rng) } else { u64::from(single_value(rng)) };
        let width = if double { 64 } else { 32 };
        value |= u128::from(bits) << (lane * width);
    }
    if rng.below(8) == 0 {
        value = u128::from(rng.next()) | u128::from(rng.next()) << 64;
    }
    value
}

fn single_value(rng: &mut Rng) -> u32 {
    let sign = u32::from(rng.chance()) << 31;
    let mantissa = match rng.below(4) {
        0 => 0,
        1 => 0x7F_FFFF,
        2 => 0x40_0000 | (rng.next() as u32 & 0xFF),
        _ => rng.next() as u32 & 0x7F_FFFF,
    };
    let field = match rng.below(8) {
        0 => 0,
        1 => 0xFF,
        2 => 1,
        3 => 0xFE,
        4 => 127 + rng.below(32) - 16,
        _ => rng.below(256),
    };
    sign | field << 23 | mantissa
}

/// データの領域の 8 バイトの欄に置く値: 倍精度、単精度、または何も置かない。
fn scratch_value(rng: &mut Rng) -> Vec<u8> {
    if rng.chance() {
        return double_value(rng).to_le_bytes().to_vec();
    }
    if rng.chance() {
        return single_value(rng).to_le_bytes().to_vec();
    }
    Vec::new()
}

fn double_value(rng: &mut Rng) -> u64 {
    let sign = u64::from(rng.chance()) << 63;
    let mantissa = match rng.below(4) {
        0 => 0,
        1 => 0xF_FFFF_FFFF_FFFF,
        2 => 0x8_0000_0000_0000 | (rng.next() & 0xFF),
        _ => rng.next() & 0xF_FFFF_FFFF_FFFF,
    };
    let field = match rng.below(8) {
        0 => 0,
        1 => 0x7FF,
        2 => 1,
        3 => 0x7FE,
        4 => u64::from(1023 + rng.below(64) - 32),
        5 => u64::from(1023 + rng.below(32)),
        _ => u64::from(rng.below(0x800)),
    };
    sign | field << 52 | mantissa
}

/// 解読でき、参照実行器が扱う SSE・SSE2 の命令。メモリの形は `[ebx + disp8]` (半分は 16 の倍数)。
fn instruction(rng: &mut Rng) -> Vec<u8> {
    loop {
        let mut bytes = Vec::new();
        match rng.below(4) {
            0 => {}
            1 => bytes.push(0x66),
            2 => bytes.push(0xF3),
            _ => bytes.push(0xF2),
        }
        bytes.push(0x0F);
        bytes.push(rng.byte());
        let reg = rng.below(8) as u8;
        if rng.chance() {
            bytes.push(0x43 | (reg << 3));
            let disp = if rng.chance() { (rng.below(16).cast_signed() - 8) * 16 } else { rng.below(240).cast_signed() - 120 };
            bytes.push(disp as u8);
        } else {
            bytes.push(0xC0 | (reg << 3) | rng.below(8) as u8);
        }
        bytes.push(rng.byte());
        match decode(&bytes, CODE) {
            Ok(inst) => {
                if let Any::Sse(op) = inst.op {
                    // 試験の仕組みが使う FXSAVE・FXRSTOR は別に試す。
                    if matches!(op, Op::SaveAll(_) | Op::RestoreAll(_)) {
                        continue;
                    }
                    // 命令の後の FXSAVE は EBX を使うので、EBX と ESP を書く命令は除く。
                    let written = match op {
                        Op::MoveMask { dst, .. } | Op::ExtractWord { dst, .. } | Op::ConvertToInt { dst, .. } | Op::MoveFromXmm { dst: sake_cpu::inst::Place::Reg(dst), .. } => Some(dst.reg),
                        _ => None,
                    };
                    // ESP は実 CPU の側では試験の仕組みのスタックを指すので、読み書きする命令も除く。
                    if matches!(written, Some(Reg::Ebx | Reg::Esp)) || format!("{op:?}").contains("Esp") {
                        continue;
                    }
                    bytes.truncate(usize::from(inst.len));
                    return bytes;
                }
            }
            // SSE でない 2 バイトの命令 (分岐の rel32 など) は短すぎることがある。
            Err(DecodeError::Unsupported | DecodeError::Invalid | DecodeError::Short) => {}
            Err(other) => panic!("{bytes:02x?}: {other:?}"),
        }
    }
}

fn check(seed: u64, native: &mut Native, unmask: bool) -> Result<(), String> {
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let bytes = instruction(&mut rng);
    let scratch_at = native.scratch_addr();
    let ebx = scratch_at + (PAGE as u32) / 2;
    let (mut regs, flags) = state_regs(&mut rng, ebx);
    regs[7] = scratch_at + 3072 + rng.below(512);

    let mut sse = Sse::INIT;
    for i in 0..8 {
        sse.set_xmm(i, xmm_value(&mut rng));
    }
    // 例外は全て隠し (`unmask` なら隠すかは例外ごとに無作為)、フラグ・DAZ・丸め・FTZ は無作為。立てておく
    // 例外のフラグは何でもよい (SSE は待つ例外を持たない)。
    let masks = if unmask { (rng.next() as u32 & 0x3F) << 7 } else { 0x1F80 };
    let mxcsr = masks | (rng.next() as u32 & 0xE07F);
    sse.set_mxcsr(mxcsr).expect("予約のビットは立てない");

    let mut memory = scratch_memory(&mut rng);
    for at in (PAGE / 2 - 128..PAGE / 2 + 144).step_by(8) {
        let written = scratch_value(&mut rng);
        memory[at..at + written.len()].copy_from_slice(&written);
    }
    let image_at = (PAGE / 2).wrapping_add_signed(IMAGE as isize);
    let image = fx_saved(&Fpu::INIT, &sse);
    memory[image_at..image_at + FX_BYTES].copy_from_slice(&image);

    // 参照実行器。
    let (mut cpu, mut model) = reference(&bytes, regs, flags, &memory, scratch_at);
    let mut fpu = Fpu::INIT;
    fx_restore(&mut fpu, &mut cpu.sse, &image).expect("像は読める");
    cpu.fpu = fpu;
    let op = match decode(&bytes, CODE) {
        Ok(inst) => inst.op,
        Err(error) => return Err(format!("{bytes:02x?}: {error:?}")),
    };
    let trapped = match step(&mut cpu, &mut model) {
        Ok(_) => false,
        Err(Exit::Trap(Trap::SimdError(_))) => true,
        // 揃っていない番地と予約のビットは #GP: 実 CPU では動かさない。
        Err(Exit::Trap(Trap::Protection)) => return Ok(()),
        Err(exit) => return Err(format!("{bytes:02x?} {op:?}: {exit:?}")),
    };

    // 実 CPU: FXRSTOR [ebx + IMAGE]、命令、FXSAVE [ebx + IMAGE]。
    let program = around_image(&[0x0F, 0xAE, 0x8B], &bytes, &[0x0F, 0xAE, 0x83]);
    native.scratch().copy_from_slice(&memory);
    let mut state = State { regs, flags: u64::from(flags | 2) };
    // SAFETY: 命令は SSE・SSE2 の命令一つで、メモリのオペランドは EBX ± 128 か EDI (scratch のページの中) だけ。
    // 揃っていない番地と予約のビット (#GP) の命令は上で除いた。#XM は命令を飛ばして FXSAVE から続ける。分岐もしない。
    let native_trapped = unsafe { native.run_catching(&program, 7 + bytes.len(), &mut state) };
    if trapped != native_trapped {
        return Err(format!("#XM 参照 {trapped}、実 CPU {native_trapped} {bytes:02x?} {op:?} (MXCSR {mxcsr:#x})"));
    }

    let saved = native.scratch()[image_at..image_at + FX_BYTES].to_vec();
    let what = format!("{bytes:02x?} {op:?} (MXCSR {mxcsr:#x})");
    let got = fx_saved(&cpu.fpu, &cpu.sse);
    let theirs = u32::from_le_bytes(saved[MXCSR_AT..MXCSR_AT + 4].try_into().unwrap());
    if cpu.sse.mxcsr() != theirs {
        return Err(format!("MXCSR 参照 {:#x}、実 CPU {theirs:#x} {what}", cpu.sse.mxcsr()));
    }
    let loose = loosely(&op, intel());
    for i in 0..8 {
        let at = XMM_AT + i * 16;
        let (ours, theirs) = (u128::from_le_bytes(got[at..at + 16].try_into().unwrap()), u128::from_le_bytes(saved[at..at + 16].try_into().unwrap()));
        if !xmm_matches(ours, theirs, loose) {
            return Err(format!("XMM{i} 参照 {:#034x}、実 CPU {:#034x} 前 {:#034x} {what}", u128::from_le_bytes(got[at..at + 16].try_into().unwrap()), u128::from_le_bytes(saved[at..at + 16].try_into().unwrap()), sse.reg(i as u8)));
        }
    }
    for (reg, expected) in Reg::ALL.into_iter().zip(state.regs) {
        if reg != Reg::Esp && cpu.reg(reg) != expected {
            return Err(format!("{reg:?} 参照 {:#x}、実 CPU {expected:#x} {what}", cpu.reg(reg)));
        }
    }
    if cpu.flags.bits() & Flags::STATUS != state.flags as u32 & Flags::STATUS {
        return Err(format!("フラグ 参照 {:#x}、実 CPU {:#x} {what}", cpu.flags.bits() & Flags::STATUS, state.flags as u32 & Flags::STATUS));
    }
    let mut expected_memory = native.scratch().to_vec();
    expected_memory[image_at..image_at + FX_BYTES].copy_from_slice(&memory[image_at..image_at + FX_BYTES]);
    if model.scratch != expected_memory {
        let at = model.scratch.iter().zip(&expected_memory).position(|(a, b)| a != b).unwrap_or(0);
        return Err(format!("メモリ +{at:#x} 参照 {:02x?}、実 CPU {:02x?} {what}", &model.scratch[at..(at + 16).min(PAGE)], &expected_memory[at..(at + 16).min(PAGE)]));
    }
    Ok(())
}

fn all(unmask: bool) {
    let mut native = Native::new();
    let mut failures = Vec::new();
    for seed in 0..CASES {
        if let Err(failure) = check(seed, &mut native, unmask) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{} 件違う\n{}", failures.len(), failures.iter().take(16).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn sse_instructions_match_the_cpu() {
    all(false);
}

/// 隠していない例外 (#XM) では、XMM・汎用レジスタ・メモリは命令の前のままで、MXCSR のフラグだけが立つ。
#[test]
fn sse_unmasked_exceptions_match_the_cpu() {
    all(true);
}

/// 近似の命令は Intel でない CPU の上でだけ誤差の範囲で比べ、Intel の CPU と近似でない命令は全てのビットを比べる。
#[test]
fn approximations_are_exact_on_intel() {
    let op = |bytes: &[u8]| decode(bytes, CODE).unwrap().op;
    // RCPPS xmm0, xmm1・RSQRTPS xmm0, xmm1・ADDPS xmm0, xmm1。
    let (rcp, rsqrt, add) = (op(&[0x0F, 0x53, 0xC1]), op(&[0x0F, 0x52, 0xC1]), op(&[0x0F, 0x58, 0xC1]));
    assert!(loosely(&rcp, false) && loosely(&rsqrt, false));
    assert!(!loosely(&rcp, true) && !loosely(&rsqrt, true));
    assert!(!loosely(&add, false) && !loosely(&add, true));
}
