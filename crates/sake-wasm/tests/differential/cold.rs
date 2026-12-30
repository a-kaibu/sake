//! 冷たい入口の差分試験: 翻訳する前に参照実行器で入る回数 (`TargetProfile::translate_after`) を変えても、
//! 何度目の実行でも (参照実行器で走る回、baseline で走る回、最適化の段で走る回) 止まり方・命令の数・
//! 状態・メモリが参照実行器と等しい。

use proptest::prelude::*;
use sake_wasm::TargetProfile;
use sake_wasm::dispatch::{Limits, Translator};
use sake_wasmi::Wasmi;

use super::harness::{DATA, Jit, case, compare_case};

/// 冷たい入口を `after` 回だけ参照実行器で走らせ、二回走ったブロックを最適化の段へ上げる統括。
fn cold(after: u32) -> Jit {
    Translator::new(Wasmi::new().unwrap(), TargetProfile { block_limit: sake_cpu::exec::BlockLimit::MAX, tiering: sake_wasm::Tiering::After(2), translate_after: after, batch_after: after, regions: sake_wasm::region::Regions::Joined }, Limits::DEFAULT)
}

/// 同じ場合を、冷たい回・baseline の回・最適化の段の回の全てに届くまで繰り返す。
fn repeated(seed: u64, count: usize, rewrite: bool, after: u32) -> Result<Jit, String> {
    let mut translator = cold(after);
    for _ in 0..after.saturating_add(4) {
        compare_case(seed, case(seed, count, rewrite), &mut translator)?;
    }
    Ok(translator)
}

#[test]
fn every_run_matches_the_reference_from_cold_to_optimized() {
    let (mut interpreted, mut compiled, mut optimized) = (0u64, 0u64, 0u64);
    for seed in 0..1500u64 {
        let after = u32::try_from(seed % 5).unwrap();
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        let translator = repeated(seed, count, false, after).unwrap();
        let stats = translator.stats();
        interpreted = interpreted.wrapping_add(stats.interpreted);
        compiled = compiled.wrapping_add(stats.compiled);
        optimized = optimized.wrapping_add(stats.optimized_steps);
    }
    // 三つの道のどれも実際に走った。
    assert!(interpreted > 5000 && compiled > 10_000 && optimized > 5000, "参照実行器 {interpreted}、翻訳 {compiled}、最適化の段 {optimized}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 200, ..ProptestConfig::default() })]

    /// 自分を書き換えるプログラムでも、冷たい回と翻訳した回が参照実行器と等しい。
    #[test]
    fn rewriting_programs_match_from_cold_to_optimized(seed in any::<u64>(), count in 1usize..48, after in 0u32..5) {
        prop_assert!(repeated(seed, count, true, after).is_ok(), "{:?}", repeated(seed, count, true, after).err());
    }
}

/// 参照実行器へ落ちた理由は一つずつ数える: `add` は理由の欄だけを一つ増やし、冷たい入口で落ちるのは
/// 冷たい入口を数えるとき (`translate_after` > 0) だけで、参照実行器が命令を実行したなら落ちた回数もある。
#[test]
fn fallbacks_count_each_reason_once() {
    use sake_meter::jit::{Fallback, Fallbacks};
    for (why, expected) in [
        (Fallback::Cold, Fallbacks { cold: 1, ..Fallbacks::default() }),
        (Fallback::Unplaced, Fallbacks { unplaced: 1, ..Fallbacks::default() }),
        (Fallback::Inside, Fallbacks { inside: 1, ..Fallbacks::default() }),
        (Fallback::Short, Fallbacks { short: 1, ..Fallbacks::default() }),
    ] {
        let mut fallbacks = Fallbacks::default();
        fallbacks.add(why);
        assert_eq!(fallbacks, expected, "{why:?}");
    }
    let mut full = Fallbacks { cold: u64::MAX, ..Fallbacks::default() };
    full.add(Fallback::Cold);
    assert_eq!(full.cold, u64::MAX);
    for seed in 0..200u64 {
        let after = u32::try_from(seed % 3).unwrap();
        let count = 1usize.wrapping_add(usize::try_from(seed % 40).unwrap());
        let stats = repeated(seed, count, false, after).unwrap().stats();
        let f = stats.fallbacks;
        assert_eq!(f.cold > 0, after > 0, "{seed}: {stats:?}");
        let fell = f.cold.wrapping_add(f.unplaced).wrapping_add(f.inside).wrapping_add(f.short);
        // 落ちた最初の命令で止まる (fault) と、落ちても参照実行器の命令は数えない。
        assert!(stats.interpreted == 0 || fell > 0, "{seed}: {stats:?}");
    }
}

/// `mov ecx, loops; head: inc eax; inc eax; dec ecx; jnz head; hlt` を CODE に置き、製品の形
/// ([`TargetProfile::OPTIMIZING`]) の統括で、メモリ `spaces` の順に一度ずつ参照実行器と比べて走らせる。
/// 製品の形の冷たい回数と、走らせた後の数を返す。
fn product_loop(loops: impl Fn(u32) -> u8, spaces: &[u64]) -> (u32, sake_meter::jit::Stats) {
    let runs = TargetProfile::OPTIMIZING.translate_after;
    assert!(runs > 1, "{runs}");
    let mut translator = Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT);
    for &space in spaces {
        let (mut ram, cpu) = super::harness::program(&[0xB9, loops(runs), 0, 0, 0, 0x40, 0x40, 0x49, 0x75, 0xFB, 0xF4]);
        ram.space = space;
        super::harness::same_for(&mut translator, &ram, cpu, None, 1000);
    }
    (runs, translator.stats())
}

