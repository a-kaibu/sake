//! sake-cpu の IEEE の単精度・倍精度の算術 (`sake_cpu::ieee`) を、この CPU の SSE の命令と比べる。
//!
//! 乱数で作ったオペランド (0・非正規化数・最小と最大の正規化数の辺り・無限大・静かな NaN と信号を出す NaN に
//! 寄せる) を、MXCSR の丸めの方向 4 つ × FTZ × DAZ の全ての組み合わせ (例外は全て隠す) で両方に計算させ、
//! 結果のビットと MXCSR の例外のフラグを比べる。

use sake_cpu::Operands;
use std::arch::asm;

use sake_cpu::f80::{Exceptions, Rounding};
use sake_cpu::ieee::{self, Ieee, IntWidth, Mode, Size};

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

fn compares(what: &str, size: Size, seed: u64, signaling: bool, native: impl Fn(u64, u64, u32) -> (u64, u32)) {
    let mut rng = sake_harness::Rng::new(seed);
    let mut failures = Vec::new();
    for mode in modes() {
        for _ in 0..CASES {
            let (a, b) = (operand(&mut rng, size), operand(&mut rng, size));
            let (flags_cpu, csr) = native(a, b, mxcsr(mode));
            let (order, raised) = ieee::compare(size, Operands { a, b }, signaling, mode);
            if flags_cpu != compare_flags(order) || self::flags(csr) != raised {
                failures.push(format!("{what} {mode:?} a={a:#x} b={b:#x}: CPU {flags_cpu:#x} {:?}、ieee {order:?} {raised:?}", self::flags(csr)));
            }
        }
    }
    assert!(failures.is_empty(), "{what}: {} 件違う\n{}", failures.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}

#[test]
fn comparisons_match_the_cpu() {
    compares("comiss", Size::Single, 31, true, |a, b, c| comiss(a as u32, b as u32, c));
    compares("ucomiss", Size::Single, 32, false, |a, b, c| ucomiss(a as u32, b as u32, c));
    compares("comisd", Size::Double, 33, true, comisd);
    compares("ucomisd", Size::Double, 34, false, ucomisd);
}

macro_rules! native_to_int {
    ($name:ident, $ins:literal, $move_in:literal, $ty:ty) => {
        /// この CPU で整数への変換を MXCSR `csr` で実行する (結果と、実行後の MXCSR)。
        fn $name(a: $ty, csr: u32) -> (u32, u32) {
            let result: u32;
            let mut after: u32 = 0;
            let before: u32 = csr;
            let mut saved: u32 = 0;
            // SAFETY: XMM0 と MXCSR だけを使い、MXCSR は元の値へ戻す。
            unsafe {
                asm!(
                    "stmxcsr [{saved}]",
                    concat!($move_in, " xmm0, {a}"),
                    "ldmxcsr [{before}]",
                    concat!($ins, " {r:e}, xmm0"),
                    "stmxcsr [{after}]",
                    "ldmxcsr [{saved}]",
                    a = in(reg) u64::from(a),
                    r = out(reg) result,
                    before = in(reg) &before,
                    after = in(reg) &mut after,
                    saved = in(reg) &mut saved,
                    out("xmm0") _,
                );
            }
            (result, after)
        }
    };
}

native_to_int!(cvtss2si, "cvtss2si", "movd", u32);
native_to_int!(cvttss2si, "cvttss2si", "movd", u32);
native_to_int!(cvtsd2si, "cvtsd2si", "movq", u64);
native_to_int!(cvttsd2si, "cvttsd2si", "movq", u64);

macro_rules! native_from_int {
    ($name:ident, $ins:literal, $move_out:literal, $out:ty) => {
        /// この CPU で整数からの変換を MXCSR `csr` で実行する (結果と、実行後の MXCSR)。
        fn $name(a: u32, csr: u32) -> ($out, u32) {
            let result: u64;
            let mut after: u32 = 0;
            let before: u32 = csr;
            let mut saved: u32 = 0;
            // SAFETY: XMM0 と MXCSR だけを使い、MXCSR は元の値へ戻す。
            unsafe {
                asm!(
                    "stmxcsr [{saved}]",
                    "ldmxcsr [{before}]",
                    concat!($ins, " xmm0, {a:e}"),
                    "stmxcsr [{after}]",
                    "ldmxcsr [{saved}]",
                    concat!($move_out, " {r}, xmm0"),
                    a = in(reg) a,
                    r = lateout(reg) result,
                    before = in(reg) &before,
                    after = in(reg) &mut after,
                    saved = in(reg) &mut saved,
                    out("xmm0") _,
                );
            }
            (result as $out, after)
        }
    };
}

native_from_int!(cvtsi2ss, "cvtsi2ss", "movd", u32);
native_from_int!(cvtsi2sd, "cvtsi2sd", "movq", u64);

#[test]
fn integer_conversions_match_the_cpu() {
    let mut rng = sake_harness::Rng::new(41);
    let mut failures = Vec::new();
    for mode in modes() {
        for _ in 0..CASES {
            for (size, truncate) in [(Size::Single, false), (Size::Single, true), (Size::Double, false), (Size::Double, true)] {
                let a = if rng.below(4) == 0 {
                    // 整数の境界の辺り
                    let v = [2_147_483_647.0_f64, 2_147_483_648.0, -2_147_483_648.0, -2_147_483_649.0, 0.5, -0.5, 1.5, 2.5, -1.5][rng.below(9) as usize] + (rng.below(5) as f64 - 2.0) * 0.25;
                    match size { Size::Single => u64::from((v as f32).to_bits()), Size::Double => v.to_bits() }
                } else {
                    operand(&mut rng, size)
                };
                let cpu = match (size, truncate) {
                    (Size::Single, false) => cvtss2si(a as u32, mxcsr(mode)),
                    (Size::Single, true) => cvttss2si(a as u32, mxcsr(mode)),
                    (Size::Double, false) => cvtsd2si(a, mxcsr(mode)),
                    (Size::Double, true) => cvttsd2si(a, mxcsr(mode)),
                };
                let ours = ieee::to_int(size, a, mode, truncate, IntWidth::Dword);
                if (u64::from(cpu.0), flags(cpu.1)) != ours {
                    failures.push(format!("to_int {size:?} truncate={truncate} {mode:?} a={a:#x}: CPU {:#x} {:?}、ieee {:#x} {:?}", cpu.0, flags(cpu.1), ours.0, ours.1));
                }
            }
            let v = rng.word();
            let v = match rng.below(4) { 0 => v & 0xFF, 1 => v | 0xFF00_0000, _ => v };
            let (single, csr) = cvtsi2ss(v, mxcsr(mode));
            let ours = ieee::from_int(Size::Single, i64::from(v.cast_signed()), mode);
            if (u64::from(single), flags(csr)) != (ours.bits, ours.raised) {
                failures.push(format!("cvtsi2ss {mode:?} {v:#x}: CPU {single:#x} {:?}、ieee {:#x} {:?}", flags(csr), ours.bits, ours.raised));
            }
            let (double, csr) = cvtsi2sd(v, mxcsr(mode));
            let ours = ieee::from_int(Size::Double, i64::from(v.cast_signed()), mode);
            if (double, flags(csr)) != (ours.bits, ours.raised) {
                failures.push(format!("cvtsi2sd {mode:?} {v:#x}: CPU {double:#x} {:?}、ieee {:#x} {:?}", flags(csr), ours.bits, ours.raised));
            }
        }
    }
    assert!(failures.is_empty(), "{} 件違う\n{}", failures.len(), failures.iter().take(12).cloned().collect::<Vec<_>>().join("\n"));
}
