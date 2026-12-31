//! 生成した module の形の試験。

use sake_cpu::exec::BlockLimit;

/// `nop; inc eax; dec ecx; jnz 先頭; hlt`。
pub(super) const KEEPS_EBX: [u8; 6] = [0x90, 0x40, 0x49, 0x75, 0xFB, 0xF4];

/// 最適化の段の module が状態の記憶の欄 `offset` を (読む, 書く) 回数 (i32.load・i32.store の数)。
pub(super) fn accesses(wasm: &[u8], offset: u32) -> (usize, usize) {
    let (mut loads, mut stores) = (0usize, 0usize);
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        let wasmparser::Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
        let mut reader = body.get_operators_reader().unwrap();
        while !reader.eof() {
            let operator = reader.read().unwrap();
            let (count, memarg) = if let wasmparser::Operator::I32Load { memarg } = operator {
                (&mut loads, memarg)
            } else if let wasmparser::Operator::I32Store { memarg } = operator {
                (&mut stores, memarg)
            } else {
                continue;
            };
            if memarg.offset == u64::from(offset) && matches!(memarg.target, wasmparser::MemArgTarget::Memory(0)) {
                *count = count.wrapping_add(1);
            }
        }
    }
    (loads, stores)
}

/// 命令の列 `code` を CODE に置いて持ち上げ、簡約し、最適化の段の module にする。
pub(super) fn tier_module(code: &[u8]) -> Vec<u8> {
    let mut ram = crate::harness::Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    let block = sake_ssa::simplify::simplify(&sake_ssa::lift::lift(&mut ram, crate::harness::CODE, None, BlockLimit::MAX));
    sake_wasm::tier::module(&sake_wasm::head::Head::new(sake_wasm::head::Imports::Memory), &block).unwrap()
}

/// 反復の判定と出口の計数・連結で、完了した一周の命令数を重ねて足さない。
#[test]
fn a_completed_round_is_counted_once() {
    use wasmparser::{Operator, Parser, Payload};
    for (bytes, count) in [
        (&[0x49, 0x75, 0xFD][..], 2), // dec ecx; jnz 先頭
        (&[0x40, 0xEB, 0xFD], 2),     // inc eax; jmp 先頭
        (&[0xFF, 0xE0], 1),           // jmp eax
        (&[0xC9, 0xC3], 2),           // leave; ret
    ] {
        let wasm = tier_module(bytes);
        let mut additions = 0;
        for payload in Parser::new(0).parse_all(&wasm) {
            let Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
            let mut length = false;
            for op in body.get_operators_reader().unwrap() {
                let op = op.unwrap();
                if length && matches!(op, Operator::I64Add) {
                    additions += 1;
                }
                length = matches!(op, Operator::I64Const { value } if value == count);
            }
        }
        assert_eq!(additions, 1, "{bytes:02x?}");
    }
}

/// 繰り返しが入口の値のまま残すレジスタ (`nop; inc eax; dec ecx; jnz 先頭` の EBX) は、どの抜け道でも
/// 記憶へ書き戻さない。変えるレジスタ (EAX・ECX) と、EFLAGS の `dec` の作り方 (LAZY_OP・LAZY_A・LAZY_B) は
/// 周の終わりで共用する出口に一度だけ書く。TF や実行量不足で一度も走らなければ書かない。周を繰り返すときは
/// 記憶へ書かない (局所変数に持つ)。
#[test]
pub(super) fn registers_the_loop_keeps_are_not_written_back() {
    let wasm = tier_module(&KEEPS_EBX);
    let slot = |reg: sake_cpu::Reg| sake_wasm::abi::REGS.wrapping_add(reg.number().wrapping_mul(4));
    for kept in [sake_cpu::Reg::Ebx, sake_cpu::Reg::Edx, sake_cpu::Reg::Esp, sake_cpu::Reg::Ebp, sake_cpu::Reg::Esi, sake_cpu::Reg::Edi] {
        assert_eq!(accesses(&wasm, slot(kept)).1, 0, "{kept:?}");
    }
    for changed in [slot(sake_cpu::Reg::Eax), slot(sake_cpu::Reg::Ecx)] {
        assert_eq!(accesses(&wasm, changed).1, 1, "{changed}");
    }
    for lazy in [sake_wasm::abi::LAZY_OP, sake_wasm::abi::LAZY_A, sake_wasm::abi::LAZY_B] {
        assert_eq!(accesses(&wasm, lazy).1, 1, "{lazy}");
    }
}

