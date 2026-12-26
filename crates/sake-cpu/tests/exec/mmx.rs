//! 参照実行器の契約のうち MMX の命令: MM レジスタと x87 のレジスタの重なり、MMX の状態への移り、待っている x87 の例外、
//! 失敗した書き込みの後の状態。

use sake_cpu::Reg;
use sake_cpu::exec::{Exit, step};
use sake_cpu::inst::Trap;

use super::contract::{BASE, END, READ_ONLY, Ram, fresh};

/// MM レジスタは物理的なレジスタ R0 から R7 の仮数に重なる (ST(i) の番号でない)。書くと符号と指数が全て 1 になり、
/// TOP が 0、全てのレジスタが空きでなくなる。EMMS は TOP を 0、全てを空きにし、中身は残す。
#[test]
fn mmx_registers_overlap_the_x87_registers() {
    use sake_cpu::f80::F80;
    // FLD1 を 3 回 (TOP は 5)、MOVD mm2, eax、MOVQ mm1, mm5 (R5 の仮数)、EMMS。
    let mut ram = Ram::new(&[0xD9, 0xE8, 0xD9, 0xE8, 0xD9, 0xE8, 0x0F, 0x6E, 0xD0, 0x0F, 0x6F, 0xCD, 0x0F, 0x77]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Eax, 0x8765_4321);
    for _ in 0..3 {
        step(&mut cpu, &mut ram).unwrap();
    }
    assert_eq!(cpu.fpu.top(), 5);
    let one = F80::ONE;
    assert_eq!(cpu.fpu.mm(5), one.significand, "R5 は ST(0)");
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.fpu.top(), 0);
    assert_eq!(cpu.fpu.tags(), 1 | 1 << 2 | 2 << 4 | 1 << 6 | 1 << 8, "R0・R1・R3・R4 の 0 の値は ZERO (1)、R2 は特別 (2)、R5 から R7 は正規化数 (0)");
    assert_eq!(cpu.fpu.mm(2), 0x8765_4321);
    assert_eq!(cpu.fpu.stack()[2], F80 { significand: 0x8765_4321, sign_exponent: 0xFFFF });
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.fpu.mm(1), one.significand);
    assert_eq!(cpu.fpu.stack()[1].sign_exponent, 0xFFFF);
    assert_eq!(cpu.fpu.stack()[5], one, "読んだだけのレジスタは変わらない");
    let control = cpu.fpu.control();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.fpu.top(), cpu.fpu.tags(), cpu.fpu.control()), (0, 0xFFFF, control));
    assert_eq!(cpu.fpu.mm(2), 0x8765_4321, "EMMS は中身を残す");
}

/// 接頭辞・番号・ModRM の全ての組で解読できる MMX の命令を一つずつ実行し、成功したら、MMX の状態に移る命令は TOP を 0、
/// 全てのレジスタを空きでなく、EMMS は全てを空きに、メモリから読む CVTPI2PS・CVTPI2PD は x87 の状態を変えないことを確かめる。
/// MMX の状態に移る命令の全ての形が [`Mmx::enters`] と一致し、MMX の命令は x87 の制御語・状態語の他のビット・FIP を変えない。
#[test]
fn mmx_instructions_enter_the_mmx_state() {
    use sake_cpu::decode::decode;
    use sake_cpu::f80::F80;
    use sake_cpu::inst::Op;
    use sake_cpu::inst::mmx::{Mm, Mmx};
    let mut seen = 0usize;
    for prefix in [None, Some(0x66u8), Some(0xF3), Some(0xF2)] {
        for opcode in 0u8..=0xFF {
            for modrm in (0xC0u8..=0xFF).chain([0x07, 0x3F]) {
                let mut code: Vec<u8> = prefix.into_iter().collect();
                code.extend_from_slice(&[0x0F, opcode, modrm, 0x05]);
                let Ok(inst) = decode(&code, BASE) else { continue };
                let Op::Mmx(op) = inst.op else { continue };
                seen += 1;
                let mut ram = Ram::new(&code);
                let mut cpu = fresh();
                cpu.set_reg(Reg::Edi, 0x2800);
                cpu.fpu.set_control(0x027F);
                cpu.fpu.push(F80::ONE);
                cpu.fpu.push(F80::ONE);
                cpu.fpu.set_status_bits(sake_cpu::Masked { mask: 0x4100, value: 0x4100 });
                cpu.fpu.last_ip = 0x1234;
                let before = cpu.fpu;
                match step(&mut cpu, &mut ram) {
                    Ok(_) => {}
                    // 16 に揃っていない番地は試さない。
                    Err(Exit::Trap(Trap::Protection)) => continue,
                    Err(exit) => panic!("{code:02x?} {op:?}: {exit:?}"),
                }
                let others = |fpu: &sake_cpu::fpu::Fpu| (fpu.control(), fpu.status() & !0x3800, fpu.last_ip);
                assert_eq!(others(&cpu.fpu), others(&before), "{code:02x?} {op:?}");
                let expected_enters = !matches!(op, Mmx::Empty | Mmx::FromInts { src: Mm::Mem(_), .. });
                assert_eq!(op.enters(), expected_enters, "{op:?}");
                assert_eq!(op.waits(), !matches!(op, Mmx::FromInts { src: Mm::Mem(_), .. }), "{op:?}");
                if op.enters() {
                    assert_eq!(cpu.fpu.top(), 0, "{code:02x?} {op:?}");
                    assert!((0..8).all(|i| cpu.fpu.tags() >> (2 * i) & 3 != 3), "{code:02x?} {op:?}: {:#06x}", cpu.fpu.tags());
                } else if op == Mmx::Empty {
                    assert_eq!((cpu.fpu.top(), cpu.fpu.tags()), (0, 0xFFFF));
                } else {
                    assert_eq!(cpu.fpu, before, "{code:02x?} {op:?}");
                }
            }
        }
    }
    assert!(seen > 3000, "解読できた MMX の命令が少ない: {seen}");
}

