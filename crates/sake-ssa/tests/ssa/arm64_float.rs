//! Arm64 の浮動小数点の命令一つずつのブロックが、値も FPSR の印も参照実行器 (sake-arm64) と同じで、普通の値なら抜けずに終わる。

use std::collections::BTreeMap;

use sake_arm64::exec::{fetch_decode, step};
use sake_arm64::fp::{Control, Env, Precision, Status, multiply_add};
use sake_arm64::inst::{Float, Inst};
use sake_arm64::{Cpu, Gpr, Index, Size as Width, Vreg};
use sake_cpu::exec::BlockLimit;
use sake_cpu::ieee::Size;
use sake_harness::arm64::{INEXACT, word};
use sake_harness::wide::{CODE, Guest, plain};
use sake_harness::{Flat, Rng};
use sake_ssa::arm64::Block;
use sake_ssa::arm64::lift::lift;
use sake_ssa::eval::wide::eval_watched;

use super::wide::edges;

/// 命令 `word` 一つのメモリとブロック。
fn single(word: u32) -> (Flat, Block) {
    let mut ram = Flat { base: CODE, read_only: u64::MAX, bytes: word.to_le_bytes().into() };
    let block = lift(&mut ram, CODE, None, BlockLimit::ONE);
    (ram, block)
}

/// 計算・比較・変換をする、持ち上げる無作為な命令と、その精度。
fn float(rng: &mut Rng) -> (Flat, Block, Float) {
    loop {
        let (mut ram, block) = single(word(rng, None));
        if block.steps.len() == 1
            && Cpu::new(CODE).declines(&mut ram)
            && let Ok(Inst::Float(float)) = fetch_decode(&mut ram, CODE)
        {
            return (ram, block, float);
        }
    }
}

/// 命令の種類と精度の名前。
fn name(float: Float) -> String {
    let text = format!("{float:?}");
    let words: Vec<&str> = text.split([' ', '{', '}', '(', ')', ',', ':']).filter(|word| !word.is_empty()).collect();
    let after = |key: &str| words.iter().skip_while(|word| **word != key).nth(1).copied().unwrap_or_default();
    format!("{} {} {}{}", words.first().copied().unwrap_or_default(), after("op"), after("precision"), after("from"))
}

/// 命令一つのブロックを動かす。参照実行器と違えば失敗し、命令がブロックの中で終わったかを返す。
fn stays(ram: &Flat, block: &Block, cpu: &Cpu) -> bool {
    let got = eval_watched(block, cpu, &mut ram.clone(), |_| false);
    assert!(got.is_ok(), "{:x?} のブロックを評価できない: {got:?}", ram.bytes);
    let Ok(got) = got else { return false };
    let mut expected = *cpu;
    let completed = !got.left && step(&mut expected, &mut ram.clone()).is_ok();
    assert!(got.cpu == expected, "{:x?} 入口 {}\n参照 {}\nブロック {}", ram.bytes, cpu.shown(), expected.shown(), got.cpu.shown());
    completed
}

/// 計算してよい形の FPCR と FPSR の状態。
const fn steady() -> Cpu {
    let mut cpu = Cpu::new(CODE);
    cpu.status = Status::from_register(INEXACT);
    cpu
}

/// 普通の大きさの値の計算・比較・変換は、ほとんど参照実行器へ戻らずにブロックの中で終わる。
#[test]
fn ordinary_arm64_floats_stay_in_the_block() {
    let mut rng = Rng::new(0xA64F);
    let mut seen: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    for _ in 0..40_000 {
        let (ram, block, float) = float(&mut rng);
        let name = name(float);
        let size = if name.contains("Single") { Size::Single } else { Size::Double };
        let mut cpu = steady();
        for reg in (0..32).map(Vreg::new) {
            cpu.set_vector(reg, plain(&mut rng, size));
        }
        for index in (0..=30).filter_map(Index::new) {
            cpu.set(Gpr::X(index), Width::X, rng.next());
        }
        let stayed = stays(&ram, &block, &cpu);
        let [all, inside] = seen.entry(name).or_default();
        *all += 1;
        *inside += u32::from(stayed);
    }
    assert!(seen.len() > 60, "{seen:?}");
    // 固定小数点への変換は、小数点より下のビットの数で範囲の外になる。
    let low: Vec<_> = seen.iter().filter(|(name, [all, inside])| inside * 100 < all * if name.contains("ToFixed") || name.contains("ToGpr") { 25 } else { 95 }).collect();
    assert!(low.is_empty(), "ほとんど戻る命令: {low:?}");
}