/// 読み書きが三つのブロック (`mov eax, [esi+8]; add eax, [esi+12]; mov [edi+4], eax; jmp`) は、速い経路の
/// 表の先頭と領域の先頭を入口で一度だけ読む (アクセスごとに状態の記憶から読み直さない)。
#[test]
pub(super) fn the_fast_path_bases_are_read_once_per_block() {
    let wasm = tier_module(&[0x8B, 0x46, 0x08, 0x03, 0x46, 0x0C, 0x89, 0x47, 0x04, 0xEB, 0x10]);
    for offset in [sake_wasm::abi::TLB_BASE, sake_wasm::abi::REGION_BASE] {
        assert_eq!(accesses(&wasm, offset).0, 1, "{offset}");
    }
}

/// 同じ番地へ続けて読み書きするとき、二回目は速い経路の表の項目を探し直さない (ページ番号の shift は一度)。
#[test]
fn repeated_accesses_to_one_address_reuse_the_tlb_entry() {
    let shifts = |code: &[u8]| {
        let wasm = tier_module(code);
        let mut count = 0usize;
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            let wasmparser::Payload::CodeSectionEntry(entry) = payload.unwrap() else { continue };
            for op in entry.get_operators_reader().unwrap() {
                count += usize::from(matches!(op.unwrap(), wasmparser::Operator::I32ShrU { .. }));
            }
        }
        count
    };
    // mov eax, [esi]; jmp 先へ / mov eax, [esi]; mov [esi], eax; jmp 先へ / mov eax, [esi]; mov [edi], eax; jmp 先へ
    let one = shifts(&[0x8B, 0x06, 0xEB, 0x10]);
    assert_eq!(shifts(&[0x8B, 0x06, 0x89, 0x06, 0xEB, 0x10]), one);
    assert_eq!(shifts(&[0x8B, 0x06, 0x89, 0x07, 0xEB, 0x10]), one.saturating_add(1));
}

/// 読み書きの速い経路は、頁に載っているかと頁を跨がないかを一度の比較で確かめる (アクセスごとの分岐は一つ)。
#[test]
pub(super) fn an_access_compares_its_page_once() {
    let count = |code: &[u8]| {
        let wasm = tier_module(code);
        let mut branches = 0u32;
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            let wasmparser::Payload::CodeSectionEntry(entry) = payload.unwrap() else { continue };
            for op in entry.get_operators_reader().unwrap() {
                branches += u32::from(matches!(op.unwrap(), wasmparser::Operator::BrIf { .. }));
            }
        }
        branches
    };
    // jmp だけ; mov eax, [esi+8]; mov ax, [esi+8]; mov al, [esi+8]; mov [edi+4], eax; movsd [edi], xmm0
    let none = count(&[0xEB, 0x10]);
    for access in [&[0x8Bu8, 0x46, 0x08][..], &[0x66, 0x8B, 0x46, 0x08], &[0x8A, 0x46, 0x08], &[0x89, 0x47, 0x04], &[0xF2, 0x0F, 0x11, 0x07]] {
        assert_eq!(count(&[access, &[0xEB, 0x10]].concat()), none + 1, "{access:x?}");
    }
}

/// 直接分岐の行き先は反復中には要らない。次の番地を作る select は、戻る br の後の出口にだけ置く。
#[test]
fn a_loop_selects_its_next_address_only_on_exit() {
    use wasmparser::{Operator, Parser, Payload};
    for bytes in [
        &[0x49, 0x75, 0xFD][..], // dec ecx; jnz
        &[0x49, 0x74, 0xFD], // dec ecx; jz
        &[0x39, 0xC8, 0x72, 0xFC], // cmp eax,ecx; jb
    ] {
        let wasm = tier_module(bytes);
        let (mut back, mut choices) = (false, 0usize);
        for payload in Parser::new(0).parse_all(&wasm) {
            let Payload::CodeSectionEntry(body) = payload.unwrap() else { continue };
            for op in body.get_operators_reader().unwrap() {
                let op = op.unwrap();
                back |= matches!(op, Operator::Br { .. });
                if matches!(op, Operator::Select) {
                    assert!(back, "{bytes:02x?}");
                    choices += 1;
                }
            }
        }
        assert_eq!(choices, 1, "{bytes:02x?}");
    }
}
