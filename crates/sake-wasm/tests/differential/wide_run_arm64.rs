//! Arm64 の統括を、参照実行器 (sake-arm64) の `run` と照合する。

use sake_arm64::exec::{Exit, fetch_decode, run};
use sake_arm64::{Cpu, Gpr, Index, Size, Vreg};
use sake_harness::Rng;
use sake_harness::arm64::word;
use sake_harness::wide::{CODE, DATA, Guest};
use sake_isa::{Addr64, Bus, Gate};
use sake_ssa::arm64::Arm64;
use sake_ssa::arm64::lift::reach;
use sake_ssa::lift::Reach;
use sake_wasm::dispatch::Limits;
use sake_wasm::wide::dispatch::{Profile, WideTranslator};
use sake_wasmi::wide::Wasmi;

use super::unfused::Unfused;
use super::wide_pair::{Pair, Subject, jit, memory, runs_match};
use super::wide_ram::WINDOW;

impl Subject for Arm64 {
    /// 上の 8 ビットの札は、番地の選び方に使われない。生成したコードは札のある番地へのアクセスを参照実行器へ任せるので、ブロックだけの
    /// 試験には入れず、統括の試験に入れる。
    fn entry(rng: &mut Rng) -> Cpu {
        let mut cpu = <Cpu as Guest>::entry(rng);
        for number in 0..31 {
            if rng.below(8) == 0 {
                cpu.set(x(number), Size::X, cpu.get(x(number)) | rng.next() << 56);
            }
        }
        cpu
    }

    fn run<B: Bus<Addr64>>(cpu: &mut Cpu, bus: &mut B, gate: Option<Gate<Addr64>>, budget: u64) -> (Exit, u64) {
        let ran = run(cpu, bus, gate, budget);
        (ran.exit, ran.steps)
    }
}

/// 番号 `number` のレジスタ。
fn x(number: u8) -> Gpr {
    Gpr::X(Index::new(number).unwrap())
}

/// `from` 番目の命令から `to` 番目の命令への、`bits` ビットの変位。
fn distance(from: usize, to: usize, bits: u32) -> u32 {
    let (from, to) = (u32::try_from(from).unwrap(), u32::try_from(to).unwrap());
    to.wrapping_sub(from) & (1u32 << bits).wrapping_sub(1)
}

/// 命令の語のバイト列。
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// 無作為な命令の列の三つのかたまりを、かたまりの先頭への条件分岐でつないだプログラム。
fn blocks(rng: &mut Rng) -> Vec<u8> {
    let mut words = Vec::new();
    let mut starts = Vec::new();
    for _ in 0..3 {
        starts.push(words.len());
        for _ in 0..=rng.below(6) {
            words.push(loop {
                let word = word(rng, words.last().copied());
                let mut flat = sake_harness::Flat { base: CODE, read_only: u64::MAX, bytes: word.to_le_bytes().into() };
                let Ok(inst) = fetch_decode(&mut flat, CODE) else { continue };
                // 持ち上げない命令と分岐は少しだけにする。
                if matches!(reach(inst), Reach::Inside) || rng.below(6) == 0 {
                    break word;
                }
            });
        }
        let to = rng.pick(&starts).unwrap();
        words.push(0x5400_0000 | distance(words.len(), to, 19) << 5 | (rng.word() & 0x0F));
    }
    words.push(0x1400_0000 | distance(words.len(), 0, 26));
    bytes(&words)
}

/// 無作為なプログラムは、冷たい入口から翻訳した後まで参照実行器の `run` と同じに動く。
#[test]
fn arm64_runs_match_the_reference_at_every_budget() {
    runs_match::<Arm64>(blocks, 4);
}

/// 命令 `words` を置き、X0 がデータ、SP がスタックを指す組。
fn program(words: &[u32], after: u32) -> Pair<Arm64> {
    let bytes = memory::<Arm64>(&mut Rng::new(1), &bytes(words));
    let mut cpu = Cpu::new(CODE);
    cpu.set(x(0), Size::X, DATA);
    cpu.sp = DATA + 0x2000;
    Pair::new(jit(after, Limits::DEFAULT), &bytes, cpu, true, true)
}

