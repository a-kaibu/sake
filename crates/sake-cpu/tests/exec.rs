//! 参照実行器の契約: 失敗した命令は状態を変えない、境界と実行量で止まる、二種類の命令の失敗を
//! 区別する。
//! (対応範囲の外の命令と、定義されていない命令の例外は別の止まり方である。) 値の意味は checks/x86-oracle が実機と比べて確かめる。

#[cfg(test)]
#[path = "exec/mmx.rs"]
mod mmx;

#[cfg(test)]
#[path = "exec/stack.rs"]
mod stack;
#[cfg(test)]
#[path = "exec/faults.rs"]
mod faults;
#[cfg(test)]
#[path = "exec/x87.rs"]
mod x87;

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod contract {
use sake_cpu::exec::{Access, BlockLimit, Bus, Cause, Exit, Gate, MemFault, decode_at, run, step, step_decoded};
use sake_cpu::{Cpu, Flags, Reg};

/// 0x1000 から 0x2FFF に読み書きできるメモリがあり、0x3000 から 0x3FFF は読み出しだけできる。
pub(super) struct Ram {
    pub(super) bytes: Vec<u8>,
    pub(super) stores: usize,
    fetches: usize,
}

pub(super) const BASE: u32 = 0x1000;
pub(super) const READ_ONLY: u32 = 0x3000;
pub(super) const END: u32 = 0x4000;

impl Ram {
    pub(super) fn new(code: &[u8]) -> Ram {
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

    pub(super) fn u32_at(&self, addr: u32) -> u32 {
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

pub(super) fn fresh() -> Cpu {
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

/// CMPXCHG8B: EDX:EAX が 64 ビットの場所と等しければ ECX:EBX を書いて ZF を立て、上位か下位の一方でも違えば場所の値を
/// EDX:EAX へ読んで ZF を下ろし、場所へは元の値を書く。他のフラグは変えない。LOCK と 0x66 は結果を変えない。
#[test]
fn cmpxchg8b_swaps_or_reads_the_pair_and_changes_only_zf() {
    const AT: u32 = 0x1800;
    const FOUND: [u32; 2] = [0x5566_7788, 0x1122_3344];
    for code in [&[0x0F, 0xC7, 0x0F][..], &[0xF0, 0x0F, 0xC7, 0x0F], &[0x66, 0x0F, 0xC7, 0x0F]] {
        for (low, high) in [(FOUND[0], FOUND[1]), (FOUND[0] ^ 1, FOUND[1]), (FOUND[0], FOUND[1] ^ 0x8000_0000)] {
            for flags in [0, Flags::STATUS] {
                let mut ram = Ram::new(code);
                ram.bytes[0x800..0x804].copy_from_slice(&FOUND[0].to_le_bytes());
                ram.bytes[0x804..0x808].copy_from_slice(&FOUND[1].to_le_bytes());
                let mut cpu = fresh();
                cpu.flags = Flags::from_bits(flags);
                for (reg, value) in [(Reg::Eax, low), (Reg::Edx, high), (Reg::Ebx, 0xBBBB_BBBB), (Reg::Ecx, 0xCCCC_CCCC), (Reg::Edi, AT)] {
                    cpu.set_reg(reg, value);
                }
                step(&mut cpu, &mut ram).unwrap();
                let equal = [low, high] == FOUND;
                let written = if equal { [0xBBBB_BBBB, 0xCCCC_CCCC] } else { FOUND };
                assert_eq!([ram.u32_at(AT), ram.u32_at(AT + 4)], written, "{code:02x?} {low:#x} {high:#x}");
                assert_eq!([cpu.reg(Reg::Eax), cpu.reg(Reg::Edx)], FOUND);
                assert_eq!([cpu.reg(Reg::Ebx), cpu.reg(Reg::Ecx)], [0xBBBB_BBBB, 0xCCCC_CCCC]);
                assert_eq!(cpu.flags.bits() & Flags::STATUS, flags & !Flags::ZF | if equal { Flags::ZF } else { 0 });
                assert_eq!(ram.stores, 1, "違うときも元の値を書く");
            }
        }
    }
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

/// CPUID は実装した命令だけを機能として名乗る: 名乗る FPU (FLD1)・TSC (RDTSC)・CX8 (CMPXCHG8B)・CMOV (CMOVE)・MMX (EMMS)・
/// SSE (MOVAPS) は解読できる。番号 0 は最大の番号 1 と
/// 製造者の名前、拡張の番号 0x80000002 からは CPU の名前、範囲の外の番号は番号 1 と同じ表。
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
    // 拡張の範囲: 最大の番号は 0x80000004、拡張の機能は名乗らず、残りは CPU の名前。
    assert_eq!(run_cpuid(0x8000_0000), [0x8000_0004, 0, 0, 0]);
    assert_eq!(run_cpuid(0x8000_0001), [0, 0, 0, 0]);
    let name: Vec<u8> = [0x8000_0002, 0x8000_0003, 0x8000_0004].into_iter().flat_map(run_cpuid).flat_map(u32::to_le_bytes).collect();
    assert_eq!(name, sake_cpu::exec::cpuid::NAME);
    for leaf in [2, 7, 0x8000_0005, 0x8000_0008, u32::MAX] {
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
}
