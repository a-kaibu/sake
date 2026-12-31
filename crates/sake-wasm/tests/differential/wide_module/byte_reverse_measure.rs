//! 同じ実行機で二つの翻訳器が生成した module を照合し、実時間を測る。

use std::path::Path;
use std::time::Instant;

use sake_arm64::{Gpr, Index, Size};
use sake_ssa::arm64::Arm64;
use sake_ssa::x64::X64;
use sake_x64::Reg;

use super::*;

const WARM: u64 = 101;
const ROUNDS: u64 = 200_001;
const INPUTS: [u64; 2] = [0x0123_4567_89AB_CDEF, 0x80FF_0201_8877_6655];

fn counts(wasm: &[u8]) -> (usize, usize, usize) {
    let (bytes, ops, packed) = super::byte_reverse::operator_counts(wasm);
    (bytes, ops, packed[1])
}

fn artifact(dir: &Path, variant: &str, name: &str, stage: &str) -> Vec<u8> {
    std::fs::read(dir.join(variant).join(format!("{name}-{stage}.wasm"))).unwrap()
}

/// 測る前に、各入力に対する参照実行器の状態と記憶を求める。
fn expected<I: Arch<Word = u64, Cpu: Guest>>(block: &Block<I>, case: &mut Case<I::Cpu>, rounds: u64, set: &impl Fn(&mut I::Cpu, u64, u64)) -> [(I::Cpu, Flat); 2] {
    let count = u64::try_from(block.steps.len()).unwrap().strict_mul(rounds);
    INPUTS.map(|input| {
        set(&mut case.cpu, input, rounds);
        let mut ram = case.ram.clone();
        let want = reference(&case.cpu, &mut ram, usize::try_from(count).unwrap(), (block.start, block.end));
        assert_eq!((want.steps, want.left, want.rewritten), (usize::try_from(count).unwrap(), false, false));
        (want.cpu, ram)
    })
}

/// 試行ごとに新しい Engine と Store で生成 module を動かし、参照実行器の状態と照合する。
fn paired<I: Arch<Word = u64, Cpu: Guest>>(name: &str, block: &Block<I>, case: &mut Case<I::Cpu>, dir: &Path, set: &impl Fn(&mut I::Cpu, u64, u64)) {
    let modules = [artifact(dir, "old", name, "small"), artifact(dir, "new", name, "small")];
    let steps = u64::try_from(block.steps.len()).unwrap();
    let warm = expected(block, case, WARM, set);
    let want = expected(block, case, ROUNDS, set);
    for pair in 0..8usize {
        let seed = (pair >> 1) & 1;
        let variants = if pair % 2 == 0 { [0usize, 1] } else { [1, 0] };
        for variant in variants {
            set(&mut case.cpu, INPUTS[seed], WARM);
            let wasm = modules[variant].clone();
            let began = Instant::now();
            let mut loaded = Loaded::from_wasm(&Engine::default(), block, case, Table::Empty, wasm);
            let construction = began.elapsed().as_nanos();
            let (code, done, cpu, ram) = loaded.call(&case.cpu, steps.strict_mul(WARM));
            assert_eq!((code, done), (Code::Next, steps.strict_mul(WARM)));
            assert!(cpu == warm[seed].0 && ram == warm[seed].1);
            set(&mut case.cpu, INPUTS[seed], ROUNDS);
            let began = Instant::now();
            let (code, done, cpu, ram) = loaded.call(&case.cpu, steps.strict_mul(ROUNDS));
            let elapsed = began.elapsed().as_nanos();
            assert_eq!((code, done), (Code::Next, steps.strict_mul(ROUNDS)));
            assert!(cpu == want[seed].0 && ram == want[seed].1);
            assert_eq!(loaded.store.data().calls, 0);
            println!("reverse.pair {name} pair={pair} variant={variant} seed={seed} construction_ns={construction} elapsed_ns={elapsed} rounds={ROUNDS} steps={done}");
        }
    }
}

