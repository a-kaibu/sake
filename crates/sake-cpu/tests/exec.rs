//! 参照実行器の契約: 失敗した命令は状態を変えない、境界と実行量で止まる、二種類の命令の失敗を
//! 区別する。
//! (対応範囲の外の命令と、定義されていない命令の例外は別の止まり方である。) 値の意味は checks/x86-oracle が実機と比べて確かめる。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod contract {
use sake_cpu::exec::{Access, BlockLimit, Bus, Cause, Exit, Gate, MemFault, decode_at, load_single, run, step, step_decoded};
use sake_cpu::inst::Trap;
use sake_cpu::alu::DivideError;
use sake_cpu::{Cpu, Flags, Reg};

/// 0x1000 から 0x2FFF に読み書きできるメモリがあり、0x3000 から 0x3FFF は読み出しだけできる。
struct Ram {
    bytes: Vec<u8>,
    stores: usize,
    fetches: usize,
}

const BASE: u32 = 0x1000;
const READ_ONLY: u32 = 0x3000;
const END: u32 = 0x4000;

impl Ram {
    fn new(code: &[u8]) -> Ram {
        let mut bytes = vec![0; usize::try_from(END - BASE).unwrap()];
        bytes[..code.len()].copy_from_slice(code);
        Ram { bytes, stores: 0, fetches: 0 }
    }

    fn range(addr: u32, len: usize, access: Access) -> Result<core::ops::Range<usize>, MemFault> {
        let fault = |at: u32, cause| MemFault { addr: at, access, cause };
        let len32 = u32::try_from(len).unwrap();
        let Some(last) = addr.checked_add(len32.saturating_sub(1)) else { return Err(fault(addr, Cause::NotPresent)) };
        if addr < BASE {
            return Err(fault(addr, Cause::NotPresent));
        }
        if last >= END {
            return Err(fault(addr.max(END), Cause::NotPresent));
        }
        if access == Access::Write && last >= READ_ONLY {
            return Err(fault(addr.max(READ_ONLY), Cause::Protection));
        }
        let start = usize::try_from(addr - BASE).unwrap();
        Ok(start..start + len)
    }

    fn u32_at(&self, addr: u32) -> u32 {
        let start = usize::try_from(addr - BASE).unwrap();
        u32::from_le_bytes(self.bytes[start..start + 4].try_into().unwrap())
    }
}

impl Bus for Ram {
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        let range = Self::range(addr, out.len(), Access::Read)?;
        out.copy_from_slice(&self.bytes[range]);
        Ok(())
    }

    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.fetches += 1;
        let range = Self::range(addr, out.len(), Access::Execute)?;
        out.copy_from_slice(&self.bytes[range]);
        Ok(())
    }

    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        let range = Self::range(addr, data.len(), Access::Write)?;
        self.bytes[range].copy_from_slice(data);
        self.stores += 1;
        Ok(())
    }
}

fn fresh() -> Cpu {
    let mut cpu = Cpu::new(BASE);
    cpu.set_reg(Reg::Esp, 0x2000);
    cpu
}

/// CL の回数は ECX の最下位のバイト (ずらしはその下位 5 ビット)。0x123 なら 0x23 で、3 だけずらす。
#[test]
fn shift_counts_in_cl_use_the_low_byte_of_ecx() {
    // mov ecx, 0x123; mov eax, 1; shl eax, cl; mov edx, 0xE0000000; shld eax, edx, cl
    let mut ram = Ram::new(&[0xB9, 0x23, 0x01, 0x00, 0x00, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xD3, 0xE0, 0xBA, 0x00, 0x00, 0x00, 0xE0, 0x0F, 0xA5, 0xD0]);
    let mut cpu = fresh();
    for _ in 0..3 {
        step(&mut cpu, &mut ram).unwrap();
    }
    assert_eq!(cpu.reg(Reg::Eax), 8);
    for _ in 0..2 {
        step(&mut cpu, &mut ram).unwrap();
    }
    assert_eq!(cpu.reg(Reg::Eax), 0x47, "8 << 3 と 0xE0000000 の上位 3 ビット");
}

