//! MMX の命令の差分試験: 参照実行器と実 CPU で同じ状態から一つの命令を実行し、命令の後の x87 の状態 (制御語・状態語の
//! TOP と例外のフラグ・空きの印・FOP・FIP・FDP・8 つのレジスタの 80 ビット全て)・MXCSR・XMM0 から XMM7・汎用レジスタ・
//! EFLAGS・メモリを比べる。
//!
//! 実 CPU では、命令の前に FXRSTOR で x87・MXCSR・XMM を入れ、命令の後に FXSAVE で取り出す。x87 のレジスタの値・空きの印・
//! TOP・状態語は無作為 (MM レジスタの重なりと、MMX の状態に移ったときの TOP と空きの印を確かめる)。`unmask` なら
//! x87 と SSE の例外の隠しも無作為にして、待っている隠していない x87 の例外 (#MF) と、変換の隠していない例外 (#XM) を
//! 確かめる (どちらも実 CPU では SIGFPE で、命令を飛ばして FXSAVE から続ける)。
//!
//! 接頭辞・番号・ModRM の全ての組で、参照実行器の解読が `Invalid` (#UD) になる列と、実 CPU が SIGILL で止まる列が
//! 一致することも確かめる (MMX の番号の空きと、レジスタだけ・メモリだけを許す形)。

use sake_cpu::context::{FX_BYTES, fx_saved};
use sake_cpu::decode::{DecodeError, decode};
use sake_cpu::exec::{Exit, step};
use sake_cpu::f80::F80;
use sake_cpu::fpu::Fpu;
use sake_cpu::inst::mmx::Mmx;
use sake_cpu::inst::{Op, Place, Trap};
use sake_cpu::sse::Sse;
use sake_cpu::{Flags, Reg};
use x86_oracle::{Native, PAGE, State};

use super::{CODE, IMAGE, Rng, around_image, reference, scratch_memory, state_regs};

/// 試す命令の数。
const CASES: u64 = 100_000;
/// XMM7 の欄の終わり (32 ビットのコードの FXSAVE が書くところ)。
const COMPARED: usize = 288;

/// 欄ごとに境界の値 (0・全て 1・符号の境・小さな値) を混ぜた 64 ビットの値。
fn lanes_value(rng: &mut Rng) -> u64 {
    let width = rng.pick(&[8u32, 16, 32, 64]);
    let mut value = 0u64;
    for lane in 0..(64 / width) {
        let mask = if width == 64 { u64::MAX } else { (1u64 << width) - 1 };
        let top = 1u64 << (width - 1);
        let bits = match rng.below(6) {
            0 => 0,
            1 => mask,
            2 => top,
            3 => top - 1,
            4 => rng.below(4).into(),
            _ => rng.next() & mask,
        };
        value |= bits << (lane * width);
    }
    value
}

/// x87 のレジスタの値: MM の値として書いた形 (符号と指数が全て 1) か、浮動小数点数の形。
fn register(rng: &mut Rng) -> F80 {
    let significand = lanes_value(rng);
    let sign_exponent = match rng.below(4) {
        0 => 0xFFFF,
        1 => 0x3FFF,
        2 => 0,
        _ => rng.next() as u16,
    };
    F80 { significand, sign_exponent }
}

/// 単精度・倍精度の値か、整数の欄の値を混ぜた XMM の値。
fn xmm_value(rng: &mut Rng) -> u128 {
    let lane = |rng: &mut Rng| -> u64 {
        match rng.below(4) {
            0 => u64::from(rng.pick(&[0x3F80_0000u32, 0x4F00_0000, 0xCF00_0001, 0x7FC0_0000, 0x0000_0001, 0x3F00_0000])) | u64::from(rng.pick(&[0x4EFF_FFFFu32, 0xC000_0000, 0x7F80_0000, 0x3FC0_0000])) << 32,
            1 => rng.pick(&[0x41DF_FFFF_FFC0_0000u64, 0xC1E0_0000_0020_0000, 0x3FE0_0000_0000_0000, 0x7FF8_0000_0000_0000, 0x4000_0000_0000_0001]),
            _ => lanes_value(rng),
        }
    };
    u128::from(lane(rng)) | u128::from(lane(rng)) << 64
}