/// 持ち上げたままと最適化した module の実行を照合する。
/// 出力先を指定したときは生成した module を保存する。
fn one<I: Arch<Word = u64, Cpu: Guest>>(name: &str, changed: bool, case: &mut Case<I::Cpu>, steps: u64, out: Option<&Path>, pair: Option<&Path>, set: impl Fn(&mut I::Cpu, u64, u64)) {
    let raw = lifted::<I>(case);
    assert_eq!(u64::try_from(raw.steps.len()).unwrap(), steps);
    let small = simplify(&raw);
    let (head, engine) = (Head::new(), Engine::default());
    for (stage, block) in [("raw", &raw), ("small", &small)] {
        let bytes = module::<I>(&head, core::slice::from_ref(block)).unwrap();
        let (len, ops, shuffles) = counts(&bytes);
        println!("reverse.module {name} {stage} bytes={len} ops={ops} shuffles={shuffles}");
        let mut loaded = Loaded::from_wasm(&engine, block, case, Table::Empty, bytes.clone());
        for input in INPUTS {
            set(&mut case.cpu, input, WARM);
            assert_eq!(compare("逆順の周", &mut loaded, block, case, steps.strict_sub(1)), (Code::Short, 0));
            assert_eq!(compare("逆順の周", &mut loaded, block, case, steps.strict_mul(WARM)), (Code::Next, steps.strict_mul(WARM)));
        }
        if let Some(out) = out {
            std::fs::write(out.join(format!("{name}-{stage}.wasm")), &bytes).unwrap();
        }
        if let Some(pair) = pair {
            let old = artifact(pair, "old", name, stage);
            let new = artifact(pair, "new", name, stage);
            assert_eq!(new, bytes);
            let (old_len, old_ops, old_shuffles) = counts(&old);
            if changed {
                assert_eq!((old_shuffles, shuffles), (0, 1));
                assert!(len < old_len && ops < old_ops, "{name} {stage}: {old_len}->{len} bytes, {old_ops}->{ops} ops");
            } else {
                assert_eq!(old, new);
                assert_eq!((old_shuffles, shuffles), (0, 0));
            }
            println!("reverse.actual {name} {stage} old_bytes={old_len} new_bytes={len} old_ops={old_ops} new_ops={ops}");
        }
    }
    if changed && let Some(pair) = pair {
        paired(name, &small, case, pair, &set);
    }
}

#[test]
fn actual_byte_reverse_modules() {
    let out = std::env::var_os("SAKE_REV_OUTPUT_DIR").map(std::path::PathBuf::from);
    let pair = std::env::var_os("SAKE_REV_PAIR_DIR").map(std::path::PathBuf::from);
    assert!(out.is_none() || pair.is_none());
    for (name, code) in [
        ("x64-bswap32", &[0x0F, 0xC8, 0xE2, 0xFC][..]),
        ("x64-bswap64", &[0x48, 0x0F, 0xC8, 0xE2, 0xFB]),
    ] {
        let mut case = super::super::wide::program(code, WARM);
        one::<X64>(name, true, &mut case, 2, out.as_deref(), pair.as_deref(), |cpu, value, rounds| {
            cpu.set_reg(Reg::Rax, value);
            cpu.set_reg(Reg::Rcx, rounds);
        });
    }
    let reg = |at| Gpr::X(Index::new(at).unwrap());
    for (name, word, changed) in [
        ("arm-rev32-w", 0x5AC0_0842, true),
        ("arm-rev32-x", 0xDAC0_0842, true),
        ("arm-rev64-x", 0xDAC0_0C42, true),
        ("arm-rev16-x", 0xDAC0_0442, false),
        ("arm-rbit-x", 0xDAC0_0042, false),
    ] {
        let mut case = super::super::wide_arm64::program(&[word, 0xD100_0421, 0xB5FF_FFC1], WARM);
        one::<Arm64>(name, changed, &mut case, 3, out.as_deref(), pair.as_deref(), |cpu, value, rounds| {
            cpu.set(reg(2), Size::X, value);
            cpu.set(reg(1), Size::X, rounds);
        });
    }
    if let Some(out) = out {
        let source = std::env::current_exe().unwrap();
        assert!(std::fs::copy(&source, out.join("test-executable")).unwrap() > 0);
        std::fs::write(out.join("source-executable"), source.to_str().unwrap()).unwrap();
    }
}
