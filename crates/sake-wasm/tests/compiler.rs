//! バイト列からのコンパイラ単体試験。実行器・メモリ・プロセス・時刻に依存しない。

use sake_wasm::compiler::{Compiler, Error, Gate, Passes, Stop};

const START: u32 = 0x1000;

#[test]
fn the_compiler_reports_why_it_has_no_block() {
    let compiler = Compiler::default();
    // 空、途中で切れた mov、無効な LOCK、解読しない MMX、接頭辞だけで長さを使い切る命令。
    for bytes in [&[][..], &[0xB8, 1], &[0xF0, 0x90], &[0x0F, 0x6F, 7], &[0x66; 15]] {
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
    assert_eq!((capped.stop, capped.block.insts), (Stop::Limit, sake_ssa::lift::LIMIT));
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