#[test]
fn push_and_pop_move_the_stack_by_four() {
    // push 0x11223344; pop eax
    let mut ram = Ram::new(&[0x68, 0x44, 0x33, 0x22, 0x11, 0x58]);
    let mut cpu = fresh();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.reg(Reg::Esp), 0x1FFC);
    assert_eq!(ram.u32_at(0x1FFC), 0x1122_3344);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Eax), cpu.reg(Reg::Esp), cpu.eip), (0x1122_3344, 0x2000, BASE + 6));
}

/// PUSHFW と POPFW (0x66 の接頭辞) は 2 バイトだけ動かし、POPFW は上の 16 ビットのフラグ (ID) を変えない。
#[test]
fn word_flags_push_and_pop_two_bytes() {
    const ID: u32 = 1 << 21;
    // pushfw; popfw
    let mut ram = Ram::new(&[0x66, 0x9C, 0x66, 0x9D]);
    ram.bytes[0x1000 - 4..0x1000].fill(0xEE);
    let mut cpu = fresh();
    cpu.flags = Flags::from_bits(ID | Flags::IF | Flags::CF);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Esp), cpu.eip), (0x1FFE, BASE + 2));
    assert_eq!(ram.u32_at(0x1FFC), ((Flags::IF | (1 << 1) | Flags::CF) << 16) | 0xEEEE);
    // 積んだ語を ZF だけに替えて下ろす。IF は利用者のコードから変えられない。
    ram.bytes[0x1000 - 2..0x1000].copy_from_slice(&0x0040u16.to_le_bytes());
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.reg(Reg::Esp), cpu.eip), (0x2000, BASE + 4));
    assert_eq!(cpu.flags.bits(), ID | Flags::IF | Flags::ZF | (1 << 1));
}

#[test]
fn pop_into_memory_addressed_by_esp_uses_the_incremented_esp() {
    // pop dword [esp]: 宛先のアドレスは ESP を 4 進めた後で計算する。
    let mut ram = Ram::new(&[0x8F, 0x04, 0x24]);
    ram.bytes[0x1000 - 8..0x1000 - 4].copy_from_slice(&0xAABB_CCDDu32.to_le_bytes());
    let mut cpu = fresh();
    cpu.set_reg(Reg::Esp, 0x1FF8);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.reg(Reg::Esp), 0x1FFC);
    assert_eq!(ram.u32_at(0x1FFC), 0xAABB_CCDD);
}

/// ずらしの回数は ECX の下位 5 ビット: CL の切り詰めと合わせて、256 を足しても結果は同じで、
/// 回数が 0 でなければずらす (回数の取り違えは結果に出る)。
#[test]
fn a_shift_count_uses_the_low_five_bits_of_ecx() {
    // shl eax, cl (0xD3 0xE0)
    for (ecx, by) in [(5u32, 5u32), (261, 5), (256, 0), (32, 0), (33, 1)] {
        let mut ram = Ram::new(&[0xD3, 0xE0]);
        let mut cpu = fresh();
        cpu.set_reg(Reg::Eax, 1);
        cpu.set_reg(Reg::Ecx, ecx);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(cpu.reg(Reg::Eax), 1u32 << by, "ecx={ecx}");
        // 回数が 0 ならフラグを変えない。
        if by == 0 {
            assert_eq!(cpu.flags, Flags::INITIAL, "ecx={ecx}");
        }
    }
    // shl eax, 5 (0xC1 0xE0 0x05) — 即値の回数。
    let mut ram = Ram::new(&[0xC1, 0xE0, 0x05]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Eax, 1);
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(cpu.reg(Reg::Eax), 32);
}

/// ブロックの命令の数の上限は 1 から 64 までの数を持ち、その数の命令で届く。
#[test]
fn a_block_limit_is_reached_at_its_count() {
    assert_eq!((BlockLimit::new(0), BlockLimit::new(65)), (None, None));
    assert_eq!((BlockLimit::ONE.get(), BlockLimit::MAX.get()), (1, 64));
    for count in 1..=64 {
        let limit = BlockLimit::new(count).unwrap();
        assert_eq!(limit.get(), count);
        assert!(!limit.reached(count - 1), "{count} の上限が {} 命令で届いた", count - 1);
        assert!(limit.reached(count) && limit.reached(count + 1), "{count} の上限が {count} 命令で届かない");
    }
}

