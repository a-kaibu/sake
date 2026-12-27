//! 手で書いたプログラムの速い経路の試験。

use sake_guestmem::tlb::TLB_NEVER;
use crate::harness::{CODE, Case, DATA, Jit, eager};
use super::{Kept, baseline, compare_counts, program, program_counts};

/// baseline (一度) と、最適化の段 (二度目に上がったブロックで走る)。
pub(super) const TIERS: [(fn() -> Jit, u32); 2] = [(baseline, 1), (eager, 2)];

/// データの配列の 4 バイトを読んで足して書く周 (256 周): 頁ごとに最初の読み出しと書き込みだけが
/// 遅い経路を通る。
pub(super) const SUM: [u8; 24] = [
    0xBE, 0x00, 0x30, 0x00, 0x00, // mov esi, DATA
    0xB9, 0x00, 0x01, 0x00, 0x00, // mov ecx, 256
    0x8B, 0x06, // mov eax, [esi]
    0x83, 0xC0, 0x03, // add eax, 3
    0x89, 0x06, // mov [esi], eax
    0x83, 0xC6, 0x04, // add esi, 4
    0x49, // dec ecx
    0x75, 0xF3, // jnz (mov eax, [esi])
    0xF4, // hlt
];

/// 頁の先頭を読んで書く周 (3 頁)。
pub(super) const PAGES: [u8; 23] = [
    0xBE, 0x00, 0x30, 0x00, 0x00, // mov esi, DATA
    0xB9, 0x03, 0x00, 0x00, 0x00, // mov ecx, 3
    0x8B, 0x06, // mov eax, [esi]
    0x89, 0x06, // mov [esi], eax
    0x03, 0xF5, // add esi, ebp
    0x49, // dec ecx
    0x75, 0xF7, // jnz (mov eax, [esi])
    0xF4, 0x90, 0x90, 0x90, // hlt
];

/// 外れた頁を表に載せるたびに実行器の写しを全て書き直さない (体験版 a3fd は外れるたびに 12 KiB を写していた): 3 頁の
/// 読み出しと書き込みで 6 回外れても、全ての項目を写すのはブロックを呼ぶ前の一度だけ。
#[test]
pub(super) fn a_missed_page_rewrites_only_its_entry() {
    let (ram, mut cpu) = crate::harness::program(&PAGES);
    cpu.set_reg(sake_cpu::Reg::Ebp, 0x1000);
    let first = sake_cpu::decode::decode(&PAGES, CODE).unwrap().op;
    let mut translator = eager();
    let mut kept = None;
    for round in 0..2 {
        // 二度目は、ブロックが翻訳済みで、表は空から始める。
        if let Some(kept) = &mut kept {
            let Kept { table, .. } = kept;
            table.entries_mut().fill([TLB_NEVER; 3]);
            table.2.set(0);
        }
        let case = Case { ram: ram.clone(), cpu, gate: None, budget: 100, first };
        let counts = compare_counts(0, case, 1, &mut translator, &mut kept).unwrap();
        assert_eq!((counts.reference, counts.slow), (6, 6));
        if round == 1 {
            assert_eq!(kept.as_ref().unwrap().table.2.get(), 1);
        }
    }
}

/// 頁の境を跨いで 2 バイトと 1 バイトを読み書きする周 (32 周、0x3FF0 から 1 バイトずつ進む):
/// 頁を跨ぐ 2 バイトのアクセス (0x3FFF) は遅い経路を通り、それ以外は当たる。
pub(super) const STRADDLE: [u8; 23] = [
    0xBE, 0xF0, 0x3F, 0x00, 0x00, // mov esi, 0x3FF0
    0xB9, 0x20, 0x00, 0x00, 0x00, // mov ecx, 32
    0x66, 0x83, 0x06, 0x01, // add word [esi], 1
    0x80, 0x46, 0x01, 0x05, // add byte [esi+1], 5
    0x46, // inc esi
    0x49, // dec ecx
    0x75, 0xF4, // jnz (add word [esi], 1)
    0xF4, // hlt
];

