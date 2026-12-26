//! x87 の速い経路の境の値: 範囲の境の値 (単精度に収まる最大・最小の正規化数、整数の下限、倍精度の指数の両端) は
//! 最適化の段の module の中で計算し (参照実行器へ抜けない)、スタックが全て埋まった入口で積む命令は参照実行器と
//! 同じスタックの誤りになる。0 への切り捨ても PE を立て、周をまたぐ遅延した C1 は home を書き換える前の値で作る。

use sake_cpu::Reg;

use super::harness::{CODE, DATA, Ram};
use super::tier::ram_matches;

/// `body` に先頭へ戻る分岐を足し、ESP の下に `data` (ESP からの位置とバイト) を置いて、`stack` (ST0 から) を積み、
/// 制御語 `control`・状態語の PE `status` の状態から 300 命令を、参照実行器と比べて二度走らせる。統括の数を返す
/// (抜けなければ module の中の命令は二度で 600 近く、中から抜けるのは実行量の尽きたところなど数回だけ)。
fn looped(body: &[u8], data: &[(u32, &[u8])], stack: &[f64], control: u16, status: u16) -> sake_meter::jit::Stats {
    let (ram, cpu) = entry(body, data, stack, control, status);
    ram_matches(&ram, cpu, 300).stats()
}

/// [`looped`] の入口: `body` に先頭へ戻る分岐を足した命令、ESP の下の `data`、積んだ `stack`、制御語 `control`、状態語の PE `status`。
pub(super) fn entry(body: &[u8], data: &[(u32, &[u8])], stack: &[f64], control: u16, status: u16) -> (Ram, sake_cpu::Cpu) {
    let mut code = body.to_vec();
    let back = i8::try_from(code.len().checked_add(2).unwrap()).unwrap().wrapping_neg().to_le_bytes()[0];
    code.extend([0xEB, back]);
    let esp = DATA.checked_add(0x1000).unwrap();
    let mut ram = Ram::new(false);
    ram.bytes[..code.len()].copy_from_slice(&code);
    for (below, bytes) in data {
        let at = usize::try_from(esp.checked_sub(*below).unwrap().checked_sub(CODE).unwrap()).unwrap();
        ram.bytes[at..at.checked_add(bytes.len()).unwrap()].copy_from_slice(bytes);
    }
    let mut cpu = sake_cpu::Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, esp);
    cpu.fpu.set_control(control);
    for value in stack.iter().rev() {
        cpu.fpu.push(sake_cpu::f80::F80::from_f64_bits(value.to_bits()).value);
    }
    cpu.fpu.set_status_bits(sake_cpu::Masked { mask: 0x20, value: status });
    (ram, cpu)
}

/// 速い経路の制御語 (倍精度・最近への丸め・全て隠す) と PE の立った状態で [`looped`] を走らせる。
fn run(body: &[u8], data: &[(u32, &[u8])], stack: &[f64]) -> sake_meter::jit::Stats {
    looped(body, data, stack, 0x027F, 0x20)
}

/// スタックの形が周の終わりに入口と同じ x87 のループ (周を module の中で繰り返す) を、速い経路の制御語と状態語、
/// 遅い経路になる制御語 (64 ビットの精度・丸めの方向・PE が立っていない) と、空きの欄・倍精度で表せない値で走らせても、
/// 参照実行器と等しい。
#[test]
fn x87_loops_run_the_same_as_the_reference() {
    // fild dword [esp-8]; fmul st0,st0; fdiv st0,st2; faddp st1,st0; fst qword [esp-16]; fld qword [esp-16]; fstp st0
    let float_loop = [0xDB, 0x44, 0x24, 0xF8, 0xD8, 0xC8, 0xD8, 0xF2, 0xDE, 0xC1, 0xDD, 0x54, 0x24, 0xF0, 0xDD, 0x44, 0x24, 0xF0, 0xDD, 0xD8];
    // fld st0; fcomp st2; fnstsw ax; sahf; fxch st1; fcmovb st0,st1; fist dword [esp-20]; fldcw [esp-24]; fsqrt; frndint; fchs; fabs;
    // fst dword [esp-28]
    let mixed = [
        0xD9, 0xC0, 0xD8, 0xDA, 0xDF, 0xE0, 0x9E, 0xD9, 0xC9, 0xDA, 0xC1, 0xDB, 0x54, 0x24, 0xEC, 0xD9, 0x6C, 0x24, 0xE8, 0xD9, 0xFA, 0xD9, 0xFC, 0xD9, 0xE0, 0xD9, 0xE1, 0xD9, 0x54, 0x24,
        0xE4,
    ];
    // fld1; fadd st0,st1; fcomip st0,st1; fld1; faddp st1,st0
    let flags = [0xD9, 0xE8, 0xD8, 0xC1, 0xDF, 0xF1, 0xD9, 0xE8, 0xDE, 0xC1];
    for body in [&float_loop[..], &mixed[..], &flags[..]] {
        for control in [0x027F_u16, 0x037F, 0x067F, 0x0A7F, 0x0E7F, 0x0273, 0x125F] {
            let (seven, word) = (7u32.to_le_bytes(), u32::from(control ^ 0x0C00).to_le_bytes());
            for (status, values) in [(0x20u16, [1.5, 3.0, 0.25]), (0, [2.0, 7.0, 1.0]), (0x20, [1e300, 3.0, 1e-300]), (0x20, [0.0, -0.0, 5.0])] {
                for depth in [3usize, 2] {
                    let stats = looped(body, &[(8, &seven), (24, &word)], &values[..depth], control, status);
                    // 速い経路の制御語・PE・正規化数なら、二度目の 300 命令の殆どを最適化の段が module の中で回す。
                    if control == 0x027F && status == 0x20 && values[0] == 1.5 {
                        assert!(stats.optimized_steps > 450 && stats.fallbacks.inside < 100, "{body:x?}: {stats:?}");
                    }
                }
            }
        }
    }
}