/// 解読してから実行する道 (区切りを調べる参照実行器) は、step と同じ結果で、命令を読み直さない。今の EIP で
/// 解読したのでなければ読み直す。
#[test]
fn a_decoded_step_matches_the_plain_step() {
    // push 0x11223344; pop eax; push eax (読み出し専用でない所); 読めない番地への call; 未定義の命令 (ud2)
    let code = [0x68, 0x44, 0x33, 0x22, 0x11, 0x58, 0x50, 0xFF, 0x15, 0, 0, 0, 0, 0x0F, 0x0B];
    let (mut plain_ram, mut decoded_ram) = (Ram::new(&code), Ram::new(&code));
    let (mut plain, mut decoded) = (fresh(), fresh());
    for _ in 0..5 {
        let expected = step(&mut plain, &mut plain_ram);
        let before = decoded_ram.fetches;
        let at = decode_at(&mut decoded_ram, decoded.eip);
        let fetched = decoded_ram.fetches - before;
        let got = step_decoded(&mut decoded, &mut decoded_ram, at);
        assert_eq!((got, decoded), (expected, plain));
        assert_eq!(decoded_ram.bytes, plain_ram.bytes);
        // 読み直さない: 解読の読み出しの後に命令を読まない。
        assert_eq!(decoded_ram.fetches - before, fetched, "{:#x}", decoded.eip);
    }
    // 別の番地で解読したものを渡すと、今の EIP で読み直す。
    let (mut ram, mut cpu) = (Ram::new(&code), fresh());
    let elsewhere = decode_at(&mut ram, BASE + 5);
    let mut reference = (Ram::new(&code), fresh());
    assert_eq!(step_decoded(&mut cpu, &mut ram, elsewhere), step(&mut reference.1, &mut reference.0));
    assert_eq!(cpu, reference.1);
}

#[test]
fn a_faulting_store_changes_nothing() {
    // push eax で、スタックが読み出し専用の領域にある。
    let mut ram = Ram::new(&[0x50]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Esp, READ_ONLY + 0x10);
    cpu.set_reg(Reg::Eax, 7);
    let before = cpu;
    let exit = step(&mut cpu, &mut ram).unwrap_err();
    assert_eq!(exit, Exit::Fault(MemFault { addr: READ_ONLY + 0xC, access: Access::Write, cause: Cause::Protection }));
    assert_eq!(cpu, before);
    assert_eq!(ram.stores, 0);
}

#[test]
fn a_faulting_call_does_not_push_the_return_address() {
    // call [0x0] (読めない場所から飛び先を読む)。
    let mut ram = Ram::new(&[0xFF, 0x15, 0, 0, 0, 0]);
    let mut cpu = fresh();
    let before = cpu;
    let exit = step(&mut cpu, &mut ram).unwrap_err();
    assert!(matches!(exit, Exit::Fault(MemFault { addr: 0, access: Access::Read, .. })), "{exit:?}");
    assert_eq!(cpu, before);
    assert_eq!(ram.stores, 0);
}

#[test]
fn division_errors_say_why_and_leave_the_state() {
    // xor ecx, ecx; div ecx
    let mut ram = Ram::new(&[0x31, 0xC9, 0xF7, 0xF1]);
    let mut cpu = fresh();
    step(&mut cpu, &mut ram).unwrap();
    let before = cpu;
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::DivideError(DivideError::ByZero))));
    assert_eq!(cpu, before);
    // mov edx, 2; mov ecx, 1; div ecx: 商が 32 ビットに収まらない。
    let mut ram = Ram::new(&[0xBA, 2, 0, 0, 0, 0xB9, 1, 0, 0, 0, 0xF7, 0xF1]);
    let mut cpu = fresh();
    step(&mut cpu, &mut ram).unwrap();
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::DivideError(DivideError::Overflow))));
}

#[test]
fn a_gate_stops_before_running_anything_there() {
    // call 0x1100 (その場所が境界)。
    let mut ram = Ram::new(&[0xE8, 0xFB, 0x00, 0x00, 0x00]);
    let mut cpu = fresh();
    let ran = run(&mut cpu, &mut ram, Some(Gate { first: 0x1100, last: 0x110F }), 100);
    assert_eq!((ran.exit, ran.steps), (Exit::Gate(0x1100), 1));
    assert_eq!(ram.u32_at(0x1FFC), BASE + 5);
}

