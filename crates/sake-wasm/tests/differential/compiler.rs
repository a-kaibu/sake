//! 単体で作ったブロックを、実行の統括が作ったもの、および参照実行器と照合する。

use sake_isa::Operands;
use sake_cpu::Reg;
use sake_cpu::exec::{BlockLimit, Bus, Exit, Gate};
use sake_wasm::abi::{Code, Running, Span, Spans, Sync, Watch};
use sake_wasm::compiler::{Compiler, Passes};
use sake_wasm::dispatch::Loader;

use super::harness::{CODE, DATA, Wasmi, called_like_the_reference, direct, eager, program, same_for};
mod round;
/// 入力の長さと境界を動かして、値だけでなく作用・statepoint と止まる理由まで比べる。
#[test]
fn byte_input_matches_the_lift_from_memory() {
    use sake_ssa::lift::{lift, lift_bytes};

    let bytes = [0x8B, 0x45, 4, 0x03, 0x45, 4, 0x89, 0x45, 8, 0x75, 0xF5];
    for end in 0..=bytes.len() {
        let prefix = &bytes[..end];
        for offset in 0..=bytes.len() {
            let at = CODE.wrapping_add(u32::try_from(offset).unwrap());
            let gate = Some(Gate { first: at, last: at });
            let mut source = sake_harness::Code { base: CODE, bytes: prefix };
            assert_eq!(lift_bytes(CODE, prefix, gate, BlockLimit::MAX), lift(&mut source, CODE, gate, BlockLimit::MAX));
        }
    }
}

/// 最初から最適化する形、走ってから段を上げる形の両方で module と範囲が一致する。
#[test]
fn the_compiler_and_both_runtime_paths_emit_the_same_block() {
    let compiler = Compiler::default();
    for (bytes, sync) in [
        (&[0x01, 0xC8, 0xEB, 0][..], Sync::INTEGER), // add eax,ecx; jmp +0
        (&[0x0F, 0x58, 0xC1, 0xEB, 0], Sync { simd: true, x87: false }), // addps xmm0,xmm1; jmp +0
        (&[0xD9, 0xD0, 0xEB, 0], Sync { simd: false, x87: true }), // fnop; jmp +0
    ] {
        let compiled = compiler.compile(CODE, bytes, None).unwrap();
        assert_eq!(compiled.block.sync, sync);
        assert_eq!(Sync::INTEGER.with(sync).with(Sync::INTEGER), sync);
        let (ram, mut cpu) = program(bytes);
        cpu.set_reg(Reg::Eax, u32::MAX);
        cpu.set_reg(Reg::Ecx, 1);
        cpu.sse.set_mxcsr(0x1FA0).unwrap();
        // 53 ビットの精度 (他の精度の間に作るブロックは 80 ビットの形)。
        cpu.fpu.set_control(0x027F);
        for mut translator in [direct(), eager()] {
            for _ in 0..2 {
                same_for(&mut translator, &ram, cpu, None, 2);
            }
            assert_eq!(translator.block(CODE), Some(&compiled.block));
            assert!(translator.stats().optimized_steps >= 2);
        }
    }
}

/// 設定ごとの module 自体を呼ぶ。定数計算・同じ読み出し・書き込みと、読み出しで失敗したときの
/// 途中の状態の両方を確かめる。別の module や参照実行への切り替えはない。
#[test]
fn every_compiler_pass_selection_matches_the_reference() {
    let bytes = [
        0xB8, 1, 0, 0, 0, 0x83, 0xC0, 2, // mov eax,1; add eax,2
        0x8B, 0x4D, 4, 0x8B, 0x55, 4, // mov ecx,[ebp+4]; mov edx,[ebp+4]
        0x01, 0xC8, 0x89, 0x45, 8, 0xEB, 0, // add eax,ecx; mov [ebp+8],eax; jmp +0
    ];
    let (mut ram, mut cpu) = program(&bytes);
    ram.store(DATA + 4, &u32::MAX.to_le_bytes()).unwrap();
    let mut engine = Wasmi::new().unwrap();
    for bits in 0..8 {
        let passes = Passes { simplify: bits & 1 != 0, dedupe_loads: bits & 2 != 0 };
        let compiler = Compiler::new(passes).with_compact_exits(bits & 4 != 0);
        let bases = [DATA, 0];
        let cpus = bases.map(|base| {
            cpu.set_reg(Reg::Ebp, base);
            cpu
        });
        let exits = each_like_the_reference(&mut engine, compiler, &bytes, &ram, Some(7), cpus, &format!("{passes:?}"));
        for (base, exit) in bases.into_iter().zip(exits) {
            assert_eq!(exit == Exit::Budget, base == DATA, "{passes:?}: {exit:?}");
        }
    }
}