/// MMX の命令は、待っている隠していない x87 の例外があれば始めずに #MF で止まり、状態を変えない (メモリから読む
/// CVTPI2PS・CVTPI2PD は SSE の命令として動き、止まらない)。
#[test]
fn mmx_waits_raise_the_pending_float_error() {
    use sake_cpu::f80::Exceptions;
    use sake_cpu::fpu::FloatPending;
    // EMMS、MOVQ mm0, mm1、MOVD eax, mm0、CVTPI2PS xmm0, mm1、CVTPI2PS xmm0, [edi]。
    let programs: [(&[u8], bool); 5] = [(&[0x0F, 0x77], true), (&[0x0F, 0x6F, 0xC1], true), (&[0x0F, 0x7E, 0xC0], true), (&[0x0F, 0x2A, 0xC1], true), (&[0x0F, 0x2A, 0x07], false)];
    for (code, waits) in programs {
        let mut ram = Ram::new(code);
        for unmasked in [0x01u16, 0x04, 0x20, 0x41] {
            let mut cpu = fresh();
            cpu.set_reg(Reg::Edi, 0x2800);
            cpu.fpu.set_control(0x0340);
            cpu.fpu.set_status(unmasked);
            let before = cpu;
            let got = step(&mut cpu, &mut ram);
            if waits {
                let pending = FloatPending { unmasked: Exceptions::from_bits(unmasked & 0x3F), stack_fault: unmasked & 0x40 != 0 };
                assert_eq!(got, Err(Exit::Trap(Trap::FloatError(pending))), "{code:02x?} {unmasked:#x}");
                assert_eq!(cpu, before);
            } else {
                assert!(got.is_ok(), "{code:02x?}: {got:?}");
            }
        }
    }
}

/// MMX の命令の fault の後の x87 の状態 (Intel の実機で測った規則。checks/x86-oracle の mmx_faults_keep_the_measured_transition):
/// 読む命令は命令の前のまま、MOVD m32, mm・MOVQ m64, mm・MOVNTQ は TOP だけを 0 にし、MASKMOVQ は MMX の状態へ移る。
/// 汎用レジスタ・メモリはどれも変えない。
#[test]
fn mmx_store_faults_keep_the_measured_transition() {
    use sake_cpu::f80::F80;
    // (命令, 後の x87 の状態): MOVQ mm1, [edi]・MOVQ [edi], mm1・MOVD [edi], mm2・MOVNTQ [edi], mm3・MASKMOVQ mm1, mm6 (R6 の全てのバイトを選ぶ)。
    let cases: [(&[u8], u8); 5] = [(&[0x0F, 0x6F, 0x0F], 0), (&[0x0F, 0x7F, 0x0F], 1), (&[0x0F, 0x7E, 0x17], 1), (&[0x0F, 0xE7, 0x1F], 1), (&[0x0F, 0xF7, 0xCE], 2)];
    for (code, after) in cases {
        let mut ram = Ram::new(code);
        let mut cpu = fresh();
        // 読む命令は読めない番地、書く命令は読み出しだけの番地。
        cpu.set_reg(Reg::Edi, if after == 0 { END } else { READ_ONLY });
        cpu.fpu.push(F80::ONE);
        cpu.fpu.push(F80 { significand: u64::MAX, sign_exponent: 0xFFFF });
        let before = cpu;
        let stores = ram.stores;
        assert!(matches!(step(&mut cpu, &mut ram), Err(Exit::Fault(_))), "{code:02x?}");
        assert_eq!((cpu.regs, ram.stores), (before.regs, stores), "{code:02x?}");
        let mut expected = before.fpu;
        match after {
            0 => {}
            1 => {
                expected.set_status(expected.status() & !0x3800);
            }
            _ => {
                let _ = expected.enter_mmx();
            }
        }
        assert_eq!(cpu.fpu, expected, "{code:02x?}");
    }
}