#[test]
fn the_budget_counts_instructions_and_rep_iterations() {
    // mov ecx, 5; rep stosb; nop
    let mut ram = Ram::new(&[0xB9, 5, 0, 0, 0, 0xF3, 0xAA, 0x90]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Edi, 0x1800);
    let ran = run(&mut cpu, &mut ram, None, 3);
    assert_eq!((ran.exit, ran.steps), (Exit::Budget, 3));
    // 2 回の繰り返しを終えて、同じ命令の途中で止まっている。
    assert_eq!((cpu.reg(Reg::Ecx), cpu.eip), (3, BASE + 5));
    let ran = run(&mut cpu, &mut ram, None, 100);
    assert_eq!(cpu.reg(Reg::Ecx), 0);
    assert!(matches!(ran.exit, Exit::Fault(_)), "{:?}", ran.exit);
}

#[test]
fn unsupported_and_undefined_instructions_are_different() {
    // ud2 は定義されていない命令の例外。
    let mut ram = Ram::new(&[0x0F, 0x0B]);
    let mut cpu = fresh();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::InvalidOpcode)));
    // CMPXCHG8B は、この実行器の対応範囲に無い (CPUID も CX8 を名乗らない)。
    let mut ram = Ram::new(&[0x0F, 0xC7, 0x0E]);
    let mut cpu = fresh();
    let Err(Exit::Unsupported(unsupported)) = step(&mut cpu, &mut ram) else { panic!() };
    assert_eq!((unsupported.eip, &unsupported.bytes[..3]), (BASE, &[0x0F, 0xC7, 0x0E][..]));
    // hlt は利用者のコードには許されない。
    let mut ram = Ram::new(&[0xF4]);
    let mut cpu = fresh();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::Privileged)));
}

#[test]
fn an_instruction_longer_than_fifteen_bytes_is_refused() {
    let mut code = vec![0x66; 15];
    code.push(0x90);
    let mut ram = Ram::new(&code);
    let mut cpu = fresh();
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::TooLong)));
}

#[test]
fn fetching_past_the_end_of_memory_faults_as_execute() {
    let mut ram = Ram::new(&[]);
    let mut cpu = Cpu::new(END - 1);
    // 最後の 1 バイトは 0 (add [eax], al の先頭) で、続きを読めない。
    let exit = step(&mut cpu, &mut ram).unwrap_err();
    assert!(matches!(exit, Exit::Fault(MemFault { access: Access::Execute, .. })), "{exit:?}");
}

/// CPUID は実装した命令だけを機能として名乗る: 名乗る FPU (FLD1)・TSC (RDTSC)・CMOV (CMOVE)・MMX (EMMS)・SSE (MOVAPS) は
/// 解読でき、名乗らない CX8 (CMPXCHG8B) は扱わない命令になる。番号 0 は最大の番号 1 と
/// 製造者の名前、範囲の外の番号は番号 1 と同じ表。
#[test]
fn cpuid_reports_only_the_implemented_features() {
    let run_cpuid = |leaf: u32| {
        let mut ram = Ram::new(&[0x0F, 0xA2]);
        let mut cpu = fresh();
        cpu.set_reg(Reg::Eax, leaf);
        cpu.set_reg(Reg::Ecx, 0x1234);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(cpu.eip, BASE + 2);
        [Reg::Eax, Reg::Ebx, Reg::Ecx, Reg::Edx].map(|reg| cpu.reg(reg))
    };
    let [max, ebx, ecx, edx] = run_cpuid(0);
    assert_eq!(max, 1);
    let vendor: Vec<u8> = [ebx, edx, ecx].iter().flat_map(|word| word.to_le_bytes()).collect();
    assert_eq!(vendor, b"sake-cpu x86");
    let [signature, line, features_ecx, features] = run_cpuid(1);
    assert_eq!((signature >> 8 & 0xF, features_ecx), (6, 0));
    // CLFLUSH の行は 8 語 (64 バイト、guest/sse.golden の cpuid.clflush_line)。
    assert_eq!(line >> 8 & 0xFF, 8);
    // 拡張の範囲: 最大の番号は 0x80000001、拡張の機能は名乗らない。
    assert_eq!(run_cpuid(0x8000_0000), [0x8000_0001, 0, 0, 0]);
    assert_eq!(run_cpuid(0x8000_0001), [0, 0, 0, 0]);
    for leaf in [2, 7, 0x8000_0002, 0x8000_0008, u32::MAX] {
        assert_eq!(run_cpuid(leaf), run_cpuid(1), "番号 {leaf:#x}");
    }
    let decodes = |bytes: &[u8]| {
        let mut ram = Ram::new(bytes);
        let mut cpu = fresh();
        !matches!(step(&mut cpu, &mut ram), Err(Exit::Unsupported(_)))
    };
    // (ビット, 名乗れば解読できる命令)
    let checks: [(u32, &[u8]); 9] = [
        (0, &[0xD9, 0xE8]),
        (15, &[0x0F, 0x44, 0xC1]),
        (4, &[0x0F, 0x31]),
        (8, &[0x0F, 0xC7, 0x0E]),
        (23, &[0x0F, 0x77]),
        (25, &[0x0F, 0x28, 0xC1]),
        (24, &[0x0F, 0xAE, 0x06]),
        (26, &[0x66, 0x0F, 0x58, 0xC1]),
        (19, &[0x0F, 0xAE, 0x3E]),
    ];
    for (bit, bytes) in checks {
        assert_eq!(features >> bit & 1 == 1, decodes(bytes), "EDX のビット {bit}");
    }
}

