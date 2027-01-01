//! 参照実行器の契約: 失敗した命令は状態を変えない、境界と実行量で止まる、二種類の命令の失敗を区別する。
//! 値の意味は checks/x86-oracle/tests/x64.rs が実機と比べて確かめる。

// 補助の関数も試験の一部として、試験に許した書き方 (unwrap・添字) を使う。
#[cfg(test)]
mod contract {
use sake_cpu::Flags;
use sake_cpu::f80::Exceptions;
use sake_cpu::segmented::SegReg;
use sake_cpu::sse::Mxcsr;
use sake_harness::Flat;
use sake_isa::{Access, Addr64, Cause, Gate, MemFault};
use sake_x64::exec::{Decoded, Exit, Ran, completed, run, run_remembering, step};
use sake_x64::inst::Trap;
use sake_x64::{Cpu, High, Reg, XmmReg};

/// 4 GiB より上に、読み書きできる 0x2000 バイトと、読み出しだけできる 0x1000 バイトを置く。
const BASE: u64 = 0x7_0000_1000;
const READ_ONLY: u64 = BASE + 0x2000;
const END: u64 = BASE + 0x3000;
const STACK: u64 = BASE + 0x1000;
/// 正準でない番地。
const HOLE: u64 = 1 << 47;

/// 先頭に命令 `code` を置いたメモリ。
fn memory(code: &[u8]) -> Flat {
    let mut bytes = vec![0; usize::try_from(END - BASE).unwrap()];
    bytes[..code.len()].copy_from_slice(code);
    Flat { base: BASE, read_only: READ_ONLY, bytes }
}

fn u64_at(ram: &Flat, addr: u64) -> u64 {
    u64::from_le_bytes(ram.bytes[ram.offset(addr).unwrap()..][..8].try_into().unwrap())
}

fn fresh() -> Cpu {
    let mut cpu = Cpu::new(BASE);
    cpu.set_reg(Reg::Rsp, STACK);
    cpu
}

const fn fault(addr: u64, access: Access, cause: Cause) -> Exit {
    Exit::Fault(MemFault { addr: Addr64::new(addr), access, cause })
}

/// 止まった命令は、レジスタ・フラグ・RIP・メモリのどれも変えず、完了した数に入らない。
#[test]
fn a_refused_instruction_changes_nothing() {
    let cases: [(&[u8], u64, Exit); 9] = [
        // add [rax], rcx: 読むだけの頁、無い頁、頁の境、正準でない番地。
        (&[0x48, 0x01, 0x08], READ_ONLY, fault(READ_ONLY, Access::Write, Cause::Protection)),
        (&[0x48, 0x01, 0x08], END, fault(END, Access::Write, Cause::NotPresent)),
        (&[0x48, 0x01, 0x08], READ_ONLY - 4, fault(READ_ONLY, Access::Write, Cause::Protection)),
        // 二つ目の頁が無くても、一つ目の読むだけの頁への書き込みを先に報せる。
        (&[0x48, 0x01, 0x08], END - 4, fault(END - 4, Access::Write, Cause::Protection)),
        (&[0x48, 0x01, 0x08], HOLE - 4, Exit::Trap(Trap::Protection)),
        // div qword [rax]; push [rax]; lock cmpxchg16b [rax] (16 の倍数でない); hlt
        (&[0x48, 0xF7, 0x30], BASE + 0x800, Exit::Trap(Trap::DivideError(sake_cpu::alu::DivideError::ByZero))),
        (&[0xFF, 0x30], END, fault(END, Access::Read, Cause::NotPresent)),
        (&[0xF0, 0x48, 0x0F, 0xC7, 0x08], BASE + 0x808, Exit::Trap(Trap::Protection)),
        (&[0xF4], 0, Exit::Trap(Trap::Privileged)),
    ];
    for (code, rax, want) in cases {
        let mut ram = memory(code);
        let before_bytes = ram.bytes.clone();
        let mut cpu = fresh();
        cpu.set_reg(Reg::Rax, rax);
        let before = cpu;
        assert_eq!(step(&mut cpu, &mut ram), Err(want), "{code:02x?}");
        assert_eq!((cpu, completed(want)), (before, 0), "{code:02x?}");
        assert!(ram.bytes == before_bytes, "{code:02x?}");
    }
}

/// 正準でない番地への CALL は、実機と同じく戻る番地を積んでから止まる。レジスタは変わらない。
#[test]
fn a_call_to_a_hole_leaves_the_return_address_on_the_stack() {
    let mut ram = memory(&[0xFF, 0xD0]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Rax, HOLE);
    let before = cpu;
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::Protection)));
    assert_eq!(cpu, before);
    assert_eq!(u64_at(&ram, STACK - 8), BASE + 2);
}

