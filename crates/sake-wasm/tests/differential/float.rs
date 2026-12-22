//! 80 ビットの値のままの x87 (sake_wasm::float): 計算の口が参照実行器の x87 の命令と同じ値・PE・条件の符号を返し、不正確の他の例外が
//! 起きる計算だけを断ることと、その形のブロックが 53 ビットでない精度で module の中に留まり参照実行器と等しいこと。

use proptest::prelude::*;
use sake_cpu::f80::{Class, F80, Integer};
use sake_cpu::fpu::{C1, LazyC1};
use sake_cpu::{Cpu, Reg};
use sake_wasm::compiler::Compiler;
use sake_wasm::float::{Answer, Op, REFUSED, STATUS, STATUS_SHIFT, answer, compute};

use super::harness::{CODE, DATA, Jit, Ram, compare_case, direct, eager, same_for, x87_case};
use super::x87::entry;

/// 命令がメモリの相手に使う番地 (ESP - 16)。
const MEMORY: u32 = DATA + 0x1000 - 16;

/// 計算 `op` をする x87 の命令 (値は ST0 と ST1、メモリの相手は [esp-16])。遅延した C1 は一つの命令ではない。
fn instruction(op: Op) -> Option<&'static [u8]> {
    Some(match op {
        Op::Add => &[0xD8, 0xC1],
        Op::Sub => &[0xD8, 0xE1],
        Op::Mul => &[0xD8, 0xC9],
        Op::Div => &[0xD8, 0xF1],
        Op::Sqrt => &[0xD9, 0xFA],
        Op::Round => &[0xD9, 0xFC],
        Op::Compare => &[0xD8, 0xD1],
        Op::CompareQuiet => &[0xDD, 0xE1],
        Op::FromSingle => &[0xD9, 0x44, 0x24, 0xF0],
        Op::FromDouble => &[0xDD, 0x44, 0x24, 0xF0],
        Op::FromShort => &[0xDF, 0x44, 0x24, 0xF0],
        Op::FromWord => &[0xDB, 0x44, 0x24, 0xF0],
        Op::FromInteger => &[0xDF, 0x6C, 0x24, 0xF0],
        Op::ToSingle => &[0xD9, 0x54, 0x24, 0xF0],
        Op::ToDouble => &[0xDD, 0x54, 0x24, 0xF0],
        Op::ToInteger(Integer::I16) => &[0xDF, 0x54, 0x24, 0xF0],
        Op::ToInteger(Integer::I32) => &[0xDB, 0x54, 0x24, 0xF0],
        Op::ToInteger(Integer::I64) => &[0xDF, 0x7C, 0x24, 0xF0],
        Op::Truncate(Integer::I16) => &[0xDF, 0x4C, 0x24, 0xF0],
        Op::Truncate(Integer::I32) => &[0xDB, 0x4C, 0x24, 0xF0],
        Op::Truncate(Integer::I64) => &[0xDD, 0x4C, 0x24, 0xF0],
        Op::Scale => &[0xD9, 0xFD],
        Op::Exp2Minus1 => &[0xD9, 0xF0],
        Op::Log2 => &[0xD9, 0xF1],
        Op::Log2Plus1 => &[0xD9, 0xF9],
        Op::Atan => &[0xD9, 0xF3],
        Op::Sin => &[0xD9, 0xFE],
        Op::Cos => &[0xD9, 0xFF],
        Op::Tan => &[0xD9, 0xF2],
        Op::Exponent | Op::Significand => &[0xD9, 0xF4],
        Op::Remainder => &[0xD9, 0xF8],
        Op::RemainderNearest => &[0xD9, 0xF5],
        Op::Examine => &[0xD9, 0xE5],
        Op::LazyC1 => return None,
    })
}

/// 計算がメモリに読み書きするバイト数 (レジスタだけなら `None`) と、書くか。
fn memory(op: Op) -> Option<(usize, bool)> {
    match op {
        Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Sqrt | Op::Round | Op::Compare | Op::CompareQuiet | Op::Scale | Op::Exp2Minus1 | Op::Log2 | Op::Log2Plus1 | Op::Atan | Op::Sin | Op::Cos | Op::Tan | Op::Exponent | Op::Significand | Op::Remainder | Op::RemainderNearest | Op::Examine | Op::LazyC1 => None,
        Op::FromShort => Some((2, false)),
        Op::FromSingle | Op::FromWord => Some((4, false)),
        Op::FromDouble | Op::FromInteger => Some((8, false)),
        Op::ToInteger(Integer::I16) | Op::Truncate(Integer::I16) => Some((2, true)),
        Op::ToSingle | Op::ToInteger(Integer::I32) | Op::Truncate(Integer::I32) => Some((4, true)),
        Op::ToDouble | Op::ToInteger(Integer::I64) | Op::Truncate(Integer::I64) => Some((8, true)),
    }
}

