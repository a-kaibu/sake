//! sake-cpu の IEEE の単精度・倍精度の算術 (`sake_cpu::ieee`) を、この CPU の SSE の命令と比べる。
//!
//! 乱数で作ったオペランド (0・非正規化数・最小と最大の正規化数の辺り・無限大・静かな NaN と信号を出す NaN に
//! 寄せる) を、MXCSR の丸めの方向 4 つ × FTZ × DAZ の全ての組み合わせ (例外は全て隠す) で両方に計算させ、
//! 結果のビットと MXCSR の例外のフラグを比べる。

use std::arch::asm;

use sake_cpu::{Fraction, Operands, QuietNan, f80::{Exceptions, Rounding}};
use sake_cpu::ieee::{self, Ieee, IntWidth, Mode, Size};

mod integers;

/// 一つの演算の試行の数 (丸め方ごと)。
const CASES: u32 = 200_000;

/// 例外を全て隠した MXCSR に、丸めの方向と FTZ・DAZ を立てた値。
fn mxcsr(mode: Mode) -> u32 {
    let rc = match mode.rounding {
        Rounding::Nearest => 0,
        Rounding::Down => 1,
        Rounding::Up => 2,
        Rounding::Zero => 3,
    };
    0x1F80 | rc << 13 | u32::from(mode.flush) << 15 | u32::from(mode.daz) << 6
}

/// 全ての丸め方 (例外は全て隠すので、FTZ は下位桁あふれを隠したときの flush と同じ)。
fn modes() -> Vec<Mode> {
    let mut modes = Vec::new();
    for rounding in [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::Zero] {
        for flush in [false, true] {
            for daz in [false, true] {
                modes.push(Mode { rounding, flush, daz });
            }
        }
    }
    modes
}

/// 境界の値に寄せたオペランド。
fn operand(rng: &mut sake_harness::Rng, size: Size) -> u64 {
    let (fraction, top, sign) = match size {
        Size::Single => (23u32, 0xFFu64, 31u32),
        Size::Double => (52, 0x7FF, 63),
    };
    let mantissa = (1u64 << fraction) - 1;
    let negative = u64::from(rng.chance()) << sign;
    let any = rng.next() & mantissa;
    let small = |rng: &mut sake_harness::Rng| rng.next() & 0xF;
    let field = match rng.below(12) {
        0 => 0,
        1 => 1,
        2 => 2 + small(rng),
        3 => top - 1,
        4 => top - 2 - small(rng),
        5 => top,
        6 => (top >> 1) + small(rng) - 8,
        _ => rng.below(top + 1),
    };
    let mantissa = match rng.below(6) {
        0 => 0,
        1 => mantissa,
        2 => 1 << (fraction - 1),
        3 => any & 0xFF,
        4 => any | (mantissa ^ 0xFF),
        _ => any,
    };
    negative | field << fraction | mantissa
}

/// MXCSR の例外のフラグ (下位 6 ビット) を例外に。
fn flags(csr: u32) -> Exceptions {
    Exceptions::from_bits((csr & 0x3F) as u16)
}

macro_rules! native_binary {
    ($name:ident, $ins:literal, $move_in:literal, $move_out:literal, $ty:ty, $out:ty) => {
        /// この CPU で一つの演算を MXCSR `csr` で実行する (結果と、実行後の MXCSR)。
        fn $name(a: $ty, b: $ty, csr: u32) -> ($out, u32) {
            let result: u64;
            let mut after: u32 = 0;
            let before: u32 = csr;
            let mut saved: u32 = 0;
            // SAFETY: XMM0・XMM1 と MXCSR だけを使い、MXCSR は元の値へ戻す。メモリは渡した局所変数だけ。
            unsafe {
                asm!(
                    "stmxcsr [{saved}]",
                    concat!($move_in, " xmm0, {a}"),
                    concat!($move_in, " xmm1, {b}"),
                    "ldmxcsr [{before}]",
                    concat!($ins, " xmm0, xmm1"),
                    "stmxcsr [{after}]",
                    "ldmxcsr [{saved}]",
                    concat!($move_out, " {r}, xmm0"),
                    a = in(reg) u64::from(a),
                    b = in(reg) u64::from(b),
                    r = lateout(reg) result,
                    before = in(reg) &before,
                    after = in(reg) &mut after,
                    saved = in(reg) &mut saved,
                    out("xmm0") _,
                    out("xmm1") _,
                );
            }
            (result as $out, after)
        }
    };
}

