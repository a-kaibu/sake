//! ブロックの境でフラグの形を持ったまま CF だけを作る領域の試験。

use sake_cpu::Reg;

use super::generator::{Jump, assemble};
use crate::harness::{CODE, direct, program, same_for};

/// 後のブロックが比較の CF だけを読む周 (文字列を舐める形): 境で形を持ったまま CF だけを作っても、どこで出ても
/// 参照実行器と同じフラグになる。
///
/// ```text
/// head: cmp byte [esi], 0x40 (か test byte [esi], 0xff); jz done
/// body: adc edx, 0; inc esi; dec ecx; jnz head
/// done: hlt
/// ```
#[test]
fn a_loop_that_reads_only_the_carry_matches_the_reference() {
    for compare in [vec![0x80, 0x3E, 0x40], vec![0xF6, 0x06, 0xFF]] {
        let code = assemble(&[(compare, Jump::If { cond: 4, to: 2 }), (vec![0x83, 0xD2, 0x00, 0x46, 0x49], Jump::If { cond: 5, to: 0 }), (vec![0x90], Jump::None)]);
        let (ram, mut cpu) = program(&code);
        cpu.set_reg(Reg::Esi, CODE);
        cpu.set_reg(Reg::Ecx, 9);
        let mut translator = direct();
        for budget in 0..=80 {
            same_for(&mut translator, &ram, cpu, None, budget);
        }
        assert!(!translator.block(CODE).unwrap().joined.is_empty(), "領域になっていない");
    }
}