/// 参照実行器が、下位桁あふれの他の例外を隠した制御語 `control` (下位桁あふれは `control` のとおり) で計算 `op` の命令を一つ実行した答え (値は使う幅だけ)。
fn reference(op: Op, control: u16, a: F80, b: F80) -> Answer {
    let at = usize::try_from(MEMORY.checked_sub(CODE).unwrap()).unwrap();
    let mut ram = Ram::new(false);
    let Some(code) = instruction(op) else {
        // 制御語の代わりに演算の番号、二つの値の仮数に倍精度のビット。
        let lazy = LazyC1::from_code(u32::from(control));
        return lazy.map_or(Answer { value: 0, meta: REFUSED }, |lazy| Answer { value: 0, meta: if lazy.up(a.significand, b.significand) { u32::from(C1) << STATUS_SHIFT } else { 0 } });
    };
    ram.bytes[..code.len()].copy_from_slice(code);
    let mut cpu = Cpu::new(CODE);
    cpu.set_reg(Reg::Esp, MEMORY.checked_add(16).unwrap());
    cpu.fpu.set_control(control | 0x2F);
    let loads = matches!(memory(op), Some((_, false)));
    if loads {
        ram.bytes[at..at.checked_add(8).unwrap()].copy_from_slice(&a.significand.to_le_bytes());
    } else {
        cpu.fpu.push(b);
        cpu.fpu.push(a);
    }
    let ran = sake_cpu::exec::run(&mut cpu, &mut ram, None, 1);
    assert_eq!(ran.steps, 1, "{op:?}: {ran:?}");
    let status = cpu.fpu.status();
    let nan = |value: F80| matches!(value.class(), Class::Quiet | Class::Signaling | Class::Unsupported);
    let beyond_one = (a.sign_exponent & 0x7FFF, a.significand) > (0x3FFF, 1 << 63) && a.sign_exponent & 0x7FFF != 0x7FFF;
    // 命令が結果か条件の符号の一部を書かない値: F2XM1 の 1 を越える大きさ、三角関数の範囲の外 (C2)、NaN の余り。NaN の正接は、
    // 1 の代わりに NaN を積む。
    let unwritten = (op == Op::Exp2Minus1 && beyond_one)
        || (matches!(op, Op::Sin | Op::Cos | Op::Tan) && status & 0x400 != 0)
        || (op == Op::Tan && nan(a))
        || (matches!(op, Op::Remainder | Op::RemainderNearest) && (nan(a) || nan(b)));
    if status & 0x1F != 0 || unwritten {
        return Answer { value: 0, meta: REFUSED };
    }
    let shown = u32::from(status & STATUS) << STATUS_SHIFT;
    if let Some((len, true)) = memory(op) {
        let mut bytes = [0u8; 8];
        bytes[..len].copy_from_slice(&ram.bytes[at..at.checked_add(len).unwrap()]);
        return Answer { value: u64::from_le_bytes(bytes), meta: shown };
    }
    if matches!(op, Op::Compare | Op::CompareQuiet | Op::Examine) {
        return Answer { value: 0, meta: shown };
    }
    // FPTAN は 1 を、FXTRACT は仮数を、結果の上に積む。
    let F80 { significand, sign_exponent } = cpu.fpu.st(u8::from(matches!(op, Op::Tan | Op::Exponent))).unwrap();
    Answer { value: significand, meta: shown | u32::from(sign_exponent) }
}