/// `bytes` を `compiler` で翻訳して読み込み、`cpus` の各状態から参照実行と照らす。最適化した段が
/// 全部の命令を進めたことも確かめる。`budget` が無ければブロックの命令の数だけ進める。
fn each_like_the_reference(engine: &mut Wasmi, compiler: Compiler, bytes: &[u8], ram: &super::harness::Ram, budget: Option<u64>, cpus: impl IntoIterator<Item = sake_cpu::Cpu>, what: &str) -> Vec<Exit> {
    let watch = Watch::new(&[(sake_guestmem::Page::of(CODE), ram.generation_of(CODE))]).unwrap();
    let block = compiler.compile(CODE, bytes, None).unwrap().block;
    assert_eq!(block.bytes, u32::try_from(bytes.len()).unwrap(), "{what}");
    wasmparser::Validator::new().validate_all(&block.wasm).unwrap();
    let module = engine.instantiate(&sake_wasm::batch::Batch::of(&[&block.wasm]).unwrap()).unwrap().pop().unwrap();
    let code = Running { span: Spans::one(Span { start: CODE, bytes: block.bytes }), watch };
    let budget = budget.unwrap_or(u64::try_from(block.insts).unwrap());
    let exits = cpus.into_iter().map(|cpu| {
        let (exit, called) = called_like_the_reference(engine, &module, code.clone(), cpu, ram, budget, what);
        assert_eq!(called.optimized_steps, called.steps, "{what}");
        exit
    }).collect();
    engine.release(module);
    exits
}

/// ブロックが移る先を記録するつなぎの表: どの欄も、渡された残りの実行量と状態の記憶の EIP を覚えて Next を返す関数で、
/// このファイルと round の試験が移る先の番地の欄には、その番地の印を置く。
fn recording_links(store: &mut wasmi::Store<(u32, Option<(i64, i32)>)>, state: wasmi::Memory) -> wasmi::Table {
    let record = wasmi::Func::wrap(&mut *store, move |mut cx: wasmi::Caller<'_, (u32, Option<(i64, i32)>)>, budget: i64| -> i32 {
        let at = usize::try_from(sake_wasm::abi::EIP).unwrap();
        let eip = i32::from_le_bytes(state.data(&cx)[at..][..4].try_into().unwrap());
        assert!(cx.data_mut().1.replace((budget, eip)).is_none());
        Code::Next.number()
    });
    for target in (CODE..CODE.strict_add(32)).chain([0, 1, u32::MAX]) {
        let at = usize::try_from(sake_wasm::abi::LINK_TAGS.strict_add(sake_wasm::abi::link_slot(target).strict_mul(4))).unwrap();
        state.data_mut(&mut *store)[at..][..4].copy_from_slice(&target.to_le_bytes());
    }
    let slots = sake_wasm::abi::LINK_SLOTS;
    wasmi::Table::new(store, wasmi::TableType::new(wasmi::RefType::Func, slots, Some(slots)), wasmi::Ref::Func(wasmi::Nullable::Val(record))).unwrap()
}

/// 生の状態の記憶を使う。連結先と遅い読み書きを記録して、誤った出口を参照実行が隠さないようにする。
struct Raw {
    store: wasmi::Store<(u32, Option<(i64, i32)>)>,
    state: wasmi::Memory,
    run: wasmi::TypedFunc<i64, i32>,
}