/// 関数を呼んで戻る周は、ブロックがつながって一度の呼び出しで続き、表に載った頁へのアクセスは遅い経路へ来ない。
#[test]
fn arm64_blocks_chain_without_returning_to_the_host() {
    // 0: b 4    1: stp x29,x30,[sp,#-16]!; ldp x29,x30,[sp],#16; ret    4: blr x7; subs x1,x1,#1; b.ne 4; udf
    // 呼び出し先が分からない間接の呼び出し (blr x7) なので、呼び出し・呼び出し先・戻り先は別の module になる。
    let mut pair = program(&[0x1400_0004, 0xA9BF_7BFD, 0xA8C1_7BFD, 0xD65F_03C0, 0xD63F_00E0, 0xF100_0421, 0x54FF_FFC1, 0], 0);
    pair.cpu.set(x(7), Size::X, CODE + 4);
    pair.cpu.set(x(1), Size::X, 1000);
    let ran = pair.run("つなぎ", None, 100_000);
    assert_eq!((ran.steps, matches!(ran.exit, Exit::Trap(_))), (6001, true));
    let stats = pair.jit.stats();
    assert!(stats.calls < 20 && stats.links == 4 && pair.actual.slow < 20, "{stats:?} {}", pair.actual.slow);
}

/// 周の中の、一つのブロックの内側の周は、同じ module の中で回る。フラグを読んで書くブロックでも、書かないブロックでも、どの実行量でも
/// 参照実行器と同じに止まる。
#[test]
fn arm64_inner_blocks_loop_inside_their_region() {
    // 0: movz x2,#5    1: adcs x3,x3,x4; subs x2,x2,#1; b.ne 1    4: movz x6,#3    5: sub x6,x6,#1; cbnz x6,5
    // 7: subs x1,x1,#1; b.ne 0; udf
    let words = [0xD280_00A2, 0xBA04_0063, 0xF100_0442, 0x54FF_FFC1, 0xD280_0066, 0xD100_04C6, 0xB5FF_FFE6, 0xF100_0421, 0x54FF_FF01, 0];
    let mut pair = program(&words, 0);
    let start = |cpu: &mut Cpu, rounds: u64| {
        cpu.pc = CODE;
        cpu.set(x(1), Size::X, rounds);
        cpu.set(x(4), Size::X, u64::MAX);
    };
    let initial = pair.cpu;
    start(&mut pair.cpu, 1000);
    let ran = pair.run("内側", None, 100_000);
    assert_eq!((ran.steps, matches!(ran.exit, Exit::Trap(_))), (25_000, true));
    assert_eq!(pair.jit.blocks(), 1, "{:?}", pair.jit.stats());
    for budget in 1..=60 {
        pair.cpu = initial;
        start(&mut pair.cpu, 3);
        pair.run(&format!("実行量 {budget}"), None, budget);
    }
}

/// 入口を自分で呼ぶ再帰 (clang の作る fib) は、一つの module の中で進み、どの実行量でも参照実行器と同じに止まる。
#[test]
fn arm64_recursion_stays_in_one_module() {
    // stp x29,x30,[sp,#-32]!; stp x20,x19,[sp,#16]; mov x19,x0; cmp x0,#2; mov x20,xzr; mov x29,sp; b.lo 13
    // 7: sub x0,x19,#1; bl 0; sub x19,x19,#2; add x20,x0,x20; cmp x19,#1; b.hi 7
    // 13: add x0,x19,x20; ldp x20,x19,[sp,#16]; ldp x29,x30,[sp],#32; ret
    let words = [
        0xA9BE_7BFD, 0xA901_4FF4, 0xAA00_03F3, 0xF100_081F, 0xAA1F_03F4, 0x9100_03FD, 0x5400_00E3, //
        0xD100_0660, 0x97FF_FFF8, 0xD100_0A73, 0x8B14_0014, 0xF100_067F, 0x54FF_FF68, //
        0x8B14_0260, 0xA941_4FF4, 0xA8C2_7BFD, 0xD65F_03C0,
    ];
    let mut pair = program(&words, 0);
    let initial = pair.cpu;
    for budget in 1..=80 {
        pair.cpu = initial;
        pair.cpu.set(x(0), Size::X, 6);
        pair.run(&format!("実行量 {budget}"), None, budget);
    }
    let mut pair = program(&words, 0);
    pair.cpu.set(x(0), Size::X, 15);
    pair.run("再帰", None, 1_000_000);
    assert_eq!(pair.cpu.get(x(0)), 610);
    let stats = pair.jit.stats();
    assert!(stats.translated <= 3 && stats.calls < 10, "{stats:?}");
}