native_binary!(addss, "addss", "movd", "movd", u32, u32);
native_binary!(subss, "subss", "movd", "movd", u32, u32);
native_binary!(mulss, "mulss", "movd", "movd", u32, u32);
native_binary!(divss, "divss", "movd", "movd", u32, u32);
native_binary!(minss, "minss", "movd", "movd", u32, u32);
native_binary!(maxss, "maxss", "movd", "movd", u32, u32);
native_binary!(sqrtss, "sqrtss", "movd", "movd", u32, u32);
native_binary!(cvtsd2ss, "cvtsd2ss", "movq", "movd", u64, u32);
native_binary!(addsd, "addsd", "movq", "movq", u64, u64);
native_binary!(subsd, "subsd", "movq", "movq", u64, u64);
native_binary!(mulsd, "mulsd", "movq", "movq", u64, u64);
native_binary!(divsd, "divsd", "movq", "movq", u64, u64);
native_binary!(minsd, "minsd", "movq", "movq", u64, u64);
native_binary!(maxsd, "maxsd", "movq", "movq", u64, u64);
native_binary!(sqrtsd, "sqrtsd", "movq", "movq", u64, u64);
native_binary!(cvtss2sd, "cvtss2sd", "movd", "movq", u32, u64);

/// 比べて、違えば入力と両方の結果を返す。
fn check(what: &str, mode: Mode, a: u64, b: u64, native: (u64, u32), ours: Ieee) -> Result<(), String> {
    let (bits, csr) = native;
    if bits == ours.bits && flags(csr) == ours.raised {
        Ok(())
    } else {
        Err(format!("{what} {mode:?} a={a:#x} b={b:#x}: CPU {bits:#x} {:?}、ieee {:#x} {:?}", flags(csr), ours.bits, ours.raised))
    }
}

/// 二項の演算を全ての丸め方で比べる。
fn binary(what: &str, size: Size, seed: u64, native: impl Fn(u64, u64, u32) -> (u64, u32), ours: impl Fn(u64, u64, Mode) -> Ieee) {
    let mut rng = sake_harness::Rng::new(seed);
    let mut failures = Vec::new();
    for mode in modes() {
        for _ in 0..CASES {
            let (a, b) = (operand(&mut rng, size), operand(&mut rng, size));
            if let Err(failure) = check(what, mode, a, b, native(a, b, mxcsr(mode)), ours(a, b, mode)) {
                failures.push(failure);
            }
        }
    }
    let shown: Vec<_> = failures.iter().take(12).collect();
    assert!(failures.is_empty(), "{what}: {} 件違う\n{}", failures.len(), shown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("\n"));
}

fn single(f: fn(u32, u32, u32) -> (u32, u32)) -> impl Fn(u64, u64, u32) -> (u64, u32) {
    move |a, b, csr| {
        let (r, c) = f(a as u32, b as u32, csr);
        (u64::from(r), c)
    }
}

fn double(f: fn(u64, u64, u32) -> (u64, u32)) -> impl Fn(u64, u64, u32) -> (u64, u32) {
    move |a, b, csr| f(a, b, csr)
}

#[test]
fn single_arithmetic_matches_the_cpu() {
    binary("addss", Size::Single, 1, single(addss), |a, b, m| ieee::add(Size::Single, Operands { a, b }, false, m));
    binary("subss", Size::Single, 2, single(subss), |a, b, m| ieee::add(Size::Single, Operands { a, b }, true, m));
    binary("mulss", Size::Single, 3, single(mulss), |a, b, m| ieee::mul(Size::Single, Operands { a, b }, m));
    binary("divss", Size::Single, 4, single(divss), |a, b, m| ieee::div(Size::Single, Operands { a, b }, m));
    binary("sqrtss", Size::Single, 5, single(sqrtss), |_, b, m| ieee::sqrt(Size::Single, b, m));
    binary("minss", Size::Single, 6, single(minss), |a, b, m| ieee::min_max(Size::Single, Operands { a, b }, false, m));
    binary("maxss", Size::Single, 7, single(maxss), |a, b, m| ieee::min_max(Size::Single, Operands { a, b }, true, m));
}