impl Raw {
    fn new(bytes: &[u8], compact_exits: bool) -> Self {
        let engine = wasmi::Engine::default();
        let mut store = wasmi::Store::new(&engine, (0u32, None));
        let state = wasmi::Memory::new(&mut store, wasmi::MemoryType::new(sake_wasm::abi::STATE_PAGES, None)).unwrap();
        let guest = wasmi::Memory::new(&mut store, wasmi::MemoryType::new(1, None)).unwrap();
        for chunk in guest.data_mut(&mut store).as_chunks_mut::<4>().0.iter_mut().take(sake_guestmem::tlb::TLB_WORDS) {
            chunk.copy_from_slice(&sake_guestmem::tlb::TLB_NEVER.to_le_bytes());
        }
        let mut linker = wasmi::Linker::new(&engine);
        linker.define("env", "state", state).unwrap();
        linker.define("env", "guest", guest).unwrap();
        linker.func_wrap("env", "load", |mut cx: wasmi::Caller<'_, (u32, Option<(i64, i32)>)>, _: i32, _: i32| {
            cx.data_mut().0 = cx.data().0.saturating_add(1);
            1i32
        }).unwrap();
        linker.func_wrap("env", "store", |_: i32, _: i32| 1i32).unwrap();
        linker.define("env", "links", recording_links(&mut store, state)).unwrap();
        linker.func_wrap("env", "flags", |op: i32, a: i32, b: i32, prior: i32| {
            sake_ssa::ir::LazyOp::from_code(op.cast_unsigned()).unwrap().apply(Operands { a: a.cast_unsigned(), b: b.cast_unsigned() }, prior.cast_unsigned()).cast_signed()
        }).unwrap();
        let module = Compiler::default().with_compact_exits(compact_exits).compile(CODE, bytes, None).unwrap();
        let module = wasmi::Module::new(&engine, module.block.wasm).unwrap();
        let run = linker.instantiate_and_start(&mut store, &module).unwrap().get_typed_func(&store, "run").unwrap();
        Self { store, state, run }
    }

    fn call(&mut self, budget: i64) -> i32 {
        self.run.call(&mut self.store, budget).unwrap()
    }

    fn set(&mut self, offset: u32, bytes: &[u8]) {
        self.state.write(&mut self.store, usize::try_from(offset).unwrap(), bytes).unwrap();
    }

    fn snapshot(&self) -> Vec<u8> {
        self.state.data(&self.store)[..sake_wasm::abi::STATE_LEN].to_vec()
    }
}

/// 周を走らせてから同じ状態の頁を使い、TF の出口は前の数、遅延フラグ、XMM を上書きしないことを確認。
#[test]
fn trap_flag_exit_preserves_reused_backing_state() {
    for compact_exits in [false, true] {
        check_trap_flag_exit_preserves_reused_backing_state(compact_exits);
    }
}

fn check_trap_flag_exit_preserves_reused_backing_state(compact_exits: bool) {
    use sake_wasm::abi;
    // movdqu xmm0,xmm1; inc eax; jne -7 (同じブロックへ戻る)。
    let mut raw = Raw::new(&[0xF3, 0x0F, 0x6F, 0xC1, 0x40, 0x75, 0xF9], compact_exits);
    raw.set(abi::MXCSR, &0x1F80u32.to_le_bytes());
    raw.set(abi::XMM + 16, &[0xC3; 16]);
    assert_eq!(raw.call(7), Code::Short.number());
    assert_eq!(&raw.snapshot()[..4], &2u32.to_le_bytes());
    assert_eq!(&raw.snapshot()[usize::try_from(abi::XMM).unwrap()..][..16], &[0xC3; 16]);
    let counter = usize::try_from(abi::OPTIMIZED_STEPS).unwrap();
    assert_eq!(&raw.snapshot()[counter..][..8], &6u64.to_le_bytes());
    for pattern in [0, 0xA5] {
        raw.set(abi::FLAGS, &sake_cpu::Flags::TF.to_le_bytes());
        raw.set(abi::EIP, &0xAABB_CCDD_u32.to_le_bytes());
        raw.set(abi::XMM, &[pattern; 128]);
        let mut expected = raw.snapshot();
        let eip = usize::try_from(abi::EIP).unwrap();
        expected[eip..][..4].copy_from_slice(&CODE.to_le_bytes());
        assert_eq!(raw.call(1), Code::Interpret.number());
        assert_eq!(raw.snapshot(), expected);
        assert_eq!(*raw.store.data(), (0, None));
    }
}