/// 誤差の無い和のループは、不正確の印が立つ前も翻訳したコードの中で終わり、割り算が印を立てた後のループも、印の仮定を替えて続く。
#[test]
fn arm64_floats_stay_translated_before_and_after_the_first_rounding() {
    // 0: fadd d0,d0,d1; subs x1,x1,#1; b.ne 0    3: fdiv d2,d2,d3; subs x4,x4,#1; b.ne 3; udf
    let mut pair = program(&[0x1E61_2800, 0xF100_0421, 0x54FF_FFC1, 0x1E63_1842, 0xF100_0484, 0x54FF_FFC1, 0], 0);
    pair.cpu.set(x(1), Size::X, 1000);
    pair.cpu.set(x(4), Size::X, 500);
    for (reg, value) in [(1, 0.5f64), (2, 1.0), (3, 3.0)] {
        pair.cpu.set_vector(Vreg::new(reg), u128::from(value.to_bits()));
    }
    let ran = pair.run("小数", None, 100_000);
    assert_eq!((ran.steps, pair.cpu.vector(Vreg::new(0))), (4500, u128::from(500f64.to_bits())));
    let stats = pair.jit.stats();
    assert!(stats.interpreted < 10 && stats.calls < 20, "{stats:?}");
}

/// 割り算が不正確の印を立てた後の積和のループは、実行器の積和の命令にする道でも、誤差の無い変形の道でも、参照実行器と同じに終わる。
#[test]
fn arm64_fused_sums_run_the_same_with_and_without_a_fused_engine() {
    // fdiv d4,d2,d3; 1: fmadd d0,d4,d4,d0; fmadd s5,s6,s6,s5; fmla v7.2d,v4.2d,v4.2d; subs x1,x1,#1; b.ne 1; udf
    let words = [0x1E63_1844, 0x1F44_0080, 0x1F06_14C5, 0x4E64_CC87, 0xF100_0421, 0x54FF_FF81, 0];
    let start = |pair_cpu: &mut Cpu| {
        pair_cpu.set(x(1), Size::X, 1000);
        for (reg, value) in [(2, 1.0f64), (3, 3.0)] {
            pair_cpu.set_vector(Vreg::new(reg), u128::from(value.to_bits()));
        }
        pair_cpu.set_vector(Vreg::new(6), u128::from(0.3f32.to_bits()));
    };
    let mut fused = program(&words, 0);
    start(&mut fused.cpu);
    fused.run("一度丸め", None, 100_000);
    assert!(fused.jit.stats().fused > 0, "{:?}", fused.jit.stats());

    let bytes = memory::<Arm64>(&mut Rng::new(1), &bytes(&words));
    let mut cpu = program(&words, 0).cpu;
    start(&mut cpu);
    let profile = Profile { translate_after: 0, batch_after: 0, ..Profile::OPTIMIZING };
    let engine = Unfused(Wasmi::new().unwrap());
    let mut unfused: Pair<Arm64, Unfused<Arm64>> = Pair::new(WideTranslator::new(engine, profile, Limits::DEFAULT), &bytes, cpu, true, true);
    unfused.run("誤差の無い変形", None, 100_000);
    assert_eq!(unfused.jit.stats().fused, 0);
    assert_eq!(unfused.cpu, fused.cpu);
}

/// 書いた命令は、同じ番地からも別名からも、翻訳した後のブロックに現れる。
#[test]
fn arm64_code_rewritten_by_a_linked_block_runs_anew() {
    // 0: strh w6,[x5]; b 16    16: movz x2,#0; add x3,x3,x2; add x6,x6,#0x20; subs x1,x1,#1; b.ne 0; udf
    // movz の下の 16 ビットは書き込み先と即値の下の 11 ビットなので、x6 に 0x20 を足すたびに即値が一つ増える。
    let mut words = vec![0x7900_00A6, 0x1400_000F];
    words.resize(16, 0);
    words.extend([0xD280_0002, 0x8B02_0063, 0x9100_80C6, 0xF100_0421, 0x5400_0001 | distance(20, 0, 19) << 5]);
    for target in [CODE + 0x40, WINDOW + 0x40] {
        for after in [0, 1] {
            let mut pair = program(&words, after);
            pair.cpu.set(x(5), Size::X, target);
            pair.cpu.set(x(1), Size::X, 7);
            pair.cpu.set(x(6), Size::X, 2);
            let ran = pair.run("書き換え", None, 10_000);
            assert_eq!((ran.steps, pair.cpu.get(x(3))), (49, 21), "{ran:?}");
            assert!(pair.jit.stats().invalidated > 3, "{:?}", pair.jit.stats());
        }
    }
}