/// 隠していない SSE の例外は、MXCSR のフラグだけを立てて止まる。隠していれば、結果を書いてフラグを立てる。
#[test]
fn an_unmasked_simd_exception_only_raises_its_flag() {
    // divsd xmm8, xmm9 (1 / 0)
    let code = [0xF2, 0x45, 0x0F, 0x5E, 0xC1];
    let (dst, src) = (XmmReg::from_bits(8), XmmReg::from_bits(9));
    let mut cpu = fresh();
    cpu.set_xmm(dst, u128::from(1.0f64.to_bits()));
    let mut masked = cpu;
    cpu.mxcsr = Mxcsr::from_bits(0x1F80 & !0x200);
    let mut want = cpu;
    want.mxcsr = Mxcsr::from_bits(0x1F84 & !0x200);
    let exit = Exit::Trap(Trap::SimdError(Exceptions::ZERO_DIVIDE));
    assert_eq!(step(&mut cpu, &mut memory(&code)), Err(exit));
    assert_eq!((cpu, completed(exit)), (want, 0));
    assert!(step(&mut masked, &mut memory(&code)).is_ok());
    assert_eq!((masked.xmm(dst), masked.xmm(src), masked.mxcsr), (u128::from(f64::INFINITY.to_bits()), 0, Mxcsr::from_bits(0x1F84)));
}

/// x87 の例外は、次の待つ命令で #MF になる。FIP と FDP は 64 ビットの番地で残り、環境の 32 ビットの形はその下の半分だけを書く。
#[test]
fn an_unmasked_x87_exception_waits_with_wide_pointers() {
    // fldcw [rax]; fld1; fdiv dword [rax + 4] (1 / 0); fwait; fnstenv [rax + 8]
    let mut ram = memory(&[0xD9, 0x28, 0xD9, 0xE8, 0xD8, 0x70, 0x04, 0x9B, 0xD9, 0x70, 0x08]);
    ram.bytes[0x800..0x802].copy_from_slice(&[0x7B, 0x03]);
    let data = BASE + 0x800;
    let mut cpu = fresh();
    cpu.set_reg(Reg::Rax, data);
    for _ in 0..3 {
        step(&mut cpu, &mut ram).unwrap();
    }
    let half = |value: u64| u32::try_from(value >> 32).unwrap();
    assert!(cpu.fpu.pending());
    assert_eq!(cpu.fpu_high, High { ip: half(BASE), data: half(data) });
    assert_eq!((u64::from(cpu.fpu.last_ip), u64::from(cpu.fpu.last_data)), ((BASE + 4) & 0xFFFF_FFFF, (data + 4) & 0xFFFF_FFFF));
    let before = cpu;
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::FloatError(cpu.fpu.pending_error()))));
    assert_eq!(cpu, before);
    // 待たない FNSTENV は進む。
    cpu.rip += 1;
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!([u64_at(&ram, data + 20), u64_at(&ram, data + 28)].map(|field| field & 0xFFFF_FFFF), [before.fpu.last_ip, before.fpu.last_data].map(u64::from));
}

#[test]
fn unsupported_and_undefined_instructions_are_different() {
    // F3 の無い 0F B8 (JMPE) は扱わない命令、06 (64 ビットでは無い PUSH ES) は定義されていない命令。
    let mut ram = memory(&[0x0F, 0xB8, 0x00]);
    let Err(Exit::Unsupported(found)) = step(&mut fresh(), &mut ram) else { panic!("扱わない命令で止まらない") };
    assert_eq!((found.rip, found.len, &found.bytes[..3]), (BASE, 15, &[0x0F, 0xB8, 0x00][..]));
    assert_eq!(step(&mut fresh(), &mut memory(&[0x06])), Err(Exit::Trap(Trap::InvalidOpcode)));
}

#[test]
fn an_instruction_longer_than_fifteen_bytes_is_refused() {
    let mut code = [0x66; 16];
    code[14] = 0x90;
    assert!(step(&mut fresh(), &mut memory(&code)).is_ok());
    code[14] = 0x66;
    code[15] = 0x90;
    assert_eq!(step(&mut fresh(), &mut memory(&code)), Err(Exit::Trap(Trap::TooLong)));
}