/// EIP は出口で常に書く。失敗・例外・参照実行への道は連結せず、次へ進むときだけ残りの命令数を渡す。
#[test]
fn compiled_exit_eip_and_steps_match_each_exit_kind() {
    for compact_exits in [false, true] {
        check_compiled_exit_eip_and_steps(compact_exits);
        // inc eax; jmp +0: a non-repeating two-instruction module must
        // reject a budget of one without changing the guest or counting.
        let mut raw = Raw::new(&[0x40, 0xEB, 0], compact_exits);
        raw.set(sake_wasm::abi::OPTIMIZED_STEPS, &42u64.to_le_bytes());
        raw.set(sake_wasm::abi::EIP, &0xAABB_CCDD_u32.to_le_bytes());
        raw.set(sake_wasm::abi::REGS, &17u32.to_le_bytes());
        assert_eq!(raw.call(1), Code::Short.number());
        let got = raw.snapshot();
        let eip = usize::try_from(sake_wasm::abi::EIP).unwrap();
        let steps = usize::try_from(sake_wasm::abi::OPTIMIZED_STEPS).unwrap();
        assert_eq!(&got[..4], &17u32.to_le_bytes());
        assert_eq!(&got[eip..][..4], &CODE.to_le_bytes());
        assert_eq!(&got[steps..][..8], &42u64.to_le_bytes());
        assert_eq!(*raw.store.data(), (0, None));
    }
}

fn check_compiled_exit_eip_and_steps(compact_exits: bool) {
    use sake_wasm::abi;
    // 最初の故障、二番目の故障、ゼロ除算、SSE の遅い MXCSR、最後まで実行。
    for (bytes, code, used, pc, loads) in [
        (&[0x8B, 0x00, 0xEB, 0][..], Code::Fault, 0u64, CODE, 1),
        (&[0x40, 0x8B, 0x00, 0xEB, 0], Code::Fault, 1, CODE + 1, 1),
        (&[0x40, 0xF7, 0xF1, 0xEB, 0], Code::Trap, 1, CODE + 1, 0),
        (&[0x40, 0x0F, 0x58, 0xC1, 0xEB, 0], Code::Interpret, 1, CODE + 1, 0),
        (&[0x40, 0xEB, 0], Code::Next, 2, CODE + 3, 0),
    ] {
        let mut raw = Raw::new(bytes, compact_exits);
        raw.set(abi::OPTIMIZED_STEPS, &42u64.to_le_bytes());
        raw.set(abi::EIP, &0xAABB_CCDD_u32.to_le_bytes());
        raw.set(abi::MXCSR, &0x3F80u32.to_le_bytes());
        assert_eq!(raw.call(10), code.number(), "{bytes:02x?}");
        let got = raw.snapshot();
        let eip = usize::try_from(abi::EIP).unwrap();
        let steps = usize::try_from(abi::OPTIMIZED_STEPS).unwrap();
        assert_eq!(&got[eip..][..4], &pc.to_le_bytes());
        assert_eq!(&got[steps..][..8], &42u64.wrapping_add(used).to_le_bytes());
        assert_eq!(raw.store.data().0, loads);
        assert_eq!(raw.store.data().1, (code == Code::Next).then_some((8, pc.cast_signed())));
    }
}

