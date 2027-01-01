//! 別のメモリに切り替わって置き場の外へ置いたブロックは、同じ命令の頁を持つメモリでだけ、訳し直さずに戻る。
//! どの実行も参照実行器と同じに動く。

use proptest::prelude::*;
use sake_cpu::Reg;
use sake_cpu::exec::Bus;
use sake_wasm::dispatch::Limits;

use super::harness::{CODE, Jit, jit, program, same};

/// メモリ `space` で `code` を走らせ、終わりの EAX と、翻訳した数の増えた分を返す。同じ頁の `at` には `elsewhere` を置く。
fn run(translator: &mut Jit, space: u64, code: &[u8], elsewhere: u8) -> (u32, u64) {
    let (mut ram, cpu) = program(code);
    ram.space = space;
    ram.store(CODE + 0x800, &[elsewhere]).unwrap();
    let before = translator.stats().translated;
    let eax = same(translator, &ram, cpu, None).1.reg(Reg::Eax);
    (eax, translator.stats().translated.strict_sub(before))
}

/// `mov eax, value; hlt`。
fn program_for(value: u8) -> [u8; 6] {
    [0xB8, value, 0, 0, 0, 0xF4]
}

#[test]
fn programs_taking_turns_keep_their_translations() {
    let mut translator = jit(Limits::DEFAULT);
    assert_eq!(run(&mut translator, 1, &program_for(1), 0).0, 1);
    assert_eq!(run(&mut translator, 2, &program_for(2), 0).0, 2);
    // 別のメモリ (起こし直したプロセス) でも、命令の頁が同じなら訳し直さない。
    assert_eq!(run(&mut translator, 3, &program_for(1), 0), (1, 0));
    assert_eq!(run(&mut translator, 4, &program_for(2), 0), (2, 0));
}

#[test]
fn a_block_returns_only_to_memory_with_the_same_pages() {
    let mut translator = jit(Limits::DEFAULT);
    assert_eq!(run(&mut translator, 1, &program_for(1), 0).0, 1);
    // ブロックの外でも、同じ頁の内容が違えば訳し直す。
    let (eax, translated) = run(&mut translator, 2, &program_for(1), 0x90);
    assert_eq!(eax, 1);
    assert!(translated > 0);
    assert_eq!(run(&mut translator, 3, &program_for(1), 0), (1, 0));
    assert_eq!(run(&mut translator, 4, &program_for(1), 0x90), (1, 0));
}

#[test]
fn an_address_keeps_only_a_few_programs() {
    let mut translator = jit(Limits::DEFAULT);
    for value in 1..=6 {
        assert_eq!(run(&mut translator, u64::from(value), &program_for(value), 0).0, u32::from(value));
    }
    // 古いものは外れて訳し直し、新しいものは残る。
    assert_eq!(run(&mut translator, 7, &program_for(6), 0), (6, 0));
    let (eax, translated) = run(&mut translator, 8, &program_for(1), 0);
    assert_eq!(eax, 1);
    assert!(translated > 0);
}

#[test]
fn parked_blocks_give_way_when_the_cache_is_full() {
    let mut translator = jit(Limits { blocks: 2, ..Limits::DEFAULT });
    for round in 0..12u64 {
        let value = u8::try_from(round % 5).unwrap();
        assert_eq!(run(&mut translator, round + 1, &program_for(value), 0).0, u32::from(value));
    }
}

#[test]
fn a_block_returns_only_under_the_same_empty_segments() {
    let mut translator = jit(Limits::DEFAULT);
    let (mut ram, cpu) = program(&program_for(1));
    ram.space = 1;
    let mut other = cpu;
    other.selectors = sake_cpu::segment::Selectors::LINUX;
    let mut translated = Vec::new();
    for cpu in [cpu, other, cpu, other] {
        let before = translator.stats().translated;
        assert_eq!(same(&mut translator, &ram, cpu, None).1.reg(Reg::Eax), 1);
        translated.push(translator.stats().translated.strict_sub(before));
    }
    // 状態が変わった初めは訳し、同じ状態へ戻れば訳し直さない。
    assert!(translated[1] > 0, "{translated:?}");
    assert_eq!(translated[2..], [0, 0]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// メモリを替えながら、違う命令・頁の内容・空のセグメントで走らせても、戻したブロックはいつも参照実行器と同じに動く。
    #[test]
    fn any_order_of_memories_runs_as_the_reference(runs in proptest::collection::vec((0u8..4, 0u8..2, any::<bool>()), 1..12), blocks in 1usize..8) {
        let mut translator = jit(Limits { blocks, ..Limits::DEFAULT });
        for (space, (value, elsewhere, flat)) in (1u64..).zip(runs) {
            let (mut ram, mut cpu) = program(&program_for(value));
            ram.space = space;
            ram.store(CODE + 0x800, &[elsewhere]).unwrap();
            if flat {
                cpu.selectors = sake_cpu::segment::Selectors::LINUX;
            }
            prop_assert_eq!(same(&mut translator, &ram, cpu, None).1.reg(Reg::Eax), u32::from(value));
        }
    }
}

#[test]
fn a_page_rewritten_after_it_was_read_is_read_again() {
    let mut translator = jit(Limits::DEFAULT);
    let (mut ram, cpu) = program(&program_for(1));
    ram.space = 1;
    for value in [1, 2, 1] {
        ram.store(CODE, &program_for(value)).unwrap();
        assert_eq!(same(&mut translator, &ram, cpu, None).1.reg(Reg::Eax), u32::from(value));
    }
}