/// 製品の形では、冷たい入口は翻訳と同じ区切りまで参照実行器で走り、入口ごとに数える。
/// CODE の入口 (一周目を含む) で一回、ループの頭で translate_after 回、HLT の入口で一回だけ参照実行器へ落ち、
/// 翻訳するのはループの頭の一つだけ。
#[test]
fn a_loop_head_is_one_cold_entry_until_it_is_translated() {
    let (runs, stats) = product_loop(|_| 20, &[1]);
    assert_eq!((stats.fallbacks.cold, stats.translated), (u64::from(runs).wrapping_add(2), 1), "{stats:?}");
}

/// 一周に `entries` 個の入口を通るよう、INC と JMP +0 を並べ、最後に DEC ECX と JNZ で戻る。
/// 翻訳した入口を一つずつ数えられるよう、領域にまとめない。
fn ring(profile: TargetProfile, entries: u8, rounds: u8) -> sake_meter::jit::Stats {
    let mut code = vec![0xB9, rounds, 0, 0, 0];
    for _ in 1..entries {
        code.extend([0x40, 0xEB, 0]);
    }
    code.extend([0x49, 0x75, 0u8.wrapping_sub(entries.wrapping_mul(3)), 0xF4]);
    let (ram, cpu) = super::harness::program(&code);
    let profile = TargetProfile { regions: sake_wasm::region::Regions::Single, ..profile };
    let mut translator = Translator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT);
    super::harness::same_for(&mut translator, &ram, cpu, None, 10_000);
    translator.stats()
}

/// 直近の二つの入口に戻る短い周は、20 周でも従来の回数で訳し、実際にそのコードを通る。
/// 同じ上限を指定した固定回数の形は、短い周でもその上限を守る。
#[test]
fn v8_translates_tight_loops_early() {
    let fixed = TargetProfile { tiering: sake_wasm::Tiering::Direct, ..TargetProfile::V8 };
    for entries in 1..=2 {
        let early = ring(TargetProfile::V8, entries, 20);
        let normal = ring(TargetProfile::OPTIMIZING, entries, 20);
        assert_eq!((early.fallbacks.cold, early.compiled), (normal.fallbacks.cold, normal.compiled));
        assert!(early.compiled > 0);
        assert_eq!(ring(fixed, entries, 20).translated, 0);
    }
}

/// 広く回る入口は 20 周では訳さず、回数が届けばまとめて最適化する。
#[test]
fn v8_waits_longer_for_scattered_entries() {
    for entries in 3..=6 {
        let cold = ring(TargetProfile::V8, entries, 20);
        assert_eq!((cold.translated, cold.compiled), (0, 0));
        let hot = ring(TargetProfile::V8, entries, 80);
        assert_eq!(hot.optimized, u64::from(entries), "{hot:?}");
        assert!(hot.compiled > 0);
    }
}

/// 八つの入口を 15 周 (240 命令) では訳さず、20 周まで続ければ実行の途中で訳し始める。
#[test]
fn v8_translates_during_sustained_execution() {
    let cold = ring(TargetProfile::V8, 8, 15);
    let hot = ring(TargetProfile::V8, 8, 20);
    assert_eq!(cold.translated, 0);
    assert_eq!(hot.optimized, 8, "{hot:?}");
    assert!(hot.compiled > 0);
}

/// 実行量を一周ずつ渡す。前の実行の入口へ戻っても短い周とは数えず、通算の回数で訳す。
#[test]
fn v8_counts_visits_but_forgets_recent_entries_between_runs() {
    let (ram, cpu) = super::harness::program(&[0x40, 0xEB, 0xFD]);
    let profile = TargetProfile::V8;
    let mut translator = Translator::new(Wasmi::new().unwrap(), profile, Limits::DEFAULT);
    for _ in 0..profile.translate_after {
        super::harness::same_for(&mut translator, &ram, cpu, None, 2);
    }
    assert_eq!(translator.stats().translated, 0);
    super::harness::same_for(&mut translator, &ram, cpu, None, 2);
    assert_eq!(translator.stats().compiled, 2);
}

/// 別のメモリへ移って置き場を空にしたら、冷たい入口の回数も忘れる: ループの頭へ translate_after より少なく
/// 入るプログラムを二つのメモリで一度ずつ走らせても、どちらも参照実行器だけで走り何も翻訳しない。
#[test]
fn another_memory_counts_cold_entries_from_zero() {
    let (runs, stats) = product_loop(|runs| u8::try_from(runs).unwrap().wrapping_sub(1), &[1, 2]);
    // 一つのメモリで、CODE の入口で一回、ループの頭で runs - 2 回、HLT の入口で一回。
    assert_eq!((stats.fallbacks.cold, stats.translated), (u64::from(runs).wrapping_mul(2), 0), "{stats:?}");
}