/// SUB/CMP の分岐条件を、X86 参照・両出口形式・生の状態の復元で照合する。
#[test]
fn sub_predicates_keep_flags_and_fault_boundaries() {
    use sake_cpu::Flags;
    let cc = [2, 3, 4, 5, 6, 7, 12, 13, 14, 15];
    let args = [(0, 0), (0, 1), (0, u32::MAX), (0x8000_0000, 1), (0x7fff_ffff, u32::MAX), (0x80, 0x7f), (0x8000, 0x7fff), (0x1035, 0x8935), (0xff00_0080, 0x0000_0080)];
    let mut engine = Wasmi::new().unwrap();
    let run_case = |engine: &mut Wasmi, bytes: &[u8]| {
        let (mut ram, mut cpu) = program(bytes);
        ram.store(DATA + 4, &[13, 29, 0, 0]).unwrap();
        let mut cpus = Vec::new();
        for addr in [0, DATA] {
            cpu.set_reg(Reg::Ebp, addr);
            for (i, (a, c)) in args.into_iter().enumerate() {
                cpu.flags = Flags::from_bits(if i % 2 == 0 { Flags::CF | Flags::SF | Flags::OF } else { Flags::ZF | Flags::PF });
                cpu.set_reg(Reg::Eax, a);
                cpu.set_reg(Reg::Ecx, c);
                cpu.set_reg(Reg::Edx, 0xdead_beef);
                cpus.push(cpu);
            }
        }
        for compact in [false, true] {
            each_like_the_reference(engine, Compiler::default().with_compact_exits(compact), bytes, &ram, None, cpus.iter().copied(), &format!("{bytes:02x?}"));
        }
    };
    for cmp in [&[0x38,0xc8][..], &[0x66,0x39,0xc8], &[0x39,0xc8]] {
        for bit in cc {
            // Compare original A/C, then replace EAX. Jcc, SETcc and memory CMOV must use original flags.
            // Prior store stays visible if a later read faults; even false CMOV reads its source.
            for tail in [&[0xb8,1,0,0,0,0x70 | bit,2][..], &[0xb8,1,0,0,0,0x0f,0x90 | bit,0xc2,0xeb,0], &[0x89,0x44,0x24,0xfc,0x0f,0x40 | bit,0x55,4,0xeb,0]] {
                run_case(&mut engine, &[cmp, tail].concat());
            }
        }
    }
    for code in [
        &[0x7c,2][..], // EFLAGS from block entry
        &[0x39,0xc8,0xf8,0x72,2], // CLC replaces CF
        &[0x39,0xc8,0x9e,0x74,2], // SAHF replaces ZF while keeping OF
        &[0x39,0xc8,0x48,0x72,2], // DEC retains CF
        &[0x39,0xc8,0x19,0xd2,0x7c,2], // SBB consumes CF, not a plain SUB
        &[0x39,0xc8,0x11,0xd2,0x7c,2], // ADC consumes CF
        &[0x39,0xc8,0x01,0xc8,0x7c,2], // ADD set signed flags
        &[0x39,0xc8,0x78,2], // JS follows the result sign, not signed less-than
        &[0x39,0xc8,0x70,2], // JO follows subtraction overflow
        &[0x39,0xc8,0x7a,2], // JP follows low-byte parity
        &[0x3b,0x45,4,0x7c,2], // memory CMP can fault before Jcc
    ] {
        run_case(&mut engine, code);
    }
}

/// 0 との等値比較は eqz 一つになる。SSA の簡約を有効か無効かにしても、分岐とフラグは参照実行器と一致する。
#[test]
fn equality_to_zero_emits_eqz_and_preserves_the_reference() {
    // test eax,eax; setz al; jmp +0
    let bytes = [0x85, 0xc0, 0x0f, 0x94, 0xc0, 0xeb, 0];
    let (ram, mut cpu) = program(&bytes);
    let mut engine = Wasmi::new().unwrap();
    for simplify in [false, true] {
        let compiler = Compiler::new(Passes { simplify, ..Passes::default() });
        let block = compiler.compile(CODE, &bytes, None).unwrap().block;
        super::harness::assert_eqz(&block.wasm, false);
        let cpus = [0, 1, 0x8000_0000, u32::MAX].map(|value| {
            cpu.set_reg(Reg::Eax, value);
            cpu
        });
        each_like_the_reference(&mut engine, compiler, &bytes, &ram, None, cpus, "zero comparison");
    }
}
