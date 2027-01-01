//! 周を繰り返すブロックの試験。

use crate::harness::{Jit, eager};
use super::{KEEPS_EBX};

/// `code` を CODE に置き、`start` から実行量 `budget` で、一度目 (最適化の段へ上がる) と二度目 (その段で
/// 走る) のどちらも参照実行器と等しいことを確かめる。統括を返す。
pub(super) fn loop_matches(code: &[u8], start: sake_cpu::Cpu, budget: u64) -> Jit {
    let mut ram = crate::harness::Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(code);
    ram_matches(&ram, start, budget)
}

/// 用意済みの `ram` で `start` から実行量 `budget` を、一度目 (最適化の段へ上がる) と二度目 (その段で走る)
/// のどちらも参照実行器と等しいことを確かめる。統括を返す。
pub(crate) fn ram_matches(ram: &crate::harness::Ram, start: sake_cpu::Cpu, budget: u64) -> Jit {
    let mut translator = eager();
    let (mut cpu, mut memory) = (start, ram.clone());
    let expected = sake_cpu::exec::run(&mut cpu, &mut memory, None, budget);
    for _ in 0..2 {
        let (mut got_cpu, mut got_memory) = (start, ram.clone());
        let got = translator.run(&mut got_cpu, &mut got_memory, None, budget).unwrap();
        assert_eq!((got, got_cpu), (expected, cpu), "実行量 {budget}");
        assert_eq!(got_memory, memory);
    }
    translator
}

/// 倍精度で作った XMM の半分 (正規化数) の下位 32 ビットを単精度で読む計算 (`addsd xmm0, xmm2; addss xmm1, xmm0;
/// jmp 先頭`) は、下位 32 ビットが単精度の非正規化数なら入力の番人で参照実行器へ抜け、DE を立てる (倍精度で分かった
/// 値の番人を単精度では省かない)。正規化数 (0x3F800000) の場合は抜けずに何周も回る。
#[test]
pub(super) fn a_half_made_as_a_double_is_checked_when_read_as_a_single() {
    // addsd xmm0, xmm2; addss xmm1, xmm0; jmp 先頭
    let code = [0xF2, 0x0F, 0x58, 0xC2, 0xF3, 0x0F, 0x58, 0xC8, 0xEB, 0xF6];
    for (low, budget) in [(1u64, 30u64), (0x0080_0000, 30), (0x3F80_0000, 31)] {
        let mut cpu = sake_cpu::Cpu::new(crate::harness::CODE);
        cpu.sse.set_xmm(0, u128::from(0x3FF0_0000_0000_0000u64 | low));
        cpu.sse.set_xmm(1, u128::from(1.5f32.to_bits()));
        cpu.sse.set_xmm(2, u128::from(0.0f64.to_bits()));
        cpu.sse.set_mxcsr(0x1FA0).unwrap();
        loop_matches(&code, cpu, budget);
    }
}

/// XMM の欄を写した値の広い書き込み (`movaps xmm1, xmm0; movss xmm0, xmm2; movups [esi], xmm1; dec ecx; jnz 先頭`)
/// は、書き込みの値が xmm0 の読み出しでも、間に xmm0 を書いたので xmm0 の半分を直に書かない (写した時の値を書く)。
/// どの実行量でも参照実行器と等しい。
#[test]
pub(super) fn a_wide_store_of_a_copied_xmm_writes_the_value_before_a_later_write() {
    use sake_cpu::{Cpu, Reg};
    let code = [0x0F, 0x28, 0xC8, 0xF3, 0x0F, 0x10, 0xC2, 0x0F, 0x11, 0x0E, 0x49, 0x75, 0xF3];
    for budget in [1u64, 4, 7, 10, 13, 16, 30] {
        let mut start = Cpu::new(crate::harness::CODE);
        start.set_reg(Reg::Ecx, 6);
        start.set_reg(Reg::Esi, crate::harness::DATA);
        start.sse.set_xmm(0, 0x0123_4567_89AB_CDEF_1122_3344_5566_7788);
        start.sse.set_xmm(2, 0x99AA_BBCC_DDEE_FF00_0F1E_2D3C_4B5A_6978);
        loop_matches(&code, start, budget);
    }
}

