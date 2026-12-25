//! バイト列からのコンパイラ単体試験。実行器・メモリ・プロセス・時刻に依存しない。

use sake_wasm::compiler::{BlockLimit, Compiler, Error, Gate, Passes, Stop};

const START: u32 = 0x1000;

#[test]
fn the_compiler_reports_why_it_has_no_block() {
    let compiler = Compiler::default();
    // 空、途中で切れた mov、無効な LOCK、解読しない 3DNow! (CPUID が示さない)、途中で切れた MMX、接頭辞だけで長さを使い切る命令。
    for bytes in [&[][..], &[0xB8, 1], &[0xF0, 0x90], &[0x0F, 0x0F, 0xC1, 0x9E], &[0x0F, 0x6F, 0x44], &[0x66; 15]] {
        assert_eq!(compiler.compile(START, bytes, None), Err(Error::Empty(Stop::Undecodable)));
    }
    let rotate = [0xD1, 0xC0]; // rol eax,1 は解読できるが持ち上げない。
    assert_eq!(compiler.compile(START, &rotate, None), Err(Error::Empty(Stop::Unlifted)));
    let short = compiler.compile(START, &[0x40, 0xB8, 1], None).unwrap();
    let unsupported = compiler.compile(START, &[0x40, 0xD1, 0xC0], None).unwrap();
    assert_eq!((short.stop, unsupported.stop), (Stop::Undecodable, Stop::Unlifted));
    assert_eq!((short.block.bytes, short.block.insts), (1, 1));
    assert_eq!(short.block, unsupported.block);
}

#[test]
fn the_compiler_respects_gate_limit_and_wrapping_addresses() {
    let compiler = Compiler::default();
    let gate = Gate { first: START, last: START + 2 };
    let prefix = compiler.compile(START, &[0x40, 0x41], Some(gate)).unwrap();
    assert_eq!((prefix.stop, prefix.block.insts, prefix.block.end), (Stop::Gate, 1, START + 1));
    let capped = compiler.compile(START, &[0x40; 65], None).unwrap();
    assert_eq!((capped.stop, capped.block.insts), (Stop::Limit, BlockLimit::MAX.get()));
    for count in [1u16, 8, 16, 32] {
        let short = Compiler::default().with_limit(BlockLimit::new(usize::from(count)).unwrap()).compile(START, &[0x40; 65], None).unwrap();
        assert_eq!((short.stop, short.block.insts), (Stop::Limit, usize::from(count)), "上限 {count}");
    }
    // add eax,ecx; jmp +0。最初の命令の途中で番地が 0 に戻る。分岐の先は読まない。
    let wrapped = compiler.compile(u32::MAX, &[0x01, 0xC8, 0xEB, 0, 0x41], None).unwrap();
    assert_eq!((wrapped.stop, wrapped.block.end, wrapped.block.bytes, wrapped.block.insts), (Stop::Branch, 3, 4, 2));
}

#[test]
fn the_default_compiler_enables_both_optional_passes() {
    let compiler = Compiler::default();
    let all = Passes::default();
    assert!(all.simplify && all.dedupe_loads);
    // mov eax, [ebp+4]; mov ecx, [ebp+4]; jmp +0
    let loads = [0x8B, 0x45, 4, 0x8B, 0x4D, 4, 0xEB, 0];
    let normal = compiler.compile(START, &loads, None).unwrap();
    assert_eq!(normal, Compiler::new(all).compile(START, &loads, None).unwrap());
    assert_eq!((normal.deduped, normal.effects), (true, 1));
    let separate = Compiler::new(Passes { dedupe_loads: false, ..all }).compile(START, &loads, None).unwrap();
    assert_eq!((separate.deduped, separate.effects), (false, 2));
    assert_ne!(normal.block.wasm, separate.block.wasm);
    // mov eax, 1; add eax, 2; jmp +0
    let constants = [0xB8, 1, 0, 0, 0, 0x83, 0xC0, 2, 0xEB, 0];
    let folded = compiler.compile(START, &constants, None).unwrap();
    let raw = Compiler::new(Passes { simplify: false, ..all }).compile(START, &constants, None).unwrap();
    assert!(folded.nodes < raw.nodes);
    assert_ne!(folded.block.wasm, raw.block.wasm);
    for result in [&normal, &separate, &folded, &raw] {
        wasmparser::Validator::new().validate_all(&result.block.wasm).unwrap();
    }
    assert_eq!(normal, compiler.compile(START, &loads, None).unwrap());
}


