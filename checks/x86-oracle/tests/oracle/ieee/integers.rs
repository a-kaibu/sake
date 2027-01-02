//! 整数との間の変換。

use super::*;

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
            for (size, fraction) in [(Size::Single, Fraction::Rounded), (Size::Single, Fraction::Cut), (Size::Double, Fraction::Rounded), (Size::Double, Fraction::Cut)] {
                let a = if rng.below(4) == 0 {
                    // 整数の境界の辺り
                    let v = [2_147_483_647.0_f64, 2_147_483_648.0, -2_147_483_648.0, -2_147_483_649.0, 0.5, -0.5, 1.5, 2.5, -1.5][rng.below(9) as usize] + (rng.below(5) as f64 - 2.0) * 0.25;
                    match size { Size::Single => u64::from((v as f32).to_bits()), Size::Double => v.to_bits() }
                } else {
                    operand(&mut rng, size)
                };
                let cpu = match (size, fraction) {
                    (Size::Single, Fraction::Rounded) => cvtss2si(a as u32, mxcsr(mode)),
                    (Size::Single, Fraction::Cut) => cvttss2si(a as u32, mxcsr(mode)),
                    (Size::Double, Fraction::Rounded) => cvtsd2si(a, mxcsr(mode)),
                    (Size::Double, Fraction::Cut) => cvttsd2si(a, mxcsr(mode)),
                };
                let ours = ieee::to_int(size, a, mode, fraction, IntWidth::Dword);
                if (u64::from(cpu.0), flags(cpu.1)) != ours {
                    failures.push(format!("to_int {size:?} {fraction:?} {mode:?} a={a:#x}: CPU {:#x} {:?}、ieee {:#x} {:?}", cpu.0, flags(cpu.1), ours.0, ours.1));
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
