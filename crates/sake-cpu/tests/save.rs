//! CPU の状態の保存。

use proptest::prelude::*;
use sake_cpu::f80::F80;
use sake_cpu::fpu::{Fpu, Parts};
use sake_cpu::segment::Selectors;
use sake_cpu::{Cpu, Flags, Reg};
use sake_save::{LoadError, read, write};

/// 全ての欄が 0 でも初めの値でもない状態。
fn busy() -> Cpu {
    let mut cpu = Cpu::new(0x0040_1000);
    for (reg, value) in [Reg::Eax, Reg::Ecx, Reg::Edx, Reg::Ebx, Reg::Esp, Reg::Ebp, Reg::Esi, Reg::Edi].into_iter().zip(1u32..) {
        cpu.set_reg(reg, value);
    }
    cpu.flags = Flags::from_bits(Flags::CF | Flags::DF);
    cpu.fs_base = 0x7FFD_E000;
    cpu.gs_base = 0x10;
    let regs = [F80 { significand: 1 << 63, sign_exponent: 0xBFFF }; 8];
    cpu.fpu.set_parts(Parts { regs, empty: 0x0F, top: 4, status: 0x01, control: 0x027F, last_ip: 0x0040_2000 });
    cpu.fpu.last_opcode = 0x7FF;
    cpu.fpu.last_data = 0x0050_0000;
    cpu.sse.xmm = [1, 2, 3, 4, 5, 6, 7, u128::MAX];
    cpu.sse.set_mxcsr_bits(0x9F80);
    cpu.selectors = Selectors::LINUX;
    cpu
}

/// 並べ方の版 1 で [`busy`] を書いた保存 (16 進)。書き換えず、欄を足したら、今の版の保存を隣に足す。
const FIRST: &str = include_str!("save/cpu-1.hex");

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |text, byte| text + &format!("{byte:02x}"))
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let (pairs, []) = text.trim().as_bytes().as_chunks::<2>() else { return None };
    pairs.iter().map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok()).collect()
}

#[test]
fn a_saved_cpu_still_loads() {
    assert_eq!(hex(&write(&busy())), FIRST.trim(), "今の版の保存が変わった");
    assert_eq!(unhex(FIRST).map(|bytes| read::<Cpu>(&bytes)), Some(Ok(busy())));
}

#[test]
fn a_state_no_cpu_can_have_is_refused() {
    assert_eq!(read::<Flags>(&write(&0u32)), Err(LoadError::Malformed), "常に 1 のビットが 0 のフラグ");
    assert_eq!(read::<Flags>(&write(&2u32)), Ok(Flags::from_bits(0)));

    let good = Fpu::INIT.parts();
    let load = |parts: Parts, last_opcode: u16| read::<Fpu>(&write(&(parts, last_opcode, 0u32)));
    assert_eq!(load(good, 0), Ok(Fpu::INIT));
    for (parts, last_opcode, why) in [
        (Parts { top: 8, ..good }, 0, "TOP が 8"),
        (Parts { status: 1 << 11, ..good }, 0, "TOP のビットの立った状態語"),
        (Parts { control: 0, ..good }, 0, "常に 1 のビットが 0 の制御語"),
        (good, 1 << 11, "12 ビットの命令の番号"),
    ] {
        assert_eq!(load(parts, last_opcode), Err(LoadError::Malformed), "{why}");
    }
}

proptest! {
    #[test]
    fn any_cpu_returns(
        regs: [u32; 8],
        eip: u32,
        flags: u32,
        xmm: [u128; 8],
        mxcsr: u16,
        stack: [(u64, u16); 8],
        words: (u8, u8, u16, u16),
    ) {
        let mut cpu = Cpu::new(eip);
        for (reg, value) in [Reg::Eax, Reg::Ecx, Reg::Edx, Reg::Ebx, Reg::Esp, Reg::Ebp, Reg::Esi, Reg::Edi].into_iter().zip(regs) {
            cpu.set_reg(reg, value);
        }
        cpu.flags = Flags::from_bits(flags);
        let (empty, top, status, control) = words;
        let regs = stack.map(|(significand, sign_exponent)| F80 { significand, sign_exponent });
        cpu.fpu.set_parts(Parts { regs, empty, top, status, control, last_ip: eip });
        cpu.sse.xmm = xmm;
        cpu.sse.set_mxcsr_bits(mxcsr);
        prop_assert_eq!(read(&write(&cpu)), Ok(cpu));
    }
}
