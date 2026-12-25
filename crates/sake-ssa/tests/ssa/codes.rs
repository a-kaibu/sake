//! SMT の問いで作用を区別する番号の試験。

use sake_cpu::exec::BlockLimit;
use sake_ssa::lift::lift;
use sake_ssa::smt::outcome;

use super::harness::{CODE, case};

/// 128 ビットの演算の番号は、欄ごとの整数の演算・詰め込みと変換の全てで違う (同じなら、一方をもう一方に取り違えた書き換えを
/// 翻訳の検証が見逃す)。32・64 ビットの欄の並べ替えは欄の移動、CVTDQ2PD とスカラーの変換は別の作用なので数えない。
#[test]
fn vector_codes_tell_every_operation_apart() {
    let integers = sake_harness::SSE_INTEGER.map(|opcode| (0x66u8, opcode));
    let mut codes = std::collections::BTreeMap::new();
    let mut moved = Vec::new();
    for (prefix, opcode) in integers.into_iter().chain(sake_harness::SSE_CONVERSIONS) {
        let mut ram = case(0, 1).ram;
        // 命令 xmm0, xmm1; ret
        let code: Vec<u8> = core::iter::once(prefix).filter(|prefix| *prefix != 0).chain([0x0F, opcode, 0xC1, 0xC3]).collect();
        ram.bytes[..code.len()].copy_from_slice(&code);
        let block = lift(&mut ram, CODE, None, BlockLimit::MAX);
        let query = outcome(&block, &block).unwrap();
        let Some((_, rest)) = query.split_once("(vl0 #x") else {
            moved.push((prefix, opcode));
            continue;
        };
        if let Some(other) = codes.insert(rest[..4].to_owned(), (prefix, opcode)) {
            panic!("{other:02x?} と {:02x?} の番号が同じ", (prefix, opcode));
        }
    }
    assert_eq!(moved, [(0x66, 0x62), (0x66, 0x6A), (0x66, 0x6C), (0x66, 0x6D), (0xF3, 0x5A), (0xF2, 0x5A), (0xF3, 0xE6)]);
    assert_eq!(codes.len(), 48);
}