/// 範囲の境の値は、最適化の段が抜けずに計算する: FST m32 の単精度の最大の有限の値の近く・最小の正規化数の近く、
/// FIST の 16・32・64 ビットの整数の下限 (-32768 は全ての幅に収まる)、入口で読む倍精度の最大の値と最小の正規化数。
#[test]
fn x87_range_edges_stay_in_the_optimizing_tier() {
    // fld dword [esp-8]; fstp dword [esp-12]
    let single = [0xD9, 0x44, 0x24, 0xF8, 0xD9, 0x5C, 0x24, 0xF4];
    // fld qword [esp-16]; fist word [esp-20]; fist dword [esp-24]; fistp qword [esp-32]
    let integers = [0xDD, 0x44, 0x24, 0xF0, 0xDF, 0x54, 0x24, 0xEC, 0xDB, 0x54, 0x24, 0xE8, 0xDF, 0x7C, 0x24, 0xE0];
    // fst qword [esp-16] (入口の ST0 を読む)
    let entry = [0xDD, 0x54, 0x24, 0xF0];
    let mut cases: Vec<(&[u8], Vec<u8>, Vec<f64>)> = Vec::new();
    for value in [3.0e38f32, -3.4e38, 1.5, 1.2e-38, -1.2e-38] {
        cases.push((&single, value.to_le_bytes().to_vec(), Vec::new()));
    }
    cases.push((&integers, (-32_768.0f64).to_le_bytes().to_vec(), Vec::new()));
    for value in [f64::MAX, -f64::MAX, f64::MIN_POSITIVE, -f64::MIN_POSITIVE] {
        cases.push((&entry, Vec::new(), vec![value]));
    }
    for (body, bytes, stack) in cases {
        let below = if body.len() == single.len() { 8 } else { 16 };
        let stats = run(body, &[(below, &bytes)], &stack);
        assert!(stats.optimized_steps > 550 && stats.fallbacks.inside < 10, "{body:02X?} {bytes:02X?} {stack:?}: {stats:?}");
    }
}