/// 非正規化数の m64 を読んですぐ別の m64 へ書く写し (64 ビットの整数を x87 でまとめて写す書き方) は、初めの一周で DE が
/// 立った後は参照実行器へ抜けずに何周も回り、参照実行器と等しい。読んだ値で計算する列は抜けて等しい。
#[test]
pub(super) fn denormal_copies_stay_in_the_module() {
    use sake_cpu::{Cpu, Reg};
    // mov dword [edi], low; mov dword [edi+4], high; 先頭: fld qword [edi]; fstp qword [edi+8]; jmp 先頭
    let copy = |low: u32, high: u32| [&[0xC7, 0x07][..], &low.to_le_bytes(), &[0xC7, 0x47, 0x04], &high.to_le_bytes(), &[0xDD, 0x07, 0xDD, 0x5F, 0x08, 0xEB, 0xF9]].concat();
    let mut start = Cpu::new(crate::harness::CODE);
    start.set_reg(Reg::Edi, crate::harness::DATA);
    // MSVC の倍精度の制御語 (80 ビットの形は別の番人を持つ)。
    start.fpu.set_control(0x027F);
    for (low, high) in [(0x0163_81D0, 8), (1, 0x8000_0000), (u32::MAX, 0x000F_FFFF)] {
        let stats = loop_matches(&copy(low, high), start, 3000).stats();
        assert!(stats.calls < 50, "{low:08x} {high:08x}: {} 回呼んだ", stats.calls);
    }
    // fld qword [edi]; fadd st(0), st(0); fstp qword [edi+8]; jmp 先頭
    let doubled = [0xC7, 0x07, 1, 0, 0, 0, 0xC7, 0x47, 0x04, 0, 0, 0, 0, 0xDD, 0x07, 0xD8, 0xC0, 0xDD, 0x5F, 0x08, 0xEB, 0xF7];
    loop_matches(&doubled, start, 300);
}

/// 自分へ戻る短い繰り返し (`add eax, ecx; dec ecx; jnz 先頭`) は、最適化の段の一度の呼び出しの中で
/// 何周も回り、どの実行量・回数でも参照実行器と等しい。
#[test]
pub(super) fn a_loop_to_its_own_start_runs_many_rounds_in_one_call() {
    use sake_cpu::{Cpu, Reg};
    for (rounds, budget) in [(1u32, 100u64), (2, 100), (1000, 5000), (1000, 2999), (1000, 3000), (1000, 3001), (5000, 7)] {
        let mut start = Cpu::new(crate::harness::CODE);
        start.set_reg(Reg::Ecx, rounds);
        let translator = loop_matches(&[0x01, 0xC8, 0x49, 0x75, 0xFB, 0xF4], start, budget);
        let stats = translator.stats();
        if rounds == 1000 && budget >= 3000 {
            assert!(stats.calls < 50, "{rounds} 周で {} 回呼んだ", stats.calls);
        }
    }
}

/// 抜ける statepoint で入口の値のままのレジスタも、繰り返しが変えるなら書き戻す。`nop; inc eax;
/// dec ecx; jnz 先頭` で、二周目より後に `nop` の後で尽きる (EAX は周の入口の値のままだが、記憶の
/// 値より進んでいる)。どの実行量でも参照実行器と等しい。
#[test]
pub(super) fn an_exit_writes_back_what_the_loop_changed() {
    use sake_cpu::{Cpu, Reg};
    for budget in 1u64..40 {
        let mut start = Cpu::new(crate::harness::CODE);
        start.set_reg(Reg::Ecx, 6);
        start.set_reg(Reg::Ebx, 0x1234_5678);
        loop_matches(&KEEPS_EBX, start, budget);
    }
}

/// 周の終わりで入れ替わるレジスタ (`xchg eax, ecx; xchg ecx, edx; dec ebx; jnz 先頭`) は、次の周の入口へ
/// 一度に写す (最適化の段は入口のレジスタを入口の局所変数のまま読むので、一つずつ写すと先に写した値を
/// 読む)。どの実行量でも参照実行器と等しい。
#[test]
pub(super) fn a_loop_that_swaps_registers_starts_each_round_with_the_swapped_values() {
    use sake_cpu::{Cpu, Reg};
    for budget in [1u64, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 100] {
        let mut start = Cpu::new(crate::harness::CODE);
        start.set_reg(Reg::Eax, 1);
        start.set_reg(Reg::Ecx, 2);
        start.set_reg(Reg::Edx, 3);
        start.set_reg(Reg::Ebx, 20);
        let translator = loop_matches(&[0x91, 0x87, 0xD1, 0x4B, 0x75, 0xFA, 0xF4], start, budget);
        if budget == 100 {
            assert!(translator.stats().calls < 10, "{:?}", translator.stats());
        }
    }
}