/// 80 ビットの値: 任意のビット、倍精度・単精度の範囲の境の近く、小さな整数と半端、特別な値。
fn number() -> impl Strategy<Value = F80> {
    prop_oneof![
        3 => (any::<u64>(), 0x3FC0u16..0x4040, any::<bool>()).prop_map(|(bits, exponent, negative)| F80 { significand: bits | 1 << 63, sign_exponent: exponent | if negative { 0x8000 } else { 0 } }),
        2 => any::<f64>().prop_map(|value| F80::from_f64_bits(value.to_bits()).value),
        2 => (-70_000i64..70_000, 0u16..3).prop_map(|(value, halves)| {
            let whole = F80::from_i64(value);
            F80 { sign_exponent: if value == 0 { whole.sign_exponent } else { whole.sign_exponent.wrapping_sub(halves) }, ..whole }
        }),
        1 => (any::<u64>(), any::<u16>()).prop_map(|(significand, sign_exponent)| F80 { significand, sign_exponent }),
        1 => (any::<u64>(), prop::sample::select(vec![0u16, 1, 0x3C00, 0x3C01, 0x3F80, 0x3F81, 0x407E, 0x407F, 0x43FE, 0x43FF, 0x7FFE, 0x7FFF, 0x8000, 0xFFFF]))
            .prop_map(|(bits, sign_exponent)| F80 { significand: bits | 1 << 63, sign_exponent }),
        1 => prop::sample::select(vec![F80::ZERO, F80::ONE, F80::INDEFINITE, F80 { significand: 1 << 63, sign_exponent: 0x7FFF }, F80 { significand: 1, sign_exponent: 0 }]),
    ]
}

/// 計算の番号は 0 から並び、番号から同じ計算に戻る。知らない番号は断る。
#[test]
fn float_numbers_round_trip() {
    for (number, op) in (0u32..).zip(Op::ALL) {
        assert_eq!((op.number(), Op::from_number(number)), (number, Some(op)));
    }
    let past = u32::try_from(Op::ALL.len()).unwrap();
    assert_eq!((Op::from_number(past), Op::from_number(u32::MAX)), (None, None));
    assert_eq!(answer([-1, 0x37F], [(0, 0); 2]).meta, REFUSED);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 60_000, ..ProptestConfig::default() })]

    /// 計算の口は、どの精度・丸め・値でも、参照実行器の x87 の命令と同じ値・PE・条件の符号を返し、不正確の他の例外が
    /// 起きるか結果を書かない命令だけを断る。
    #[test]
    fn float_answers_match_the_reference_instructions(which in 0usize..Op::ALL.len(), control in any::<u16>(), a in number(), b in number()) {
        let op = Op::ALL[which];
        // 遅延した C1 の制御語は演算の番号 (知っている番号と、その外)。
        let control = if op == Op::LazyC1 { control % 14 } else { control };
        let mut got = compute(op, control, a, b);
        if let Some((len, true)) = memory(op) {
            let mut bytes = got.value.to_le_bytes();
            bytes[len..].fill(0);
            got.value = u64::from_le_bytes(bytes);
        }
        prop_assert_eq!(got, reference(op, control, a, b), "{:?} {:#06x} {:?} {:?}", op, control, a, b);
    }
}

/// 正確で小さすぎる結果 (最小の正規化数の半分) は、下位桁あふれを隠していれば答え、隠していなければ断る (参照実行器は指数をずらした値を書いて
/// 下位桁あふれを起こす)。その計算のブロックも参照実行器と等しい。
#[test]
fn an_exact_tiny_result_is_refused_only_while_underflow_is_unmasked() {
    let (least, half) = (F80 { significand: 1 << 63, sign_exponent: 1 }, F80::from_f64_bits(0.5f64.to_bits()).value);
    for (control, refused) in [(0x037F_u16, false), (0x036F, true)] {
        let got = compute(Op::Mul, control, least, half);
        assert_eq!((got.meta & REFUSED != 0, got), (refused, reference(Op::Mul, control, least, half)), "{control:#06x}");
        // fmul st0,st1
        let (ram, mut cpu) = entry(&[0xD8, 0xC9], &[], &[1.0, 0.5], control, 0);
        let mut parts = cpu.fpu.parts();
        parts.regs[usize::from(parts.top)] = least;
        cpu.fpu.set_parts(parts);
        same_for(&mut direct(), &ram, cpu, None, 1);
    }
}

/// `make` の統括で、入口の制御語の精度を `precision` (PC のビット) にした x87 の列を二度ずつ参照実行器と比べ、統括の数を足す。
fn cases(seeds: u64, precision: u16, make: fn() -> Jit) -> sake_meter::jit::Stats {
    let mut total = sake_meter::jit::Stats::default();
    for seed in 0..seeds {
        let mut translator = make();
        let count = 1usize.wrapping_add(usize::try_from(seed % 12).unwrap());
        for _ in 0..2 {
            let mut case = x87_case(seed, count);
            case.cpu.fpu.set_control(case.cpu.fpu.control() & !0x300 | precision);
            compare_case(seed, case, &mut translator).unwrap();
        }
        let stats = translator.stats();
        total.optimized = total.optimized.wrapping_add(stats.optimized);
        total.optimized_steps = total.optimized_steps.wrapping_add(stats.optimized_steps);
    }
    total
}