/// 隠していない例外を起こした x87 の命令は、FOP に命令の 2 バイト目までの下位 11 ビット (最初の D8〜DF の
/// 下位 3 ビットを上位に、ModRM を下位に) を残す。前置きのバイトは飛ばす。
#[test]
fn unmasked_exceptions_record_the_opcode_after_prefixes() {
    // FLD1、FLDZ、CS: FDIVP ST(1), ST(0) (1 / 0 で ZE)。
    let mut ram = Ram::new(&[0xD9, 0xE8, 0xD9, 0xEE, 0x2E, 0xDE, 0xF9]);
    let mut cpu = fresh();
    cpu.fpu.set_control(0x037B);
    for _ in 0..3 {
        step(&mut cpu, &mut ram).unwrap();
    }
    assert_eq!(cpu.fpu.last_opcode, 0x6F9);
    assert_eq!(cpu.fpu.status() & 4, 4, "ZE が立つ");
}

/// 待つ x87 の命令は、隠していない例外が待っていれば始めずに #MF (待つ例外と SF を載せる) で止まり、状態を
/// 変えない。待たない命令 (FNSTSW・FNCLEX・FNINIT) は止まらない。制御語の隠しと状態語の例外のフラグ・SF の
/// 全ての組で確かめる。
#[test]
fn x87_waits_raise_the_pending_float_error() {
    use sake_cpu::f80::Exceptions;
    use sake_cpu::fpu::FloatPending;
    // FWAIT、FLD1、FADD ST(0), ST(0) は待つ。FNSTSW AX、FNCLEX、FNINIT は待たない。
    let programs: [(&[u8], bool); 6] = [(&[0x9B], true), (&[0xD9, 0xE8], true), (&[0xD8, 0xC0], true), (&[0xDF, 0xE0], false), (&[0xDB, 0xE2], false), (&[0xDB, 0xE3], false)];
    for (code, waits) in programs {
        let mut ram = Ram::new(code);
        for masks in 0u16..0x40 {
            for flags in 0u16..0x80 {
                let mut cpu = fresh();
                cpu.fpu.set_control(0x0340 | masks);
                cpu.fpu.set_status(flags);
                let before = cpu;
                let unmasked = flags & !masks & 0x3F;
                let got = step(&mut cpu, &mut ram);
                if waits && unmasked != 0 {
                    let pending = FloatPending { unmasked: Exceptions::from_bits(unmasked), stack_fault: flags & 0x40 != 0 };
                    assert_eq!(got, Err(Exit::Trap(Trap::FloatError(pending))), "{code:02x?} 隠し {masks:#x} フラグ {flags:#x}");
                    assert_eq!(cpu, before);
                    assert_eq!(FloatPending::from_bits(pending.bits()), pending);
                } else {
                    assert!(got.is_ok(), "{code:02x?} 隠し {masks:#x} フラグ {flags:#x}: {got:?}");
                }
            }
        }
    }
}