#[test]
fn fetching_past_the_end_of_memory_faults_as_execute() {
    let mut ram = memory(&[]);
    let last = ram.bytes.len() - 1;
    // 最後のバイトが一つで済む命令なら進み、続きの要る命令なら無い頁の失敗。
    ram.bytes[last] = 0x90;
    let mut cpu = fresh();
    cpu.rip = END - 1;
    assert!(step(&mut cpu, &mut ram).is_ok());
    assert_eq!(step(&mut cpu, &mut ram), Err(fault(END, Access::Execute, Cause::NotPresent)));
    ram.bytes[last] = 0xE8;
    cpu.rip = END - 1;
    assert_eq!(step(&mut cpu, &mut ram), Err(fault(END, Access::Execute, Cause::NotPresent)));
    cpu.rip = HOLE;
    assert_eq!(step(&mut cpu, &mut ram), Err(Exit::Trap(Trap::Protection)));
}

/// REPNE SCASB は一回ずつ進み、フラグは繰り返しが終わる一回でだけ変わる。
#[test]
fn a_rep_instruction_runs_one_element_per_step() {
    let mut ram = memory(&[0xF2, 0xAE]);
    ram.bytes[0x800..0x803].copy_from_slice(&[1, 2, 3]);
    let mut cpu = fresh();
    cpu.set_reg(Reg::Rax, 3);
    cpu.set_reg(Reg::Rcx, 9);
    cpu.set_reg(Reg::Rdi, BASE + 0x800);
    let flags = cpu.flags;
    for done in 1..=2 {
        step(&mut cpu, &mut ram).unwrap();
        assert_eq!((cpu.rip, cpu.reg(Reg::Rcx), cpu.reg(Reg::Rdi), cpu.flags), (BASE, 9 - done, BASE + 0x800 + done, flags));
    }
    step(&mut cpu, &mut ram).unwrap();
    assert_eq!((cpu.rip, cpu.reg(Reg::Rcx), cpu.reg(Reg::Rdi)), (BASE + 2, 6, BASE + 0x803));
    assert!(cpu.flags.any(Flags::ZF));
}

/// セグメントレジスタへの MOV と POP は、状態を変えずに止まり、OS が終えると次の命令へ進む。
#[test]
fn a_segment_load_stops_before_the_instruction_and_is_finished_outside() {
    // mov fs, eax; pop gs; mov ss, eax
    for (code, dst, popped) in [(&[0x8E, 0xE0][..], SegReg::Fs, 0), (&[0x0F, 0xA9], SegReg::Gs, 8), (&[0x8E, 0xD0], SegReg::Ss, 0)] {
        let mut ram = memory(code);
        let mut cpu = fresh();
        cpu.set_segment_base(SegReg::Fs, 0x1000);
        cpu.set_segment_base(SegReg::Gs, 0x2000);
        assert_eq!((cpu.selectors.get(SegReg::Fs), cpu.selectors.get(SegReg::Gs), cpu.gs_base), (0, 0, 0x2000));
        cpu.set_reg(Reg::Rsp, STACK - 8);
        ram.bytes[usize::try_from(STACK - 8 - BASE).unwrap()] = 0x2B;
        cpu.set_reg(Reg::Rax, 0x2B);
        cpu.flags = cpu.flags.popped(cpu.flags.bits() | Flags::TF);
        let before = cpu;
        let Err(Exit::LoadSegment(load)) = step(&mut cpu, &mut ram) else { panic!("{code:02x?}") };
        assert_eq!((cpu, completed(Exit::LoadSegment(load))), (before, 0));
        assert_eq!((load.register(), load.selector()), (dst, 0x2B));
        assert_eq!(cpu.load_segment(load), (dst != SegReg::Ss).then_some(Trap::SingleStep));
        assert_eq!((cpu.selectors.get(dst), cpu.rip, cpu.reg(Reg::Rsp)), (0x2B, BASE + u64::try_from(code.len()).unwrap(), STACK - 8 + popped));
        assert_eq!(cpu.fs_base, if dst == SegReg::Fs { 0 } else { 0x1000 });
        assert_eq!(cpu.gs_base, if dst == SegReg::Gs { 0 } else { 0x2000 });
    }
}