/// 出口の設定は翻訳時にだけ使う。設定を戻せば既定と完全に同じ module になる。
#[test]
fn compact_exits_are_enabled_by_default_and_change_only_the_emission() {
    let bytes = [0x40, 0x8B, 0, 0xEB, 0]; // inc eax; mov eax,[eax]; jmp +0
    let default = Compiler::default().compile(START, &bytes, None).unwrap();
    let compiler = Compiler::default().with_compact_exits(false);
    let mut legacy = compiler.compile(START, &bytes, None).unwrap();
    wasmparser::Validator::new().validate_all(&legacy.block.wasm).unwrap();
    wasmparser::Validator::new().validate_all(&default.block.wasm).unwrap();
    assert!(legacy.block.wasm.len() > default.block.wasm.len());
    legacy.block.wasm.clone_from(&default.block.wasm);
    assert_eq!(legacy, default);
    assert_eq!(compiler.with_compact_exits(true).compile(START, &bytes, None).unwrap(), default);
}

/// 後ろへ戻らない純粋なブロックでは、周の構造を作らず、最後に一度だけ使う値を状態へ直接書く。
#[test]
fn terminal_pure_values_are_inlined_and_acyclic_blocks_have_no_loop() {
    // lea eax, [ecx+4]; jmp +0
    let acyclic = Compiler::default().compile(START, &[0x8D, 0x41, 4, 0xEB, 0], None).unwrap();
    // mov edx,[ebx]; lea eax,[ecx+4]; jmp +0: the terminal arithmetic is
    // not needed by the earlier load's fault statepoint.
    let effectful = Compiler::default().compile(START, &[0x8B, 0x13, 0x8D, 0x41, 4, 0xEB, 0], None).unwrap();
    // inc eax; jmp start
    let cyclic = Compiler::default().compile(START, &[0x40, 0xEB, 0xFD], None).unwrap();
    for (compiled, looping) in [(&acyclic, false), (&effectful, false), (&cyclic, true)] {
        wasmparser::Validator::new().validate_all(&compiled.block.wasm).unwrap();
        let mut has_loop = false;
        let mut direct = false;
        for payload in wasmparser::Parser::new(0).parse_all(&compiled.block.wasm) {
            let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
            let mut reader = body.get_operators_reader().unwrap();
            let mut add = false;
            while !reader.eof() {
                let op = reader.read().unwrap();
                has_loop |= matches!(op, wasmparser::Operator::Loop { .. });
                direct |= add && matches!(op, wasmparser::Operator::I32Store { memarg } if memarg.offset == u64::from(sake_wasm::abi::REGS));
                add = matches!(op, wasmparser::Operator::I32Add);
            }
        }
        assert_eq!(has_loop, looping);
        if !looping {
            assert!(direct);
        }
    }
}