/// 解読でき、参照実行器が扱う MMX の命令。メモリの形は `[ebx + disp8]` (半分は 16 の倍数)。
fn instruction(rng: &mut Rng) -> (Vec<u8>, Mmx) {
    loop {
        let opcode = rng.pick(&[0x2Au8, 0x2C, 0x2D, 0xD6, 0x77, 0x6E, 0x6F, 0x7E, 0x7F, 0x70, 0x71, 0x72, 0x73, 0xC4, 0xC5, 0xD7, 0xE7, 0xF7]);
        let opcode = if rng.chance() { opcode } else { rng.pick(&[0x60u8, 0xD0, 0xE0, 0xF0]) + rng.below(16) as u8 };
        let mut bytes = match rng.below(8) {
            0 => vec![0x66],
            1 => vec![0xF3],
            2 => vec![0xF2],
            _ => Vec::new(),
        };
        bytes.push(0x0F);
        bytes.push(opcode);
        let reg = rng.below(8) as u8;
        if rng.chance() {
            bytes.push(0x43 | (reg << 3));
            let disp = if rng.chance() { (rng.below(16).cast_signed() - 8) * 16 } else { rng.below(240).cast_signed() - 120 };
            bytes.push(disp as u8);
        } else {
            bytes.push(0xC0 | (reg << 3) | rng.below(8) as u8);
        }
        bytes.push(rng.byte());
        let Ok(inst) = decode(&bytes, CODE) else { continue };
        let Op::Mmx(op) = inst.op else { continue };
        // 命令の後の FXSAVE は EBX を使うので、EBX を書く命令は除く。ESP は実 CPU の側では試験の仕組みのスタックを
        // 指すので、読み書きする命令も除く。
        let written = match op {
            Mmx::MoveFromMm { dst: Place::Reg(dst), .. } | Mmx::MoveMask { dst, .. } | Mmx::ExtractWord { dst, .. } => Some(dst.reg),
            _ => None,
        };
        if matches!(written, Some(Reg::Ebx | Reg::Esp)) || format!("{op:?}").contains("Esp") {
            continue;
        }
        bytes.truncate(usize::from(inst.len));
        return (bytes, op);
    }
}