#[test]
fn double_arithmetic_matches_the_cpu() {
    binary("addsd", Size::Double, 11, double(addsd), |a, b, m| ieee::add(Size::Double, Operands { a, b }, false, m));
    binary("subsd", Size::Double, 12, double(subsd), |a, b, m| ieee::add(Size::Double, Operands { a, b }, true, m));
    binary("mulsd", Size::Double, 13, double(mulsd), |a, b, m| ieee::mul(Size::Double, Operands { a, b }, m));
    binary("divsd", Size::Double, 14, double(divsd), |a, b, m| ieee::div(Size::Double, Operands { a, b }, m));
    binary("sqrtsd", Size::Double, 15, double(sqrtsd), |_, b, m| ieee::sqrt(Size::Double, b, m));
    binary("minsd", Size::Double, 16, double(minsd), |a, b, m| ieee::min_max(Size::Double, Operands { a, b }, false, m));
    binary("maxsd", Size::Double, 17, double(maxsd), |a, b, m| ieee::min_max(Size::Double, Operands { a, b }, true, m));
}

#[test]
fn conversions_between_sizes_match_the_cpu() {
    binary("cvtss2sd", Size::Single, 21, move |_, b, csr| { let (r, c) = cvtss2sd(0, b as u32, csr); (r, c) }, |_, b, m| ieee::convert(Size::Single, Size::Double, b, m));
    binary("cvtsd2ss", Size::Double, 22, move |_, b, csr| { let (r, c) = cvtsd2ss(0, b, csr); (u64::from(r), c) }, |_, b, m| ieee::convert(Size::Double, Size::Single, b, m));
}

macro_rules! native_compare {
    ($name:ident, $ins:literal, $move_in:literal, $ty:ty) => {
        /// この CPU で比較を MXCSR `csr` で実行する (RFLAGS の ZF・PF・CF と、実行後の MXCSR)。
        fn $name(a: $ty, b: $ty, csr: u32) -> (u64, u32) {
            let flags: u64;
            let mut after: u32 = 0;
            let before: u32 = csr;
            let mut saved: u32 = 0;
            // SAFETY: XMM0・XMM1 と MXCSR だけを使い、MXCSR は元の値へ戻す。
            unsafe {
                asm!(
                    "stmxcsr [{saved}]",
                    concat!($move_in, " xmm0, {a}"),
                    concat!($move_in, " xmm1, {b}"),
                    "ldmxcsr [{before}]",
                    concat!($ins, " xmm0, xmm1"),
                    "pushfq",
                    "pop {f}",
                    "stmxcsr [{after}]",
                    "ldmxcsr [{saved}]",
                    a = in(reg) u64::from(a),
                    b = in(reg) u64::from(b),
                    f = out(reg) flags,
                    before = in(reg) &before,
                    after = in(reg) &mut after,
                    saved = in(reg) &mut saved,
                    out("xmm0") _,
                    out("xmm1") _,
                );
            }
            (flags & 0x8D5, after)
        }
    };
}

native_compare!(comiss, "comiss", "movd", u32);
native_compare!(ucomiss, "ucomiss", "movd", u32);
native_compare!(comisd, "comisd", "movq", u64);
native_compare!(ucomisd, "ucomisd", "movq", u64);

/// COMISS の RFLAGS (ZF・PF・CF。OF・SF・AF は 0)。
fn compare_flags(order: Option<std::cmp::Ordering>) -> u64 {
    match order {
        None => 0x45,
        Some(std::cmp::Ordering::Less) => 0x01,
        Some(std::cmp::Ordering::Equal) => 0x40,
        Some(std::cmp::Ordering::Greater) => 0,
    }
}

fn compares(what: &str, size: Size, seed: u64, quiet: QuietNan, native: impl Fn(u64, u64, u32) -> (u64, u32)) {
    let mut rng = sake_harness::Rng::new(seed);
    let mut failures = Vec::new();
    for mode in modes() {
        for _ in 0..CASES {
            let (a, b) = (operand(&mut rng, size), operand(&mut rng, size));
            let (flags_cpu, csr) = native(a, b, mxcsr(mode));
            let (order, raised) = ieee::compare(size, Operands { a, b }, quiet, mode);
            if flags_cpu != compare_flags(order) || self::flags(csr) != raised {
                failures.push(format!("{what} {mode:?} a={a:#x} b={b:#x}: CPU {flags_cpu:#x} {:?}、ieee {order:?} {raised:?}", self::flags(csr)));
            }
        }
    }
    assert!(failures.is_empty(), "{what}: {} 件違う\n{}", failures.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn comparisons_match_the_cpu() {
    compares("comiss", Size::Single, 31, QuietNan::Raises, |a, b, c| comiss(a as u32, b as u32, c));
    compares("ucomiss", Size::Single, 32, QuietNan::Passes, |a, b, c| ucomiss(a as u32, b as u32, c));
    compares("comisd", Size::Double, 33, QuietNan::Raises, comisd);
    compares("ucomisd", Size::Double, 34, QuietNan::Passes, ucomisd);
}