/// Convert both factors within this block. Removing the result guard is intentionally limited to matching scalar widths + MUL.
#[test]
fn only_products_of_two_same_width_integer_conversions_skip_the_scalar_guard() {
    // cvtsi2sd xmm0,eax; cvtsi2sd xmm1,edx; mulsd xmm0,xmm1; jmp +0
    let double = [0xF2, 0x0F, 0x2A, 0xC0, 0xF2, 0x0F, 0x2A, 0xCA, 0xF2, 0x0F, 0x59, 0xC1, 0xEB, 0];
    // cvtsi2ss xmm0,eax; cvtsi2ss xmm1,edx; movaps xmm2,xmm1; mulss xmm0,xmm2; jmp +0
    let single_copy = [0xF3, 0x0F, 0x2A, 0xC0, 0xF3, 0x0F, 0x2A, 0xCA, 0x0F, 0x28, 0xD1, 0xF3, 0x0F, 0x59, 0xC2, 0xEB, 0];
    // Replacing only the low lane destroys its old origin.
    let overwritten = [0xF3, 0x0F, 0x2A, 0xC0, 0xF3, 0x0F, 0x2A, 0xCA, 0xF3, 0x0F, 0x10, 0xCA, 0xF3, 0x0F, 0x59, 0xC1, 0xEB, 0];
    let mixed_width = [0xF3, 0x0F, 0x2A, 0xC0, 0xF2, 0x0F, 0x2A, 0xCA, 0xF3, 0x0F, 0x59, 0xC1, 0xEB, 0];
    let dividing = [0xF2, 0x0F, 0x2A, 0xC0, 0xF2, 0x0F, 0x2A, 0xCA, 0xF2, 0x0F, 0x5E, 0xC1, 0xEB, 0];
    // A multiplication result is not a fresh conversion of a signed i32.
    let repeated = [0xF3, 0x0F, 0x2A, 0xC0, 0xF3, 0x0F, 0x59, 0xC0, 0xF3, 0x0F, 0x59, 0xC0, 0xF3, 0x0F, 0x59, 0xC0, 0xEB, 0];
    for (code, insts, products, normal_checks) in [
        (&double[..], 4, 1, false),
        (&single_copy[..], 5, 1, false),
        (&overwritten[..], 5, 1, true),
        (&mixed_width[..], 4, 1, true),
        (&dividing[..], 4, 0, true),
        (&repeated[..], 5, 3, true),
        (&double[8..], 2, 1, true), // Input registers have no producer evidence at block entry.
    ] {
        let block = Compiler::default().compile(START, code, None).unwrap();
        assert_eq!((block.stop, block.block.insts), (Stop::Branch, insts));
        let mut normal_guard = false;
        let mut mul = 0u32;
        let mut mxcsr = false;
        for payload in wasmparser::Parser::new(0).parse_all(&block.block.wasm) {
            let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
            let mut reader = body.get_operators_reader().unwrap();
            while !reader.eof() {
                let op = reader.read().unwrap();
                // In these arithmetic-only blocks, float lt is the result's upper bound, not an input guard.
                normal_guard |= matches!(op, wasmparser::Operator::F32Lt | wasmparser::Operator::F64Lt);
                if matches!(op, wasmparser::Operator::F32Mul | wasmparser::Operator::F64Mul) {
                    mul = mul.wrapping_add(1);
                }
                if let wasmparser::Operator::I32Load { memarg } = op
                    && matches!(memarg.target, wasmparser::MemArgTarget::Memory(0))
                    && memarg.offset == u64::from(sake_wasm::abi::MXCSR)
                {
                    mxcsr = true;
                }
            }
        }
        assert_eq!((normal_guard, mul, mxcsr), (normal_checks, products, true), "{code:x?}");
    }
}

/// 入口のフラグと遅い書き込みの結果は、局所変数に残しながらスタックへ渡す。
#[test]
fn entry_flags_and_store_status_use_local_tee() {
    // mov [eax],ecx; jmp +0
    let compiled = Compiler::default().compile(START, &[0x89, 0x08, 0xEB, 0], None).unwrap();
    wasmparser::Validator::new().validate_all(&compiled.block.wasm).unwrap();
    let mut flags = false;
    let mut store = false;
    for payload in wasmparser::Parser::new(0).parse_all(&compiled.block.wasm) {
        let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
        let mut reader = body.get_operators_reader().unwrap();
        let mut previous_tee = false;
        let mut previous_store = false;
        while !reader.eof() {
            let op = reader.read().unwrap();
            let tee = matches!(op, wasmparser::Operator::LocalTee { .. });
            flags |= previous_tee && matches!(op, wasmparser::Operator::I32Const { value } if value.cast_unsigned() == sake_cpu::Flags::TF);
            store |= previous_store && tee;
            previous_tee = tee;
            previous_store = matches!(op, wasmparser::Operator::Call { function_index } if function_index == sake_wasm::abi::Import::Store.index());
        }
    }
    assert!(flags && store);
}