fn check(seed: u64, native: &mut Native, unmask: bool) -> Result<(), String> {
    let mut rng = Rng(sake_harness::Rng::new(seed));
    let (bytes, op) = instruction(&mut rng);
    let scratch_at = native.scratch_addr();
    let ebx = scratch_at + (PAGE as u32) / 2;
    let (mut regs, flags) = state_regs(&mut rng, ebx);
    regs[7] = scratch_at + 3072 + rng.below(512);

    let mut fpu = Fpu::INIT;
    // x87 の例外の隠しは全て (`unmask` なら無作為)。立てておく例外のフラグは無作為 (隠していないものが立てば #MF が待つ)。
    let masks = if unmask { rng.below(0x40) as u16 } else { 0x3F };
    fpu.set_control(masks | (rng.below(0x80) as u16) << 8);
    let status = rng.next() as u16 & 0x7F7F;
    let status = if unmask { status } else { status & (0x7F40 | masks) };
    fpu.set_status(status);
    let mut values = [F80::ZERO; 8];
    for value in &mut values {
        *value = register(&mut rng);
    }
    fpu.set_stack(values);
    let mut tags = 0u16;
    for at in 0..8 {
        if rng.below(3) == 0 {
            tags |= 3 << (at * 2);
        }
    }
    fpu.set_tags(tags);
    fpu.last_ip = rng.next() as u32;
    fpu.last_opcode = rng.below(0x800) as u16;
    fpu.last_data = rng.next() as u32;

    let mut sse = Sse::INIT;
    for i in 0..8 {
        sse.set_xmm(i, xmm_value(&mut rng));
    }
    let simd_masks = if unmask { (rng.next() as u32 & 0x3F) << 7 } else { 0x1F80 };
    sse.set_mxcsr(simd_masks | (rng.next() as u32 & 0xE07F)).expect("予約のビットは立てない");

    let mut memory = scratch_memory(&mut rng);
    for at in (PAGE / 2 - 128..PAGE / 2 + 144).step_by(8) {
        memory[at..at + 8].copy_from_slice(&lanes_value(&mut rng).to_le_bytes());
    }
    let image_at = (PAGE / 2).wrapping_add_signed(IMAGE as isize);
    let image = fx_saved(&fpu, &sse);
    memory[image_at..image_at + FX_BYTES].copy_from_slice(&image);

    // 参照実行器。像を読み込んだ状態から始める (FXRSTOR の読み込みは sse の試験が確かめる)。
    let (mut cpu, mut model) = reference(&bytes, regs, flags, &memory, scratch_at);
    cpu.fx_restore(&image).expect("像は読める");
    let trapped = match step(&mut cpu, &mut model) {
        Ok(_) => false,
        Err(Exit::Trap(Trap::SimdError(_) | Trap::FloatError(_))) => true,
        // 揃っていない番地は #GP: 実 CPU では動かさない。
        Err(Exit::Trap(Trap::Protection)) => return Ok(()),
        Err(exit) => return Err(format!("{bytes:02x?} {op:?}: {exit:?}")),
    };

    // 実 CPU: FXRSTOR [ebx + IMAGE]、命令、FXSAVE [ebx + IMAGE]。
    let program = around_image(&[0x0F, 0xAE, 0x8B], &bytes, &[0x0F, 0xAE, 0x83]);
    native.scratch().copy_from_slice(&memory);
    let mut state = State { regs, flags: u64::from(flags | 2) };
    // SAFETY: 命令は MMX の命令一つで、メモリのオペランドは EBX ± 128 か EDI (scratch のページの中) だけ。揃っていない番地 (#GP)
    // の命令は上で除いた。#MF・#XM は命令を飛ばして FXSAVE (待たない命令) から続ける。分岐もしない。
    let native_trapped = unsafe { native.run_catching(&program, 7 + bytes.len(), &mut state) };
    let what = format!("{bytes:02x?} {op:?} (FCW {:#x} FSW {:#x} MXCSR {:#x})", fpu.control(), fpu.status(), sse.mxcsr());
    if trapped != native_trapped {
        return Err(format!("例外 参照 {trapped}、実 CPU {native_trapped} {what}"));
    }

    let saved = &native.scratch()[image_at..image_at + COMPARED];
    let got = fx_saved(&cpu.fpu, &cpu.sse);
    if let Some(at) = (0..COMPARED).find(|&at| got[at] != saved[at]) {
        let start = at & !15;
        return Err(format!("像 +{at:#x} 参照 {:02x?}、実 CPU {:02x?} 前 {:02x?} {what}", &got[start..start + 16], &saved[start..start + 16], &image[start..start + 16]));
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
fn mmx_instructions_match_the_cpu() {
    all(false);
}

/// 待っている隠していない x87 の例外では MMX の命令は始まらず (#MF)、変換の隠していない例外 (#XM) では MXCSR のフラグだけが立つ。
#[test]
fn mmx_unmasked_exceptions_match_the_cpu() {
    all(true);
}

/// 接頭辞 (無し・66・F3・F2)・MMX に関わる番号・ModRM (reg の欄の全てと、レジスタの形の r/m 0・7、メモリの形 `[ebx + disp8]`) の組で、参照実行器の解読が `Invalid` (#UD) になることと、実 CPU が
/// SIGILL で止まることが一致する。解読が `Unsupported` の列は比べない (MMX の他の命令の番号)。
#[test]
fn mmx_encodings_raise_invalid_opcode_like_the_real_cpu() {
    let mut native = Native::new();
    let ebx = native.scratch_addr() + (PAGE as u32) / 2;
    let mut mismatches = Vec::new();
    let mut compared = 0usize;
    for prefix in [None, Some(0x66u8), Some(0xF3), Some(0xF2)] {
        for opcode in (0x60u8..=0x7F).chain([0x2A, 0x2C, 0x2D, 0xC4, 0xC5]).chain(0xD0..=0xFE) {
            for modrm in (0u8..=0xFF).filter(|modrm| matches!(*modrm & 0xC7, 0xC0 | 0xC7 | 0x43)) {
                let mut bytes: Vec<u8> = prefix.into_iter().collect();
                bytes.extend_from_slice(&[0x0F, opcode, modrm]);
                if modrm < 0xC0 {
                    bytes.push(0);
                }
                bytes.push(0);
                let decoded = decode(&bytes, CODE);
                let invalid = match decoded {
                    Err(DecodeError::Invalid) => true,
                    Ok(inst) if matches!(inst.op, Op::Mmx(_)) => false,
                    _ => continue,
                };
                compared += 1;
                let illegal = super::x87::raises_sigill(&mut native, &bytes, ebx);
                if invalid != illegal {
                    mismatches.push(format!("{bytes:02x?}: 参照 {invalid}、実 CPU {illegal}"));
                }
            }
        }
    }
    assert!(compared >= 2_000, "比べた列が少ない: {compared}");
    assert!(mismatches.is_empty(), "#UD が実機と違う ({} 件): {:?}", mismatches.len(), &mismatches[..mismatches.len().min(40)]);
}

/// 試験を動かす CPU が Intel のものか。
fn intel() -> bool {
    let leaf = std::arch::x86_64::__cpuid(0);
    [leaf.ebx, leaf.edx, leaf.ecx] == [u32::from_le_bytes(*b"Genu"), u32::from_le_bytes(*b"ineI"), u32::from_le_bytes(*b"ntel")]
}

/// 子のプロセスの SIGSEGV の受け手が、信号の枠の x87・SSE の像 (FXSAVE の形) を書く共有のページ。
static FAULT_IMAGE: std::sync::atomic::AtomicPtr<u8> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// SIGSEGV を受けたら、信号の枠の FXSAVE の像を共有のページへ写して終わる。
extern "C" fn save_fault_image(_: libc::c_int, _: *mut libc::siginfo_t, context: *mut libc::c_void) {
    let context = context.cast::<libc::ucontext_t>();
    // SAFETY: SA_SIGINFO の三つ目の引数は、信号を受けたスレッドの ucontext_t を指し、fpregs は FXSAVE の形の 512 バイトを指す。
    // 写す先は親が fork の前に作った共有の一ページ。
    unsafe {
        let from = (*context).uc_mcontext.fpregs.cast::<u8>();
        std::ptr::copy_nonoverlapping(from, FAULT_IMAGE.load(std::sync::atomic::Ordering::Relaxed), FX_BYTES);
        libc::_exit(0);
    }
}

/// 像 `image` を FXRSTOR で入れてから、EDI が読めない番地 8 を指す状態で命令 `bytes` を別のプロセスで実行し、SIGSEGV の信号の枠の像。
fn native_fault_image(native: &mut Native, bytes: &[u8], image: &[u8; FX_BYTES]) -> Option<Vec<u8>> {
    let image_at = (PAGE / 2).wrapping_add_signed(IMAGE as isize);
    native.scratch()[image_at..image_at + FX_BYTES].copy_from_slice(image);
    let ebx = native.scratch_addr() + (PAGE as u32) / 2;
    let program = around_image(&[0x0F, 0xAE, 0x8B], bytes, &[0x0F, 0xAE, 0x83]);
    // SAFETY: 共有の一ページを作り、子は命令を一つ実行して SIGSEGV の受け手から終わるだけで、親の状態に触れない。
    unsafe {
        let shared = libc::mmap(std::ptr::null_mut(), PAGE, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED | libc::MAP_ANONYMOUS, -1, 0);
        assert_ne!(shared, libc::MAP_FAILED);
        let shared = shared.cast::<u8>();
        shared.write_bytes(0xEE, PAGE);
        let child = libc::fork();
        assert!(child >= 0, "fork できない");
        if child == 0 {
            FAULT_IMAGE.store(shared, std::sync::atomic::Ordering::Relaxed);
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = save_fault_image as *const () as usize;
            action.sa_flags = libc::SA_SIGINFO;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(libc::SIGSEGV, &raw const action, std::ptr::null_mut());
            let mut regs = [0u32; 8];
            regs[3] = ebx;
            regs[7] = 8;
            native.run(&program, &mut State { regs, flags: 2 });
            libc::_exit(1);
        }
        let mut status = 0;
        libc::waitpid(child, &raw mut status, 0);
        let faulted = libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0;
        let saved = std::slice::from_raw_parts(shared, FX_BYTES).to_vec();
        libc::munmap(shared.cast(), PAGE);
        faulted.then_some(saved)
    }
}

/// メモリを読めない・書けない MMX の命令の fault の後の x87 の状態 (TOP・空きの印・レジスタ): 読む命令は命令の前のまま、
/// Intel の CPU では MOVD m32, mm・MOVQ m64, mm・MOVNTQ は TOP だけを 0 にし、MASKMOVQ は MMX の状態へ移る。Intel でない
/// CPU では読む命令だけを比べる (sake は Intel の CPU の振る舞いを使う)。
#[test]
fn mmx_faults_keep_the_measured_transition() {
    let mut native = Native::new();
    let intel = intel();
    // (命令, 書く命令か): MOVQ mm1, [edi]・PADDB mm2, [edi]・MOVD mm3, [edi]・CVTPI2PS xmm0, [edi]・CVTPS2PI mm0, [edi]・
    // MOVQ [edi], mm1・MOVD [edi], mm2・MOVNTQ [edi], mm3・MASKMOVQ mm1, mm2 (mm2 の全てのバイトを選ぶ)。
    let cases: [(&[u8], bool); 9] = [
        (&[0x0F, 0x6F, 0x0F], false),
        (&[0x0F, 0xFC, 0x17], false),
        (&[0x0F, 0x6E, 0x1F], false),
        (&[0x0F, 0x2A, 0x07], false),
        (&[0x0F, 0x2D, 0x07], false),
        (&[0x0F, 0x7F, 0x0F], true),
        (&[0x0F, 0x7E, 0x17], true),
        (&[0x0F, 0xE7, 0x1F], true),
        (&[0x0F, 0xF7, 0xCA], true),
    ];
    let mut mismatches = Vec::new();
    for seed in 0..64u64 {
        let mut rng = Rng(sake_harness::Rng::new(seed));
        let mut fpu = Fpu::INIT;
        let mut values = [F80::ZERO; 8];
        for value in &mut values {
            *value = register(&mut rng);
        }
        values[2].significand = u64::MAX;
        fpu.set_stack(values);
        // TOP は 0 でなく、空きと空きでないレジスタが混ざる。
        fpu.set_status(u16::try_from(1 + rng.below(7)).unwrap() << 11);
        fpu.set_tags(rng.next() as u16 | 0x0303);
        let image = fx_saved(&fpu, &Sse::INIT);
        for (bytes, writes) in cases {
            if writes && !intel {
                continue;
            }
            let (mut cpu, mut model) = reference(bytes, [0, 0, 0, 0, 0, 0, 0, 8], 0, &[0u8; PAGE], native.scratch_addr());
            cpu.fx_restore(&image).expect("像は読める");
            let ours = step(&mut cpu, &mut model);
            if !matches!(ours, Err(Exit::Fault(_))) {
                mismatches.push(format!("{bytes:02x?}: 参照実行器が fault しない {ours:?}"));
                continue;
            }
            let Some(theirs) = native_fault_image(&mut native, bytes, &image) else {
                mismatches.push(format!("{bytes:02x?}: 実 CPU が SIGSEGV で止まらない"));
                continue;
            };
            let got = fx_saved(&cpu.fpu, &cpu.sse);
            // 制御語・状態語・空きの印 (0 から 5 バイト) と 8 つのレジスタ (32 から 160 バイト)。
            for range in [0..6, 32..160] {
                if got[range.clone()] != theirs[range.clone()] {
                    mismatches.push(format!("{bytes:02x?} {range:?}: 参照 {:02x?}、実 CPU {:02x?} 前 {:02x?}", &got[range.clone()], &theirs[range.clone()], &image[range.clone()]));
                }
            }
        }
    }
    assert!(mismatches.is_empty(), "{} 件違う\n{}", mismatches.len(), mismatches.iter().take(16).cloned().collect::<Vec<_>>().join("\n"));
}