#[test]
fn running_stops_at_the_gate_and_the_budget() {
    // inc rax を三つ
    let code = [0x48, 0xFF, 0xC0, 0x48, 0xFF, 0xC0, 0x48, 0xFF, 0xC0];
    let at = Addr64::new(BASE + 6);
    let gate = Some(Gate { first: at, last: at });
    let mut cpu = fresh();
    assert_eq!(run(&mut cpu, &mut memory(&code), gate, 1), Ran { exit: Exit::Budget, steps: 1 });
    assert_eq!(run(&mut cpu, &mut memory(&code), gate, 9), Ran { exit: Exit::Gate(at), steps: 1 });
    // 境界は実行量より先に調べる。
    assert_eq!(run(&mut cpu, &mut memory(&code), gate, 0), Ran { exit: Exit::Gate(at), steps: 0 });
    assert_eq!((cpu.rip, cpu.reg(Reg::Rax)), (BASE + 6, 2));
}

/// SYSCALL は完了して止まる: RCX に次の番地、R11 に RFLAGS。止まった命令も完了した数に入る。
#[test]
fn a_system_call_stops_after_the_instruction() {
    let mut cpu = fresh();
    cpu.set_reg(Reg::Rax, 60);
    let flags = cpu.flags;
    assert_eq!(run(&mut cpu, &mut memory(&[0x0F, 0x05]), None, 5), Ran { exit: Exit::Syscall, steps: 1 });
    assert_eq!((cpu.rip, cpu.reg(Reg::Rcx), cpu.reg(Reg::R11)), (BASE + 2, BASE + 2, u64::from(flags.pushed())));
    assert_eq!(cpu.reg(Reg::Rax), 60);
}

/// 覚えを持ち続けても、覚え無しと同じに進む。同じ番地の命令を書き換えた後も。
#[test]
fn remembering_runs_as_without() {
    // inc rax; inc rax / dec rax; inc rcx / hlt
    let codes: [&[u8]; 3] = [&[0x48, 0xFF, 0xC0, 0x48, 0xFF, 0xC0], &[0x48, 0xFF, 0xC8, 0x48, 0xFF, 0xC1], &[0xF4]];
    let mut decoded = Decoded::default();
    let (mut plain, mut remembered) = (fresh(), fresh());
    for code in codes.iter().chain(&codes) {
        (plain.rip, remembered.rip) = (BASE, BASE);
        let ran = run(&mut plain, &mut memory(code), None, 2);
        assert_eq!(run_remembering(&mut remembered, &mut memory(code), None, 2, &mut decoded), ran);
        assert_eq!(remembered, plain);
    }
}

proptest::proptest! {
    /// 同じ覚えで続けて動かすどんなバイト列も、覚え無しと同じに止まる。
    #[test]
    fn remembering_matches_plain_on_any_bytes(codes in proptest::collection::vec(proptest::collection::vec(proptest::prelude::any::<u8>(), 1..24), 1..6)) {
        let mut decoded = Decoded::default();
        for code in &codes {
            let (mut plain, mut remembered) = (fresh(), fresh());
            let (mut left, mut right) = (memory(code), memory(code));
            let ran = run(&mut plain, &mut left, None, 8);
            proptest::prop_assert_eq!(run_remembering(&mut remembered, &mut right, None, 8, &mut decoded), ran);
            proptest::prop_assert_eq!(remembered, plain);
            proptest::prop_assert_eq!(right.bytes, left.bytes);
        }
    }
}

proptest::proptest! {
    /// OS が基底を与えるとセレクタは空になり、読み込みを終えると基底は 0 になる。他のセグメントは変わらない。
    #[test]
    fn a_segment_keeps_either_a_base_or_a_selector(base in proptest::prelude::any::<u64>(), selector in proptest::prelude::any::<u16>()) {
        let mut ram = memory(&[0x8E, 0xE8]);
        let mut cpu = fresh();
        cpu.set_segment_base(SegReg::Gs, base);
        proptest::prop_assert_eq!((cpu.gs_base, cpu.selectors.get(SegReg::Gs), cpu.selectors.get(SegReg::Fs)), (base, 0, 0x53));
        cpu.set_reg(Reg::Rax, u64::from(selector));
        let Err(Exit::LoadSegment(load)) = step(&mut cpu, &mut ram) else { panic!("mov gs, eax") };
        proptest::prop_assert_eq!(cpu.load_segment(load), None);
        proptest::prop_assert_eq!((cpu.gs_base, cpu.selectors.get(SegReg::Gs), cpu.rip), (0, selector, BASE + 2));
    }
}
}