/// 64 ビットと 24 ビットの精度の x87 の命令の列 (特別な値・丸めの方向・隠していない例外・スタックの誤り・頁を跨ぐアクセスを含む)
/// を、値を 80 ビットのまま持つブロックで何周も走らせても、参照実行器と止まり方・命令の数・x87 の状態・メモリまで等しい。
#[test]
fn extended_blocks_run_the_same_as_the_reference() {
    let makes: [(u16, fn() -> Jit); 3] = [(0x300, direct), (0, direct), (0x300, eager)];
    for (precision, make) in makes {
        let total = cases(1500, precision, make);
        assert!(total.optimized > 500, "最適化の段のブロックが {} 個", total.optimized);
        assert!(total.optimized_steps > 20_000, "最適化の段が実行した命令が {} 個", total.optimized_steps);
    }
}

/// 64 ビットと 24 ビットの精度のブロックは、PE が立っていなくても、どの丸めの方向でも、倍精度で表せない値でも module の中に
/// 留まる (不正確の他の例外が無ければ参照実行器へ抜けない)。
#[test]
fn extended_blocks_stay_in_the_module_at_every_precision_and_rounding() {
    // fild dword [esp-8]; fmul st0,st0; fdiv st0,st2; faddp st1,st0; fst qword [esp-16]; fld qword [esp-16]; fcomp st2; fnstsw ax;
    // fld1; fadd st0,st1; fxch st1; fchs; fabs; fistp dword [esp-20]; fldcw [esp-24]; fist word [esp-28]; frndint; fsqrt; fadd st0,st1
    let body = [
        0xDB, 0x44, 0x24, 0xF8, 0xD8, 0xC8, 0xD8, 0xF2, 0xDE, 0xC1, 0xDD, 0x54, 0x24, 0xF0, 0xDD, 0x44, 0x24, 0xF0, 0xD8, 0xDA, 0xDF, 0xE0, 0xD9, 0xE8, 0xD8, 0xC1, 0xD9, 0xC9, 0xD9, 0xE0,
        0xD9, 0xE1, 0xDB, 0x5C, 0x24, 0xEC, 0xD9, 0x6C, 0x24, 0xE8, 0xDF, 0x54, 0x24, 0xE4, 0xD9, 0xFC, 0xD9, 0xFA, 0xD8, 0xC1,
    ];
    for control in [0x137F_u16, 0x037F, 0x0F7F, 0x077F, 0x0B7F, 0x007F, 0x0C7F] {
        for status in [0u16, 0x20] {
            let (ram, cpu) = entry(&body, &[(8, &7u32.to_le_bytes()), (24, &control.to_le_bytes())], &[1.1, 3.0], control, status);
            let mut translator = direct();
            for _ in 0..2 {
                same_for(&mut translator, &ram, cpu, None, 300);
            }
            let stats = translator.stats();
            assert!(stats.optimized_steps == 600 && stats.fallbacks.inside == 0, "{control:#06x} {status:#x}: {stats:?}");
        }
    }
}

