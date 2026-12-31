//! 一様な量のシフトと要素ごとの量のシフトの、同じ状態になる命令列の実測。
use std::time::Instant;

use sake_arm64::{Cpu, Vreg};
use sake_harness::wide::{Case, reference};
use sake_ssa::arm64::{Arm64, Block};
use sake_ssa::simplify::simplify;
use sake_wasm::abi::Code;
use sake_wasm::wide::head::Head;
use wasmi::Engine;

use crate::wide_module::{Loaded, Table, lifted};
use super::{DATA, entry, module_size, program, shifts};

const ROUNDS: u64 = 8193;
const STEPS: u64 = ROUNDS.strict_mul(5);
const ORDER: [usize; 8] = [1, 0, 0, 1, 0, 1, 1, 0];

fn expected(case: &Case<Cpu>, block: &Block, budget: u64) -> Cpu {
    let mut ram = case.ram.clone();
    let steps = usize::try_from(budget).unwrap();
    let answer = reference(&case.cpu, &mut ram, steps, (block.start, block.end));
    assert_eq!((answer.steps, answer.left, answer.rewritten), (steps, false, false));
    assert!(ram == case.ram);
    answer.cpu
}

fn call(loaded: &mut Loaded<Arm64>, case: &Case<Cpu>, budget: u64, code: Code, expected: &Cpu) -> u128 {
    let start = Instant::now();
    let (why, steps, cpu, ram) = loaded.call(&case.cpu, budget);
    let elapsed = start.elapsed().as_nanos();
    assert_eq!((why, steps, &cpu), (code, budget, expected));
    assert!(ram == case.ram);
    assert_eq!(loaded.store.data().calls, 0);
    elapsed
}

fn run(size: u32, signed: bool, rounded: bool, count: u8) {
    let dup = 0x4E00_0C62 | 1u32.wrapping_shl(size).wrapping_shl(16);
    let mut shift = 0x4E22_4420 | size.wrapping_shl(22);
    if !signed { shift |= 1 << 29; }
    if rounded { shift |= 1 << 12; }
    let add = 0x4E24_8401 | size.wrapping_shl(22);
    // dup v2, x3 または v3[0]; sshl/ushl v0,v1,v2; add v1,v0,v4;
    // sub x1,x1,#1; cbnz x1,-16。V1 は周の間で保持される。
    let cases = [dup, dup ^ 0x800].map(|copy| {
        let mut case = program(&[copy, shift, add, 0xD100_0421, 0xB5FF_FF81], ROUNDS);
        entry(&mut case, DATA, count);
        case.cpu.set_vector(Vreg::new(4), 0xF123_4567_89AB_CDEF_0123_4567_89AB_CDEF);
        case
    });
    assert_eq!(cases[0].cpu, cases[1].cpu);
    assert_eq!(cases[0].ram.bytes.get(4..), cases[1].ram.bytes.get(4..));
    assert_ne!(cases[0].ram.bytes.get(..4), cases[1].ram.bytes.get(..4));
    let blocks = cases.each_ref().map(|case| simplify(&lifted::<Arm64>(case)));
    assert!(blocks.iter().all(|block| block.steps.len() == 5));
    let head = Head::new();
    let metrics = blocks.each_ref().map(|block| module_size(block, &head));
    let counts = blocks.each_ref().map(shifts);
    assert!(counts[1] > 2);
    if rounded {
        assert!(counts[0] > 2);
    } else {
        assert_eq!(counts[0], 2);
        assert!(metrics[0].0 < metrics[1].0 && metrics[0].1 < metrics[1].1);
    }
    let first = [0, 1].map(|i| expected(&cases[i], &blocks[i], 5));
    let final_cpu = [0, 1].map(|i| expected(&cases[i], &blocks[i], STEPS));
    assert_eq!(first[0], first[1]);
    assert_eq!(final_cpu[0], final_cpu[1]);
    let mut nanos = [[0u128; 3]; ORDER.len()];
    for (slot, variant) in nanos.iter_mut().zip(ORDER) {
        let case = &cases[variant];
        let start = Instant::now();
        let engine = Engine::default();
        let mut loaded = Loaded::new(&engine, &head, &blocks[variant], case, Table::Empty);
        slot[0] = start.elapsed().as_nanos();
        slot[1] = call(&mut loaded, case, 5, Code::Short, &first[variant]);
        slot[2] = call(&mut loaded, case, STEPS, Code::Next, &final_cpu[variant]);
    }
    let width = 8u32.wrapping_shl(size);
    let (signed, rounded) = (u8::from(signed), u8::from(rounded));
    println!("uniform width={width} signed={signed} rounded={rounded} count={count} steps={STEPS} bytes_ops={metrics:?} shifts={counts:?} order={ORDER:?} ns={nanos:?}");
}

/// この試験を選んだ実際の実行ファイルを、同じ runner の計測用の場所に写す。
fn capture_executable() {
    let Some(directory) = std::env::var_os("SAKE_UNIFORM_SHIFT_CAPTURE") else { return };
    assert!(matches!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true")));
    let directory = std::fs::canonicalize(directory).unwrap();
    let runner_temp = std::fs::canonicalize(std::env::var_os("RUNNER_TEMP").unwrap()).unwrap();
    assert!(directory.starts_with(&runner_temp) && directory != runner_temp);
    assert!(directory.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("sake-uniform-shift.")));
    let source = std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap();
    let bytes = std::fs::copy(&source, directory.join("test-executable")).unwrap();
    assert_eq!(bytes, std::fs::metadata(&source).unwrap().len());
    std::fs::write(directory.join("source-path"), source.as_os_str().as_encoded_bytes()).unwrap();
    let cwd = std::env::current_dir().unwrap();
    std::fs::write(directory.join("working-dir"), cwd.as_os_str().as_encoded_bytes()).unwrap();
    for name in ["LD_LIBRARY_PATH", "SAKE_TEST_WASM"] {
        if let Some(value) = std::env::var_os(name) {
            std::fs::write(directory.join(name), value.as_encoded_bytes()).unwrap();
        }
    }
}

#[test]
fn uniform_shift_paired_execution() {
    if !matches!(std::env::var("SAKE_UNIFORM_SHIFT_RUN").as_deref(), Ok("1")) {
        capture_executable();
        return;
    }
    for size in 0..4u32 {
        for signed in [false, true] {
            for count in [3, 253] {
                run(size, signed, false, count);
            }
        }
    }
    run(3, true, true, 253);
}