/// 入口でスタックが全て埋まっていれば、積む命令 (FLD1) は参照実行器と同じくスタックの誤り (積む先が埋まり) になり、
/// 一つ空いていれば最適化の段で計算する。
#[test]
fn x87_pushes_onto_a_full_stack_fault_like_the_reference() {
    // fld1; fstp st0
    let body = [0xD9, 0xE8, 0xDD, 0xD8];
    run(&body, &[], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    let stats = run(&body, &[], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    assert!(stats.optimized_steps > 550 && stats.fallbacks.inside < 10, "{stats:?}");
}

/// 0 への切り捨て (FISTTP) も正確でなければ PE を立てる: PE の立っていない入口で小さな値や端数を切り捨てても、参照実行器と
/// 同じ状態語になる (PE が立っていれば最適化の段で計算する)。
#[test]
fn x87_truncating_stores_set_precision_like_the_reference() {
    // fld st0; fisttp dword [esp-16]
    let body = [0xD9, 0xC0, 0xDB, 0x4C, 0x24, 0xF0];
    for value in [1e-204, -2.5, 3.0] {
        looped(&body, &[], &[value], 0x027F, 0);
        let stats = run(&body, &[], &[value]);
        assert!(stats.optimized_steps > 550 && stats.fallbacks.inside < 10, "{value}: {stats:?}");
    }
}

/// x87 の命令の列を最適化の段で訳した module は、f64 の局所変数を必要な数だけ持つ: 置いた f64 の局所変数は
/// どれも読むか書く (命令ごとの新しい値の数を多く数えれば、使わない局所変数が残る)。
#[test]
fn x87_modules_declare_only_used_float_locals() {
    let head = sake_wasm::head::Head::new(sake_wasm::head::Imports::Memory);
    let mut checked = 0u32;
    for seed in 0..600u64 {
        let mut ram = super::harness::x87_case(seed, 1usize.wrapping_add(usize::try_from(seed % 12).unwrap())).ram;
        let block = sake_ssa::simplify::simplify(&sake_ssa::lift::lift(&mut ram, CODE, None, sake_cpu::exec::BlockLimit::MAX));
        let Some(wasm) = sake_wasm::tier::module(&head, &block) else { continue };
        // 局所変数の番号は引数の後から。
        let (mut params, mut function) = (Vec::new(), None);
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            let payload = payload.unwrap();
            if let wasmparser::Payload::TypeSection(types) = &payload {
                for ty in types.clone().into_iter_err_on_gc_types() {
                    params.push(u32::try_from(ty.unwrap().params().len()).unwrap());
                }
            }
            if let wasmparser::Payload::FunctionSection(functions) = payload {
                function = functions.into_iter().next().map(Result::unwrap);
            }
        }
        let first = params[usize::try_from(function.unwrap()).unwrap()];
        for payload in wasmparser::Parser::new(0).parse_all(&wasm) {
            let wasmparser::Payload::CodeSectionEntry(entry) = payload.unwrap() else { continue };
            let mut floats = sake_ordered::BTreeSet::new();
            let mut index = first;
            for local in entry.get_locals_reader().unwrap() {
                let (count, ty) = local.unwrap();
                if ty == wasmparser::ValType::F64 {
                    floats.extend(index..index.checked_add(count).unwrap());
                }
                index = index.checked_add(count).unwrap();
            }
            for op in entry.get_operators_reader().unwrap() {
                if let wasmparser::Operator::LocalGet { local_index } | wasmparser::Operator::LocalSet { local_index } | wasmparser::Operator::LocalTee { local_index } = op.unwrap() {
                    floats.remove(&local_index);
                }
            }
            assert!(floats.is_empty(), "種 {seed}: 使わない f64 の局所変数 {floats:?} {:?}", block.effects.iter().filter_map(|e| if let sake_ssa::ir::Effect::X87(s) = e { Some(s.op) } else { None }).collect::<Vec<_>>());
            checked = checked.wrapping_add(1);
        }
    }
    assert!(checked > 300, "確かめた module が {checked} 個");
}

/// 周をまたぐ遅延した C1 は周の中の値 (入口の値の home を含む) で作る: 周の終わりに home を書き換えても、前の周の C1 は
/// 書き換える前の値 (FSUBR の前の ST0) の丸めで、周の途中のどこで抜けても参照実行器と同じ状態語になる。
#[test]
fn x87_carried_c1_reads_the_values_before_the_homes_change() {
    let tiny = 0x0080_0000u32.to_le_bytes();
    // fnstcw [esp-8]; fsubr dword [esp-16] (ST0 = 最小の単精度の正規化数 - ST0 は、周ごとに 10 と -10 へ丸める)
    let body = [0xD9, 0x7C, 0x24, 0xF8, 0xD8, 0x6C, 0x24, 0xF0];
    for c1 in [0u16, 0x200] {
        let (ram, mut cpu) = entry(&body, &[(16, &tiny)], &[10.0], 0x027F, 0x20);
        cpu.fpu.set_status_bits(sake_cpu::Masked { mask: 0x200, value: c1 });
        for budget in 1..40 {
            ram_matches(&ram, cpu, budget);
        }
    }
}

/// x87 FADD のメモリ入力が SNaN なら、ST0 の QNaN を選んで IE を立てる。
/// 同じ入力の quiet bit だけを立てると、大きい payload の方を選び、IE は立てない。
/// AMD EPYC 9V74 の x87 命令で、結果の全ビットと IE を確かめた。
#[test]
fn x87_memory_signaling_nan_keeps_the_quiet_operand_payload() {
    use sake_cpu::f80::F80;

    let quiet = 0x7FF8_0000_0000_0001_u64;
    let quiet_larger = 0x7FF8_0000_0000_0100_u64;
    let signaling_larger = 0x7FF0_0000_0000_0100_u64;
    let body = [0xDC, 0x44, 0x24, 0xF8]; // fadd qword [esp-8]
    for (source, expected, invalid) in [(signaling_larger, quiet, 1), (quiet_larger, quiet_larger, 0)] {
        let data = source.to_le_bytes();
        let (ram, cpu) = entry(&body, &[(8, &data)], &[f64::from_bits(quiet)], 0x037F, 0);
        let (_, got) = super::harness::same_for(&mut super::harness::direct(), &ram, cpu, None, 1);
        assert_eq!(got.fpu.st(0), Some(F80::from_f64_bits(expected).value));
        assert_eq!(got.fpu.status() & 0x3F, invalid);
    }
}