/// 53 ビットの精度で作った倍精度の形のブロックは、抜けても (非正規化数の読み込み) その形のまま。他の精度で抜けたら 80 ビットの形に
/// 作り直され、53 ビットの精度に戻ってもその形のままで、どの場合も参照実行器と等しい。他の精度の間に作るブロックは初めから
/// 80 ビットの形で、x87 を触らないブロックは命令が同じ。
#[test]
fn a_block_leaving_for_its_precision_is_rebuilt_in_the_extended_form() {
    // fld dword [esp-8]; fmul st0,st1; fstp st0
    let body = [0xD9, 0x44, 0x24, 0xF8, 0xD8, 0xC9, 0xDD, 0xD8];
    let (denormal, one) = (1u32.to_le_bytes(), 1.0f32.to_le_bytes());
    let made = |compiler: Compiler, ram: &Ram| compiler.compile(CODE, &ram.bytes[..body.len().checked_add(2).unwrap()], None).unwrap().block;
    let run = |translator: &mut Jit, data: &[u8], control: u16| {
        let (ram, cpu) = entry(&body, &[(8, data)], &[1.1], control, 0x20);
        same_for(translator, &ram, cpu, None, 100);
        (translator.block(CODE).unwrap().clone(), ram)
    };
    let mut translator = direct();
    let (block, ram) = run(&mut translator, &denormal, 0x027F);
    let (double, extended) = (made(Compiler::default(), &ram), made(Compiler::extended(), &ram));
    assert_ne!(double.wasm, extended.wasm);
    assert!(translator.stats().fallbacks.inside > 10);
    assert_eq!(block, double);
    // 値は別のメモリに置くので、同じ置き場で走らせ続けるために制御語だけを変える。
    let (ram, mut cpu) = entry(&body, &[(8, &one)], &[1.1], 0x027F, 0x20);
    let mut translator = direct();
    let mut memory = ram.clone();
    for (control, form) in [(0x027F, &double), (0x037F, &extended), (0x027F, &extended)] {
        cpu.fpu.set_control(control);
        let (mut expected, mut other) = (cpu, memory.clone());
        let ran = sake_cpu::exec::run(&mut expected, &mut other, None, 100);
        assert_eq!(translator.run(&mut cpu, &mut memory, None, 100).unwrap(), ran);
        assert_eq!((cpu, &memory), (expected, &other));
        assert_eq!(translator.block(CODE), Some(form), "{control:#06x}");
    }
    assert_eq!(run(&mut direct(), &one, 0x037F).0, extended);
}

/// 80 ビットの形でしか計算できない命令 (80 ビットの読み書き、定数、三角関数・対数・べき乗、FSCALE・FXTRACT・余り、FXAM・FNCLEX) は、
/// どの精度・丸めの方向でも module の中で計算し (参照実行器へ抜けない)、参照実行器と等しい。
#[test]
fn wide_instructions_stay_in_the_module_at_every_precision_and_rounding() {
    let bodies: [&[u8]; 6] = [
        // fldpi; fldl2e; fldl2t; fldlg2; fldln2; faddp ×4; fstp tbyte [esp-40]; fld tbyte [esp-40]; fxam; fnstsw ax; fnclex; fstp st0
        &[
            0xD9, 0xEB, 0xD9, 0xEA, 0xD9, 0xE9, 0xD9, 0xEC, 0xD9, 0xED, 0xDE, 0xC1, 0xDE, 0xC1, 0xDE, 0xC1, 0xDE, 0xC1, 0xDB, 0x7C, 0x24, 0xD8, 0xDB, 0x6C, 0x24, 0xD8, 0xD9, 0xE5, 0xDF, 0xE0,
            0xDB, 0xE2, 0xDD, 0xD8,
        ],
        // fld1; fld st1; fyl2x; fld st0; frndint; fsub st1,st0; fxch; f2xm1; fld1; faddp; fscale; fstp st1; fstp st0 (べき乗)
        &[0xD9, 0xE8, 0xD9, 0xC1, 0xD9, 0xF1, 0xD9, 0xC0, 0xD9, 0xFC, 0xDC, 0xE9, 0xD9, 0xC9, 0xD9, 0xF0, 0xD9, 0xE8, 0xDE, 0xC1, 0xD9, 0xFD, 0xDD, 0xD9, 0xDD, 0xD8],
        // fld st0; fsin; fnstsw ax; fstp st0; fld st0; fcos; fnstsw ax; fstp st0; fld st0; fptan; fnstsw ax; fstp st0; fstp st0
        &[
            0xD9, 0xC0, 0xD9, 0xFE, 0xDF, 0xE0, 0xDD, 0xD8, 0xD9, 0xC0, 0xD9, 0xFF, 0xDF, 0xE0, 0xDD, 0xD8, 0xD9, 0xC0, 0xD9, 0xF2, 0xDF, 0xE0, 0xDD, 0xD8, 0xDD, 0xD8,
        ],
        // fld st0; fsincos; fnstsw ax; fpatan; fnstsw ax; fstp st0
        &[0xD9, 0xC0, 0xD9, 0xFB, 0xDF, 0xE0, 0xD9, 0xF3, 0xDF, 0xE0, 0xDD, 0xD8],
        // fld st1; fld st1; fprem; fnstsw ax; fstp st0; fld st1; fprem1; fnstsw ax; fstp st1; fxtract; faddp; fnstsw ax; fstp st0
        &[
            0xD9, 0xC1, 0xD9, 0xC1, 0xD9, 0xF8, 0xDF, 0xE0, 0xDD, 0xD8, 0xD9, 0xC1, 0xD9, 0xF5, 0xDF, 0xE0, 0xDD, 0xD9, 0xD9, 0xF4, 0xDE, 0xC1, 0xDF, 0xE0, 0xDD, 0xD8,
        ],
        // fld1; fld dword [esp-8]; fyl2xp1; fnstsw ax; fstp st0
        &[0xD9, 0xE8, 0xD9, 0x44, 0x24, 0xF8, 0xD9, 0xF9, 0xDF, 0xE0, 0xDD, 0xD8],
    ];
    for body in bodies {
        for control in [0x027F_u16, 0x137F, 0x0F7F, 0x077F, 0x0B7F, 0x007F] {
            for status in [0u16, 0x20] {
                let (ram, cpu) = entry(body, &[(8, &0.2f32.to_le_bytes())], &[1.1, 0.3], control, status);
                let mut translator = direct();
                for _ in 0..2 {
                    same_for(&mut translator, &ram, cpu, None, 300);
                }
                let stats = translator.stats();
                // 実行量の尽きる終わりの一周だけは参照実行器が実行する。
                assert!(stats.optimized_steps > 540 && stats.fallbacks.inside == 0, "{body:02x?} {control:#06x} {status:#x}: {stats:?}");
            }
        }
    }
}