/// 境界の値どうしの計算・比較・変換は、ブロックの中で終わるなら、値も FPSR の印も参照実行器と同じ。
#[test]
fn arm64_floats_match_the_reference_at_the_edges() {
    let mut rng = Rng::new(0xED6E);
    let edges = edges();
    let mut inside = 0;
    for _ in 0..20_000 {
        let (ram, block, _) = float(&mut rng);
        for _ in 0..10 {
            let values = &edges[usize::from(rng.chance())];
            let mut cpu = steady();
            for reg in (0..32).map(Vreg::new) {
                let value = rng.pick(values).unwrap();
                cpu.set_vector(reg, if rng.chance() { value } else { value >> 64 | rng.pick(values).unwrap() << 64 });
            }
            for index in (0..=30).filter_map(Index::new) {
                let value = u64::from_le_bytes(core::array::from_fn(|at| rng.pick(values).unwrap().to_le_bytes()[at]));
                cpu.set(Gpr::X(index), Width::X, value);
            }
            inside += u32::from(stays(&ram, &block, &cpu));
        }
    }
    assert!(inside > 40_000, "{inside}");
}

/// 一度だけ丸める積和は、丸めの中間・打ち消し・大きさの離れた和・誤差が下に溢れる端で、参照実行器と同じ。
#[test]
fn arm64_fused_sums_round_once() {
    let mut rng = Rng::new(0xF3A);
    // fmadd d0,d1,d2,d3; fmadd s0,s1,s2,s3; fmla v0.2d,v1.2d,v2.2d; fmla v0.4s,v1.4s,v2.4s
    let blocks = [(0x1F42_0C20, Precision::Double), (0x1F02_0C20, Precision::Single), (0x4E62_CC20, Precision::Double), (0x4E22_CC20, Precision::Single)].map(|(word, precision)| (single(word), precision));
    let mut inside = 0;
    for round in 0..60_000u32 {
        for ((ram, block), precision) in &blocks {
            let (bits, fraction, bias, spread) = match precision {
                Precision::Double => (64, 52, 1023, 1000),
                Precision::Single | Precision::Half => (32, 23, 127, 90),
            };
            let mut lanes = [0u128; 3];
            for lane in 0..128 / bits {
                // 仮数の下は、0 か 1 が並びやすくする。
                let value = |rng: &mut Rng, exponent: u64| {
                    let raw = rng.next() & rng.pick(&[u64::MAX, !0 << 11, !0 << 26, !0 << 51, 0x7FF]).unwrap();
                    rng.next() << (bits - 1) | (bias + exponent) << fraction | raw & ((1 << fraction) - 1)
                };
                let (a, b) = (value(&mut rng, 0), value(&mut rng, 0));
                let mut env = Env { control: Control::START, status: Status::from_register(0) };
                let product = multiply_add(*precision, 0, a, b, &mut env);
                let shift = u64::from(rng.byte());
                let c = match round % 4 {
                    // 積をほぼ打ち消す値と、その隣。
                    0 => (product ^ 1 << (bits - 1)).wrapping_add(shift % 3).wrapping_sub(1),
                    // 積の半分の単位の近くに最下位のビットが来る値。
                    1 => value(&mut rng, fraction + shift % 4 - 2),
                    // 積よりずっと小さく、丸めの中間からわずかにずらす値。
                    2 => product.wrapping_sub((fraction + shift % 48) << fraction),
                    _ => value(&mut rng, shift % 8),
                };
                // 三つの大きさを一緒にずらす。
                let moved = (rng.next() % (2 * spread)).wrapping_sub(spread).wrapping_mul(1 << fraction);
                let (a, c) = if rng.chance() { (a.wrapping_add(moved), c.wrapping_add(moved)) } else { (a, c) };
                let keep = u64::MAX >> (64 - bits);
                for (slot, value) in lanes.iter_mut().zip([a, b, c]) {
                    *slot |= u128::from(value & keep) << (lane * bits);
                }
            }
            let mut cpu = steady();
            let [a, b, c] = lanes;
            for (reg, value) in [(0, c), (1, a), (2, b), (3, c)] {
                cpu.set_vector(Vreg::new(reg), value);
            }
            inside += u32::from(stays(ram, block, &cpu));
        }
    }
    assert!(inside > 100_000, "{inside}");
}