/// 周の中身 `body` を `rounds` 周する (`mov dword [N], rounds; head: body; sub dword [N], 1; jnz head; hlt`)。`body` の使わない番地 N に数を置く。
fn counted(rounds: u32, body: &[u8]) -> Vec<u8> {
    let counter = DATA.wrapping_add(0xC00).to_le_bytes();
    let mut code = [&[0xC7, 0x05][..], &counter, &rounds.to_le_bytes(), body, &[0x83, 0x2D], &counter, &[1, 0x0F, 0x85]].concat();
    let back = 10i32.wrapping_sub(i32::try_from(code.len()).unwrap()).wrapping_sub(4);
    code.extend(back.to_le_bytes());
    code.push(0xF4);
    code
}

/// [`counted`] を製品の形の統括で参照実行器と比べて走らせた後の数。EBX の指す所は 1.0 (f32) で、x87 は速い経路の状態 (倍精度・
/// 最近への丸め・全て隠す、PE が立っている)。
fn product_counted(rounds: u32, body: &[u8]) -> sake_meter::jit::Stats {
    let (mut ram, mut cpu) = super::harness::program(&counted(rounds, body));
    ram.data_mut()[0x400..0x404].copy_from_slice(&1.0f32.to_le_bytes());
    cpu.set_reg(sake_cpu::Reg::Ebx, DATA.wrapping_add(0x400));
    cpu.fpu.set_control(0x027F);
    cpu.fpu.set_status_bits(sake_cpu::Masked { mask: 0x20, value: 0x20 });
    let mut translator = Translator::new(Wasmi::new().unwrap(), TargetProfile::OPTIMIZING, Limits::DEFAULT);
    super::harness::same_for(&mut translator, &ram, cpu, None, 5000);
    translator.stats()
}

/// 参照実行器で走らせる区切りは最適化の段のブロックと同じなので、冷たい入口はブロックの先頭だけになる: SSE・x87・MMX の命令が
/// 並ぶ周でも、訳すのは周の頭の一つだけ。体験版 a3fd では、MMX の 23 命令を持つ周を途中の命令ごとに訳し直し、一つの周に 24 個の
/// ブロックを作っていた。
#[test]
fn cold_runs_enter_only_where_translated_blocks_start() {
    let runs = u64::from(TargetProfile::OPTIMIZING.translate_after);
    let mut rng = sake_harness::Rng::new(0xC01D);
    // movq mm0, [ebx]; movq mm2, mm0; psrlw mm2, 8; paddw mm0, mm2; movq [ebx], mm0
    let mmx = vec![0x0F, 0x6F, 0x03, 0x0F, 0x6F, 0xD0, 0x0F, 0x71, 0xD2, 8, 0x0F, 0xFD, 0xC2, 0x0F, 0x7F, 0x03];
    // fld dword [ebx]; fadd dword [ebx]; fstp dword [ebx]
    let x87 = vec![0xD9, 0x03, 0xD8, 0x03, 0xD9, 0x1B];
    let bodies = [mmx, x87].into_iter().chain((0..400usize).map(|seed| sake_harness::sse_program(&mut rng, 1usize.wrapping_add(seed % 8))));
    let mut left = 0usize;
    for body in bodies {
        let stats = product_counted(20, &body);
        // 値によって訳したコードを抜ける命令 (結果が NaN になる割り算など) は、その次の命令も入口になるので数えない。
        // 一周目で失敗して (そろっていない番地など) 20 周に届かない列も数えない。
        if stats.fallbacks.inside > 0 || stats.compiled.wrapping_add(stats.interpreted) < 40 {
            left = left.wrapping_add(1);
            continue;
        }
        assert_eq!((stats.fallbacks.cold, stats.translated), (runs.wrapping_add(2), 1), "{body:02X?}: {stats:?}");
    }
    assert!(left < 320, "回り続けた周が少なすぎる: 402 個のうち {left} 個を数えなかった");
}

/// 参照実行器も、翻訳と同じく、持ち上げない命令の前で止まる: 周の途中に RCL があれば、その前・RCL だけ・その後の三つがそれぞれ
/// 入口になる。止まらずに RCL まで走らせると、RCL は入口に数えられず、二つになる。
#[test]
fn cold_runs_stop_before_an_unlifted_instruction() {
    // どの入口も、訳すまでの回数に届かない。
    let rounds = 4u32;
    assert!(rounds < TargetProfile::OPTIMIZING.translate_after);
    // inc eax; rcl eax, 1; inc eax
    let stats = product_counted(rounds, &[0x40, 0xD1, 0xD0, 0x40]);
    // 三つの入口で一周に一回ずつ (一周目の頭は CODE の入口が兼ねる)、HLT の入口で一回。
    assert_eq!((stats.fallbacks.cold, stats.translated), (u64::from(rounds).wrapping_mul(3).wrapping_add(1), 0), "{stats:?}");
}
