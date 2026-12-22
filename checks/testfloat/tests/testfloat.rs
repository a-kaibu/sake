//! sake_cpu::f80 を Berkeley TestFloat 3e (SoftFloat 3e、8086-SSE の NaN の規則、小ささは丸めた後) の
//! extF80 の試験と比べる。値と例外のフラグの両方が同じでなければならない (DE は SoftFloat に無いので
//! 比べない)。
//!
//! - 四則と平方根: 精度 (TestFloat の -precision32/64/80 = 制御語の PC の 24・53・64 ビット) と
//!   丸めの方向 4 つの全ての組。
//! - f32・f64・i32・i64 との変換、整数への丸め (-exact: FRNDINT・FIST は不正確を知らせる)。
//! - 比較 (FCOM の形 = signaling、FUCOM の形 = quiet)。
//!
//! 387 が受け付けない形 (整数ビットの無い unnormal、pseudo-NaN、pseudo-infinity) のオペランドは
//! SoftFloat が計算し、x87 は無効な演算にするので外す (f80 の試験が別に確かめる)。
//!
//! testfloat_gen が無ければ失敗する (checks/testfloat/build.sh で作る。TF_GEN で場所を変えられる)。
//! TF_LEVEL=2 で TestFloat の level 2 (ずっと長い)。
use sake_cpu::f80::{Class, Exceptions, F80, Integer, Precision, Rounding};
use std::cmp::Ordering;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn generator() -> PathBuf {
    let path = std::env::var("TF_GEN").map_or_else(|_| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/testfloat/testfloat_gen")), PathBuf::from);
    assert!(path.exists(), "testfloat_gen が無い: checks/testfloat/build.sh で作る ({})", path.display());
    path
}

const ROUNDINGS: [(Rounding, &str); 4] =
    [(Rounding::Nearest, "-rnear_even"), (Rounding::Down, "-rmin"), (Rounding::Up, "-rmax"), (Rounding::Zero, "-rminMag")];
const PRECISIONS: [(Precision, &str); 3] =
    [(Precision::Single, "-precision32"), (Precision::Double, "-precision64"), (Precision::Extended, "-precision80")];

fn hex(text: &str) -> u128 {
    u128::from_str_radix(text, 16).unwrap()
}

/// 下位 64 ビット。
fn low_u64(value: u128) -> u64 {
    u64::try_from(value & u128::from(u64::MAX)).unwrap()
}

/// 下位 32 ビット。
fn low_u32(value: u128) -> u32 {
    u32::try_from(value & u128::from(u32::MAX)).unwrap()
}

fn f80(value: u128) -> F80 {
    F80 { significand: low_u64(value), sign_exponent: u16::try_from((value >> 64) & 0xFFFF).unwrap() }
}

fn rejected(value: F80) -> bool {
    value.class() == Class::Unsupported
}

/// SoftFloat のフラグ (inexact 1、underflow 2、overflow 4、infinite 8、invalid 0x10) を x87 の並びへ。
fn softfloat_flags(flags: u128) -> Exceptions {
    let pairs = [(1, Exceptions::PRECISION), (2, Exceptions::UNDERFLOW), (4, Exceptions::OVERFLOW), (8, Exceptions::ZERO_DIVIDE), (0x10, Exceptions::INVALID)];
    pairs.iter().filter(|(bit, _)| flags & bit != 0).fold(Exceptions::NONE, |all, (_, raised)| all.with(*raised))
}

/// DE を除いた例外。
fn without_denormal(raised: Exceptions) -> Exceptions {
    Exceptions::from_bits(raised.bits() & !Exceptions::DENORMAL.bits())
}

/// 丸めの方向 `rounding` の制御語 (全ての例外を隠す)。
fn control(rounding: Rounding) -> u16 {
    0x37F | match rounding {
        Rounding::Nearest => 0,
        Rounding::Down => 0x400,
        Rounding::Up => 0x800,
        Rounding::Zero => 0xC00,
    }
}

/// 試験の一つの組 (関数とオプション) の全ての行。各行はオペランドと結果 (16 進) と、最後にフラグ。
struct Run {
    total: usize,
    bad: Vec<String>,
}

impl Run {
    fn new() -> Run {
        Run { total: 0, bad: Vec::new() }
    }

    /// `check` は (同じか、得た値の説明) を返す。`None` は外した行。
    fn cases(&mut self, function: &str, options: &[&str], mut check: impl FnMut(&[u128], Exceptions) -> Option<(bool, String)>) {
        let level = std::env::var("TF_LEVEL").unwrap_or_else(|_| "1".into());
        let mut child =
            Command::new(generator()).args(["-level", &level]).args(options).arg(function).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (mut count, mut fails) = (0usize, 0usize);
        for line in out.lines() {
            let line = line.unwrap();
            let tokens: Vec<u128> = line.split_whitespace().map(hex).collect();
            let (flags, operands) = tokens.split_last().unwrap();
            let Some((same, got)) = check(operands, softfloat_flags(*flags)) else { continue };
            count += 1;
            if !same {
                fails += 1;
                if fails <= 5 {
                    self.bad.push(format!("{function} {options:?}: {line} -> {got}"));
                }
            }
        }
        assert!(child.wait().unwrap().success());
        assert!(count > 0, "{function} {options:?}: 試験が無い");
        self.total += count;
        if fails > 0 {
            self.bad.push(format!("{function} {options:?}: {fails} / {count} 件が違う"));
        }
    }

    fn finish(self, what: &str) {
        eprintln!("{what}: TestFloat の {} 件", self.total);
        assert!(self.bad.is_empty(), "{}", self.bad.join("\n"));
    }
}

#[test]
fn arithmetic() {
    let mut run = Run::new();
    for (rounding, rounding_option) in ROUNDINGS {
        for (precision, precision_option) in PRECISIONS {
            for function in ["extF80_add", "extF80_sub", "extF80_mul", "extF80_div", "extF80_sqrt"] {
                run.cases(function, &[rounding_option, precision_option], |t, flags| {
                    let a = f80(t[0]);
                    let (b, want) = if function == "extF80_sqrt" { (F80::ZERO, f80(t[1])) } else { (f80(t[1]), f80(t[2])) };
                    if rejected(a) || rejected(b) {
                        return None;
                    }
                    let got = match function {
                        "extF80_add" => a.add(b, precision, rounding),
                        "extF80_sub" => a.sub(b, precision, rounding),
                        "extF80_mul" => a.mul(b, precision, rounding),
                        "extF80_div" => a.div(b, precision, rounding),
                        _ => a.sqrt(precision, rounding),
                    };
                    let raised = without_denormal(got.raised);
                    Some((got.value == want && raised == flags, format!("{:x?} {:#x}", got.value, raised.bits())))
                });
            }
        }
    }
    run.finish("四則と平方根");
}

/// 方向 `rounding` で狭い形へ丸める変換 `convert` と、その命令の形 `store` (FST) の一行の照合。FST は、例外を隠していれば変換と同じ
/// 答えで、下位桁あふれを隠していなければ、正確な非正規化数 (`subnormal`) にも UE が足される。
fn narrowed<B: Copy + PartialEq + Into<u128> + std::fmt::LowerHex>(
    rounding: Rounding,
    t: &[u128],
    flags: Exceptions,
    convert: impl Fn(F80) -> (B, Exceptions, bool),
    store: impl Fn(F80, u16) -> (B, Exceptions, bool),
    subnormal: impl Fn(B) -> bool,
) -> Option<(bool, String)> {
    let a = f80(t[0]);
    if rejected(a) {
        return None;
    }
    let (bits, raised, up) = convert(a);
    let raised = without_denormal(raised);
    let tiny = if subnormal(bits) { raised.with(Exceptions::UNDERFLOW) } else { raised };
    let stored = store(a, control(rounding)) == (bits, raised, up) && store(a, control(rounding) & !0x10) == (bits, tiny, up);
    Some((bits.into() == t[1] && raised == flags && stored, format!("{bits:#x} {:#x} {stored}", raised.bits())))
}

#[test]
fn conversions() {
    let mut run = Run::new();
    for (rounding, option) in ROUNDINGS {
        run.cases("extF80_to_f32", &[option], |t, flags| narrowed(rounding, t, flags, |a| a.to_f32_bits(rounding), F80::store_f32, |bits| f32::from_bits(bits).is_subnormal()));
        run.cases("extF80_to_f64", &[option], |t, flags| narrowed(rounding, t, flags, |a| a.to_f64_bits(rounding), F80::store_f64, |bits| f64::from_bits(bits).is_subnormal()));
        for (function, integer, width) in [("extF80_to_i32", Integer::I32, 32u32), ("extF80_to_i64", Integer::I64, 64)] {
            run.cases(function, &[option, "-exact"], |t, flags| {
                let a = f80(t[0]);
                if rejected(a) {
                    return None;
                }
                let (value, raised, _) = a.to_int(integer, rounding);
                let raised = without_denormal(raised);
                let mask = if width == 64 { u64::MAX } else { (1u64 << width) - 1 };
                Some((u128::from(value.cast_unsigned() & mask) == t[1] && raised == flags, format!("{value:#x} {:#x}", raised.bits())))
            });
        }
        run.cases("extF80_roundToInt", &[option, "-exact"], |t, flags| {
            let a = f80(t[0]);
            if rejected(a) {
                return None;
            }
            let got = a.round_int(rounding);
            let raised = without_denormal(got.raised);
            Some((got.value == f80(t[1]) && raised == flags, format!("{:x?} {:#x}", got.value, raised.bits())))
        });
    }
    run.cases("f32_to_extF80", &[], |t, flags| {
        let got = F80::from_f32_bits(low_u32(t[0]));
        let raised = without_denormal(got.raised);
        Some((got.value == f80(t[1]) && raised == flags, format!("{:x?} {:#x}", got.value, raised.bits())))
    });
    run.cases("f64_to_extF80", &[], |t, flags| {
        let got = F80::from_f64_bits(low_u64(t[0]));
        let raised = without_denormal(got.raised);
        Some((got.value == f80(t[1]) && raised == flags, format!("{:x?} {:#x}", got.value, raised.bits())))
    });
    for function in ["i32_to_extF80", "i64_to_extF80"] {
        run.cases(function, &[], |t, flags| {
            let value = if function == "i32_to_extF80" { i64::from(low_u32(t[0]).cast_signed()) } else { low_u64(t[0]).cast_signed() };
            let got = F80::from_i64(value);
            Some((got == f80(t[1]) && flags == Exceptions::NONE, format!("{got:x?}")))
        });
    }
    run.finish("変換");
}

#[test]
fn compares() {
    let mut run = Run::new();
    // (関数、静かな NaN も無効な演算か、結果が真になる順序)
    let functions: [(&str, bool, &[Ordering]); 6] = [
        ("extF80_eq", false, &[Ordering::Equal]),
        ("extF80_lt_quiet", false, &[Ordering::Less]),
        ("extF80_le_quiet", false, &[Ordering::Less, Ordering::Equal]),
        ("extF80_eq_signaling", true, &[Ordering::Equal]),
        ("extF80_lt", true, &[Ordering::Less]),
        ("extF80_le", true, &[Ordering::Less, Ordering::Equal]),
    ];
    for (function, signaling, holds) in functions {
        run.cases(function, &[], |t, flags| {
            let (a, b) = (f80(t[0]), f80(t[1]));
            if rejected(a) || rejected(b) {
                return None;
            }
            let (order, raised) = a.compare(b, signaling);
            let raised = without_denormal(raised);
            let truth = order.is_some_and(|order| holds.contains(&order));
            Some((truth == (t[2] != 0) && raised == flags, format!("{order:?} {:#x}", raised.bits())))
        });
    }
    run.finish("比較");
}