/// 隠していない例外を起こした x87 の命令は、11 ビットの命令番号 (先頭のバイトの下位 3 ビット × 256 + 次の
/// バイト) を FOP に残す: 0xD9 の頁なら上位は 1、0xD8 の頁なら 0。
#[test]
fn an_unmasked_x87_exception_records_the_eleven_bit_opcode() {
    for (code, expected) in [(&[0xD9, 0xC0][..], 0x1C0u16), (&[0xD8, 0xC0][..], 0xC0)] {
        let mut ram = Ram::new(code);
        let mut cpu = fresh();
        // IE (ビット 0) を隠さない制御語。空きのスタックで FLD/FADD ST(0), ST(0) は IE+SF を起こす。
        cpu.fpu.set_control(cpu.fpu.control() & !1);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(cpu.fpu.last_opcode, expected, "{code:02x?}");
    }
}

/// 比べる命令の NaN: FCOM・FCOMI は静かな NaN でも無効な演算 (IE) を立て、FUCOM・FUCOMI は立てない。
/// どれも順序が無い (C3・C2・C0 または ZF・PF・CF が全て 1)。
#[test]
fn ordered_compares_signal_on_a_quiet_nan_and_unordered_do_not() {
    use sake_cpu::f80::F80;
    let quiet = F80 { significand: 0xC000_0000_0000_0000, sign_exponent: 0x7FFF };
    // FCOM ST(1)、FUCOM ST(1)、FCOMI ST, ST(1)、FUCOMI ST, ST(1)。
    let programs: [(&[u8], bool, bool); 4] = [(&[0xD8, 0xD1], true, false), (&[0xDD, 0xE1], false, false), (&[0xDB, 0xF1], true, true), (&[0xDB, 0xE9], false, true)];
    for (code, signals, eflags) in programs {
        let mut ram = Ram::new(code);
        let mut cpu = fresh();
        cpu.fpu.push(F80::ONE);
        cpu.fpu.push(quiet);
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!(cpu.fpu.status() & 1 != 0, signals, "{code:02x?}");
        if eflags {
            assert_eq!(cpu.flags.bits() & 0x45, 0x45, "{code:02x?}");
        } else {
            assert_eq!(cpu.fpu.status() & 0x4500, 0x4500, "{code:02x?}");
        }
    }
}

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
                cpu.fpu.set_status_bits(0x4100, 0x4100);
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

/// float を返す関数の戻り ([`load_single`]) は、値の種類・スタックの空き・隠した例外と隠していない例外のどの組でも、
/// メモリからの FLD m32 と同じ x87 の状態にし、他のレジスタを変えない。
#[test]
fn a_returned_float_is_loaded_like_fld() {
    use sake_cpu::f80::F80;
    let values = [0u32, 0x8000_0000, 0x3F80_0000, 1, 0x7F80_0000, 0x7FC0_0001, 0xFFC1_2345, 0x7F81_2345, 0xFFA0_0001];
    for bits in values {
        for depth in 0..=8 {
            for control in [0x37Fu16, 0x37E, 0x37D, 0x340] {
                // FLD DWORD PTR [EAX]
                let mut ram = Ram::new(&[0xD9, 0x00]);
                let mut loaded = fresh();
                for _ in 0..depth {
                    loaded.fpu.push(F80::ONE);
                }
                loaded.fpu.set_control(control);
                let mut returned = loaded;
                loaded.set_reg(Reg::Eax, READ_ONLY - 0x10);
                ram.store(READ_ONLY - 0x10, &bits.to_le_bytes()).unwrap();
                step(&mut loaded, &mut ram).unwrap();
                let before = returned;
                load_single(&mut returned, bits).unwrap();
                let case = format!("{bits:08x} depth {depth} control {control:03x}");
                assert_eq!(returned.fpu.status(), loaded.fpu.status(), "{case}");
                assert_eq!(returned.fpu.tags(), loaded.fpu.tags(), "{case}");
                assert_eq!(returned.fpu.stack(), loaded.fpu.stack(), "{case}");
                assert_eq!((returned.regs, returned.eip), (before.regs, before.eip), "{case}");
                // 隠していない例外が待っていれば、どちらも次の FLD の前で止まる。
                let pending = returned.fpu.pending();
                let again = load_single(&mut returned, bits);
                loaded.eip = before.eip;
                assert_eq!(again, step(&mut loaded, &mut ram).map(|_| ()), "{case}");
                assert_eq!(again.is_err(), pending, "{case}");
            }
        }
    }
}
}