/// 53 ビットの精度でも、80 ビットの形でしか計算できない命令を持つブロックは初めから 80 ビットの形で作り、持たないブロックは
/// 倍精度の形のまま。80 ビットの形にしかならない入口は、倍精度の形の module に一緒には入らない。
#[test]
fn blocks_with_wide_instructions_take_the_extended_form() {
    // fld st0; fmul st0,st0; (fldpi; fstp st0;) fstp st0
    let (plain, wide): (&[u8], &[u8]) = (&[0xD9, 0xC0, 0xD8, 0xC8, 0xDD, 0xD8], &[0xD9, 0xC0, 0xD8, 0xC8, 0xD9, 0xEB, 0xDD, 0xD8, 0xDD, 0xD8]);
    for (body, compiler) in [(plain, Compiler::default()), (wide, Compiler::extended())] {
        for make in [direct, eager] {
            let (ram, cpu) = entry(body, &[], &[1.1], 0x027F, 0x20);
            let made = compiler.compile(CODE, &ram.bytes[..body.len().checked_add(2).unwrap()], None).unwrap().block;
            let mut translator = make();
            same_for(&mut translator, &ram, cpu, None, 100);
            assert_eq!(translator.block(CODE), Some(&made), "{body:02x?}");
            // baseline の一周だけは x87 の命令ごとに抜ける。
            assert!(translator.stats().fallbacks.inside < 6, "{body:02x?}: {:?}", translator.stats());
        }
    }
}

/// 倍精度の形のブロックが遅延した C1 は、続く 80 ビットの形のブロックの入口で作り、参照実行器へ抜けずに FNSTSW が読む。
#[test]
fn a_deferred_c1_is_settled_at_the_entry_of_an_extended_block() {
    // fld st0; 計算; jmp +0; fnstsw word [esp-32]; fldpi; fstp st0; fstp st0
    let calculations: [&[u8]; 8] = [
        &[0xD8, 0xF2],             // fdiv st0,st2
        &[0xD8, 0xFA],             // fdivr st0,st2
        &[0xD8, 0xC2],             // fadd st0,st2
        &[0xD8, 0xE2],             // fsub st0,st2
        &[0xD8, 0xCA],             // fmul st0,st2
        &[0xD9, 0xFA],             // fsqrt
        &[0xD9, 0xFC],             // frndint
        &[0xDB, 0x54, 0x24, 0xE8], // fist dword [esp-24]
    ];
    for calculation in calculations {
        for (a, b) in [(1.1, 3.0), (1.7, 3.0), (2.3, 0.7)] {
            let body = [&[0xD9, 0xC0], calculation, &[0xEB, 0x00, 0xDD, 0x7C, 0x24, 0xE0, 0xD9, 0xEB, 0xDD, 0xD8, 0xDD, 0xD8]].concat();
            let (ram, cpu) = entry(&body, &[], &[a, b], 0x027F, 0x20);
            // 入口のブロックの後だけで止め、FNSTSW の書いた値を比べる。
            for budget in [4, 300] {
                let mut translator = direct();
                same_for(&mut translator, &ram, cpu, None, budget);
                assert_eq!(translator.stats().fallbacks.inside, 0, "{calculation:02x?} {a} {b}: {:?}", translator.stats());
            }
        }
    }
}