/// 周の中の 4 バイトの読み書きは、baseline でも最適化の段でも、ほとんど全て速い経路で当たる。
#[test]
pub(super) fn a_loop_over_data_takes_the_fast_path() {
    for (make, rounds) in TIERS {
        let (reference, slow) = program(&SUM, 2000, rounds, make);
        assert_eq!(reference, 512);
        assert!(slow <= 4, "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
    }
}

/// データの配列の 8 バイトを XMM へ読み、同じ頁の 2048 バイト先へ書く周 (256 周)。
pub(super) const SSE_COPY: [u8; 29] = [
    0xBE, 0x00, 0x30, 0x00, 0x00, // mov esi, DATA
    0xB9, 0x00, 0x01, 0x00, 0x00, // mov ecx, 256
    0xF2, 0x0F, 0x10, 0x06, // movsd xmm0, [esi]
    0xF2, 0x0F, 0x11, 0x86, 0x00, 0x08, 0x00, 0x00, // movsd [esi+2048], xmm0
    0x83, 0xC6, 0x08, // add esi, 8
    0x49, // dec ecx
    0x75, 0xEE, // jnz (movsd xmm0, [esi])
    0xF4, // hlt
];

/// 周の中の SSE の 8 バイトの読み書き (広い読み書き) も、最適化の段では頁ごとに最初の一回だけが遅い経路を通る
/// (遅い経路で答えた 8・16 バイトのアクセスの頁も表に載る: abi::fills)。
#[test]
pub(super) fn an_sse_loop_over_data_takes_the_fast_path() {
    let (reference, slow) = program(&SSE_COPY, 4000, 2, eager);
    assert_eq!(reference, 512);
    assert!(slow <= 4, "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");

    // 128 iterations of a 16-byte MOVUPS copy. Source and destination
    // cover distinct halves of the same page, so the fast path
    // must transfer exactly the same bytes as the reference.
    let vector_copy = [
        0xBE, 0x00, 0x30, 0x00, 0x00, // mov esi, DATA
        0xB9, 0x80, 0x00, 0x00, 0x00, // mov ecx, 128
        0x0F, 0x10, 0x06, // movups xmm0, [esi]
        0x0F, 0x11, 0x86, 0x00, 0x08, 0x00, 0x00, // movups [esi+2048], xmm0
        0x83, 0xC6, 0x10, // add esi, 16
        0x49, // dec ecx
        0x75, 0xF0, // jnz
        0xF4,
    ];
    let (reference, slow) = program(&vector_copy, 4000, 2, eager);
    assert_eq!(reference, 256);
    assert!(slow <= 4, "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
}

/// 1・2 バイトの読み書きも当たり、頁を跨ぐ 2 バイトのアクセスは遅い経路で正しく答える。
#[test]
pub(super) fn byte_and_word_accesses_take_the_fast_path_except_across_pages() {
    for (make, rounds) in TIERS {
        let (reference, slow) = program(&STRADDLE, 2000, rounds, make);
        assert_eq!(reference, 128);
        assert!((2..=12).contains(&slow), "参照実行器の読み書き {reference} 回のうち、遅い経路へ {slow} 回");
    }
}

/// 定数番地でも表の印を毎回確かめる。頁内なら速い経路が当たり、
/// 頁を跨ぐアクセスや番地空間の端の失敗は遅い経路で参照実行器と一致する。
#[test]
pub(super) fn constant_page_addresses_keep_fast_path_hit_and_fault_semantics() {
    for (addr, crosses) in [(DATA + 0x10, false), (DATA + 0xFFF, true), (u32::MAX - 1, true)] {
        // mov ecx,32; add dword [addr],1; dec ecx; jnz add; hlt
        let mut code = vec![0xB9, 32, 0, 0, 0, 0x83, 0x05];
        code.extend(addr.to_le_bytes());
        code.extend([1, 0x49, 0x75, 0xF6, 0xF4]);
        let (reference, slow) = program(&code, 200, 2, eager);
        if addr == u32::MAX - 1 {
            assert!(reference > 0 && slow > 0);
        } else {
            assert_eq!(reference, 64);
            if crosses {
                assert_eq!(slow, reference);
            } else {
                assert!(slow <= 2);
            }
        }
    }
}

/// 自分の命令のバイトを読み (表に読み出しの側が載る)、次の命令の即値を書き換える。
pub(super) const PATCH: [u8; 15] = [
    0xA0, 0x0D, 0x10, 0x00, 0x00, // mov al, [CODE + 13]
    0x04, 0x07, // add al, 7
    0xA2, 0x0D, 0x10, 0x00, 0x00, // mov [CODE + 13], al
    0xB3, 0x00, // mov bl, 0 (即値は CODE + 13)
    0xF4, // hlt
];

/// 翻訳したコードの頁は、読み出しの側が表に載っていても、書き込みは遅い経路を通る: 書き換えた
/// 即値を次の命令が使う。
#[test]
pub(super) fn a_write_to_code_read_through_the_table_takes_the_slow_path() {
    for (make, rounds) in TIERS {
        let counts = program_counts(&PATCH, 100, rounds, make);
        assert_eq!((counts.reference, counts.stores), (2, 1), "書き込みは遅い経路で答える");
    }
}
