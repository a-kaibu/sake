//! IEEE の単精度・倍精度の算術 (`sake_cpu::ieee`)。全ての丸め方と例外のフラグは checks/x86-oracle が実 CPU と
//! 比べる。ここは最も近い値への丸めの値をホストの浮動小数点と、例外のフラグを手で確かめた値と比べる。

use sake_isa::{Fraction, Operands, QuietNan};
use proptest::prelude::*;
use sake_cpu::f80::{Exceptions, Rounding};
use sake_cpu::ieee::{self, IntWidth, Mode, Size};
use sake_cpu::sse::{Mxcsr, ReservedMxcsr, Sse};

const N: Mode = Mode::NEAREST;
const NONE: Exceptions = Exceptions::NONE;
const PE: Exceptions = Exceptions::PRECISION;

/// 境界の値に寄せた倍精度。
fn double() -> impl Strategy<Value = u64> {
    prop_oneof![any::<u64>(), (any::<bool>(), 0u64..3, any::<u64>()).prop_map(|(s, f, m)| u64::from(s) << 63 | f << 52 | (m & 0xF_FFFF_FFFF_FFFF)), Just(0x7FF0_0000_0000_0000u64), Just(0x7FEF_FFFF_FFFF_FFFFu64)]
}

/// 境界の値に寄せた単精度。
fn single() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), (any::<bool>(), 0u32..3, any::<u32>()).prop_map(|(s, f, m)| u32::from(s) << 31 | f << 23 | (m & 0x7F_FFFF)), Just(0x7F80_0000u32), Just(0x7F7F_FFFFu32)]
}

/// NaN はどちらも NaN なら同じとみなす (内容の規則は x86-oracle が確かめる)。
const fn same64(ours: u64, host: f64) -> bool {
    ours == host.to_bits() || (f64::from_bits(ours).is_nan() && host.is_nan())
}

fn same32(ours: u64, host: f32) -> bool {
    ours == u64::from(host.to_bits()) || (u32::try_from(ours).is_ok_and(|bits| f32::from_bits(bits).is_nan()) && host.is_nan())
}

proptest! {
    #[test]
    fn ieee_arithmetic_matches_the_host_when_rounding_to_nearest(a in double(), b in double(), c in single(), d in single()) {
        let (x, y) = (f64::from_bits(a), f64::from_bits(b));
        let made = ieee::add(Size::Double, Operands { a, b }, false, N).bits;
        prop_assert!(same64(made, x + y));
        let made = ieee::add(Size::Double, Operands { a, b }, true, N).bits;
        prop_assert!(same64(made, x - y));
        let made = ieee::mul(Size::Double, Operands { a, b }, N).bits;
        prop_assert!(same64(made, x * y));
        let made = ieee::div(Size::Double, Operands { a, b }, N).bits;
        prop_assert!(same64(made, x / y));
        let made = ieee::sqrt(Size::Double, a, N).bits;
        prop_assert!(same64(made, x.sqrt()));
        let (z, w) = (f32::from_bits(c), f32::from_bits(d));
        let (c, d) = (u64::from(c), u64::from(d));
        let made = ieee::add(Size::Single, Operands { a: c, b: d }, false, N).bits;
        prop_assert!(same32(made, z + w));
        let made = ieee::add(Size::Single, Operands { a: c, b: d }, true, N).bits;
        prop_assert!(same32(made, z - w));
        let made = ieee::mul(Size::Single, Operands { a: c, b: d }, N).bits;
        prop_assert!(same32(made, z * w));
        let made = ieee::div(Size::Single, Operands { a: c, b: d }, N).bits;
        prop_assert!(same32(made, z / w));
        let made = ieee::sqrt(Size::Single, c, N).bits;
        prop_assert!(same32(made, z.sqrt()));
        // 平方根の不正確 (PE) は、根の平方が元の値と違うとき (倍精度は融合積和の残り — 残りが下位桁あふれしない大きさに限る — 、単精度は倍精度の積が正確)。
        if x.is_normal() && x > 1e-250 {
            let root = x.sqrt();
            prop_assert_eq!(ieee::sqrt(Size::Double, a, N).raised.contains(PE), root.mul_add(root, -x) != 0.0);
        }
        if z.is_normal() && z > 0.0 {
            let root = f64::from(z.sqrt());
            prop_assert_eq!(ieee::sqrt(Size::Single, c, N).raised.contains(PE), root * root != f64::from(z));
        }
        let made = ieee::convert(Size::Single, Size::Double, c, N).bits;
        prop_assert!(same64(made, f64::from(z)));
        prop_assert_eq!(ieee::compare(Size::Double, Operands { a, b }, QuietNan::Passes, N).0, x.partial_cmp(&y));
    }
}

#[test]
fn ieee_arithmetic_matches_the_reference_cases() {
    let one = 1.0f64.to_bits();
    let three = 3.0f64.to_bits();
    let third = ieee::div(Size::Double, Operands { a: one, b: three }, N);
    assert_eq!((third.bits, third.raised), ((1.0f64 / 3.0).to_bits(), PE));
    let down = ieee::div(Size::Double, Operands { a: one, b: three }, Mode { rounding: Rounding::Down, ..N });
    assert_eq!(down.bits, (1.0f64 / 3.0).to_bits(), "1/3 の最も近い値は切り捨てた値");
    let up = ieee::div(Size::Double, Operands { a: one, b: three }, Mode { rounding: Rounding::Up, ..N });
    assert_eq!(up.bits, (1.0f64 / 3.0).to_bits() + 1);
    // 非正規化数のオペランドは DE、DAZ なら 0 として読み DE なし。
    let tiny = 1u64;
    assert_eq!(ieee::add(Size::Double, Operands { a: tiny, b: 0 }, false, N).raised, Exceptions::DENORMAL);
    assert_eq!(ieee::add(Size::Double, Operands { a: tiny, b: 0 }, false, Mode { daz: true, ..N }), ieee::Ieee::exact(0, NONE));
    // 下位桁あふれ: 最小の正規化数の半分は正確 (UE なし、小さすぎる)。FTZ なら 0 と UE・PE。
    let min = 0x0010_0000_0000_0000u64;
    let half = 0.5f64.to_bits();
    let r = ieee::mul(Size::Double, Operands { a: min, b: half }, N);
    assert_eq!((r.bits, r.raised, r.tiny), (0x0008_0000_0000_0000, NONE, true));
    let r = ieee::mul(Size::Double, Operands { a: min, b: half }, Mode { flush: true, ..N });
    assert_eq!((r.bits, r.raised), (0, Exceptions::UNDERFLOW.with(PE)));
    // 上位桁あふれ: 0 の方向では最大の有限の値。
    let max = f64::MAX.to_bits();
    let two = 2.0f64.to_bits();
    assert_eq!(ieee::mul(Size::Double, Operands { a: max, b: two }, N).bits, f64::INFINITY.to_bits());
    let r = ieee::mul(Size::Double, Operands { a: max, b: two }, Mode { rounding: Rounding::Zero, ..N });
    assert_eq!((r.bits, r.raised), (max, Exceptions::OVERFLOW.with(PE)));
    // 無効な演算は負の静かな NaN (不定値)。0 による除算は ZE。
    assert_eq!(ieee::add(Size::Double, Operands { a: f64::INFINITY.to_bits(), b: f64::NEG_INFINITY.to_bits() }, false, N).bits, 0xFFF8_0000_0000_0000);
    assert_eq!(ieee::div(Size::Single, Operands { a: 1.0f32.to_bits().into(), b: 0 }, N).raised, Exceptions::ZERO_DIVIDE);
    // NaN は一つ目を静かにして返す。
    let signaling = 0x7FF0_0000_0000_0001u64;
    let quiet = 0x7FF8_0000_0000_0002u64;
    assert_eq!(ieee::add(Size::Double, Operands { a: signaling, b: quiet }, false, N), ieee::Ieee::exact(0x7FF8_0000_0000_0001, Exceptions::INVALID));
    assert_eq!(ieee::add(Size::Double, Operands { a: one, b: quiet }, false, N).bits, quiet);
    // x + (-x) は負の方向の丸めでだけ -0。
    assert_eq!(ieee::add(Size::Double, Operands { a: one, b: one }, true, N).bits, 0);
    assert_eq!(ieee::add(Size::Double, Operands { a: one, b: one }, true, Mode { rounding: Rounding::Down, ..N }).bits, 1 << 63);
    // MIN・MAX は NaN か両方 0 なら二つ目。
    assert_eq!(ieee::min_max(Size::Double, Operands { a: quiet, b: one }, false, N).bits, one);
    assert_eq!(ieee::min_max(Size::Double, Operands { a: 1 << 63, b: 0 }, false, N).bits, 0);
    // 整数への変換: 範囲の外は不定値、0 の方向への切り捨て。
    assert_eq!(ieee::to_int(Size::Double, 2_147_483_648.0_f64.to_bits(), N, Fraction::Rounded, IntWidth::Dword), (0x8000_0000, Exceptions::INVALID));
    assert_eq!(ieee::to_int(Size::Double, (-2_147_483_648.0_f64).to_bits(), N, Fraction::Rounded, IntWidth::Dword), (0x8000_0000, NONE));
    assert_eq!(ieee::to_int(Size::Double, 2.5f64.to_bits(), N, Fraction::Rounded, IntWidth::Dword), (2, PE));
    assert_eq!(ieee::to_int(Size::Double, 2_147_483_648.0_f64.to_bits(), N, Fraction::Rounded, IntWidth::Qword), (0x8000_0000, NONE));
    assert_eq!(ieee::to_int(Size::Double, 9_223_372_036_854_775_808.0_f64.to_bits(), N, Fraction::Rounded, IntWidth::Qword), (1 << 63, Exceptions::INVALID));
    assert_eq!(ieee::to_int(Size::Double, (-9_223_372_036_854_775_808.0_f64).to_bits(), N, Fraction::Rounded, IntWidth::Qword), (1 << 63, NONE));
    assert_eq!(ieee::to_int(Size::Double, (-2.7f64).to_bits(), N, Fraction::Cut, IntWidth::Qword), (u64::MAX - 1, PE));
    assert_eq!(ieee::to_int(Size::Double, (-2.7f64).to_bits(), N, Fraction::Cut, IntWidth::Dword), (0xFFFF_FFFE, PE));
    assert_eq!(ieee::from_int(Size::Single, 16_777_217, N), ieee::Ieee { bits: u64::from(16_777_216.0f32.to_bits()), raised: PE, tiny: false, rounded: true });
}

/// 小ささ (下位桁あふれ) は丸めた後で判定する (SSE と同じ)。最小の正規化数 2^-1022 の近くの積で、偏った指数が
/// 0 と -1 のとき、繰り上がって最小の正規化数になれば小さくなく (UE なし)、ならなければ小さい (不正確なら UE)。
/// 平方数の平方根は厳密 (不正確を立てない)。平方数でなければ立てる。
#[test]
fn square_roots_of_squares_are_exact() {
    for x in [1.0f64, 4.0, 9.0, 2.25, 0.25, 1024.0, 1.0e10, 9.536_743_164_062_5e-7] {
        let double = ieee::sqrt(Size::Double, x.to_bits(), N);
        assert_eq!((f64::from_bits(double.bits), double.raised), (x.sqrt(), NONE), "{x}");
    }
    for z in [1.0f32, 4.0, 9.0, 2.25, 0.25, 1024.0, 1.0e10] {
        assert_eq!(ieee::sqrt(Size::Single, u64::from(z.to_bits()), N).raised, NONE, "{z}");
    }
    for x in [2.0f64, 3.0, 5.0] {
        assert_eq!(ieee::sqrt(Size::Double, x.to_bits(), N).raised, PE, "{x}");
    }
    for z in [2.0f32, 3.0, 5.0] {
        assert_eq!(ieee::sqrt(Size::Single, u64::from(z.to_bits()), N).raised, PE, "{z}");
    }
}

#[test]
fn tininess_is_decided_after_rounding_next_to_the_smallest_normal() {
    // 2^e を指数の欄から作る (ホストの powi は目標ごとに値が変わりうるので使わない。clippy.toml)。
    let pow = |e: i32| {
        let bits = if e >= -1022 { u64::try_from(e + 1023).unwrap() << 52 } else { 1u64 << u32::try_from(e + 1074).unwrap() };
        f64::from_bits(bits)
    };
    // (1 - 2^-27) × 2^-1022 は非正規化数 (DE)。(1 + 2^-27) を掛けると 2^-1022 × (1 - 2^-54) (偏った指数 0)。
    let below = (pow(-1022) - pow(-1049)).to_bits();
    let above = (1.0 + pow(-27)).to_bits();
    let r = ieee::mul(Size::Double, Operands { a: below, b: above }, N);
    assert_eq!((r.bits, r.raised, r.tiny), (pow(-1022).to_bits(), PE.with(Exceptions::DENORMAL), false), "繰り上がって最小の正規化数");
    // 0 の方向では繰り上がらず、最大の非正規化数で小さい (UE)。
    let r = ieee::mul(Size::Double, Operands { a: below, b: above }, Mode { rounding: Rounding::Zero, ..N });
    assert_eq!((r.bits, r.raised, r.tiny), (0x000F_FFFF_FFFF_FFFF, PE.with(Exceptions::UNDERFLOW).with(Exceptions::DENORMAL), true));
    // 半分にすると 2^-1023 × (1 - 2^-54) (偏った指数 -1): 2^-1023 に丸まっても小さい (UE)。
    let half_above = (0.5 + pow(-28)).to_bits();
    let r = ieee::mul(Size::Double, Operands { a: below, b: half_above }, N);
    assert_eq!((r.bits, r.raised, r.tiny), (pow(-1023).to_bits(), PE.with(Exceptions::UNDERFLOW).with(Exceptions::DENORMAL), true));
    // (1.5 + 2^-52) × 2^-1022 の半分は 0.75 × 2^-1022 と端数の半分 (偏った指数 0、繰り上がらない): 小さく不正確。
    let normal = ((1.5 + pow(-52)) * pow(-1022)).to_bits();
    let r = ieee::mul(Size::Double, Operands { a: normal, b: 0.5f64.to_bits() }, N);
    assert_eq!((r.raised, r.tiny), (PE.with(Exceptions::UNDERFLOW), true));
    assert_eq!(r.bits, (0.75 * pow(-1022)).to_bits(), "端数の半分は偶数へ");
}


/// RCPSS・RSQRTSS の近似の表 (Intel の CPU の値) が、どの作り手の CPU にも共通の Intel の SDM の約束
/// (相対誤差 1.5 × 2^-12 以下) を全ての仮数で満たす。近似の値は指数によらず仮数 (RSQRT は指数の偶奇も) だけで
/// 決まるので、[1, 2) と [2, 4) の全ての値で確かめれば、結果が正規化数になる全ての入力を確かめたことになる。
/// Intel の CPU と同じ値であることは checks/x86-oracle が Intel の CPU の上で確かめる。
#[test]
fn approximations_stay_within_the_documented_error() {
    let bound = 1.5 / 4096.0;
    for field in [127u32, 128] {
        for mantissa in 0..1u32 << 23 {
            let bits = field << 23 | mantissa;
            let x = f64::from(f32::from_bits(bits));
            let reciprocal = f64::from(f32::from_bits(ieee::reciprocal(bits)));
            assert!((reciprocal * x - 1.0).abs() <= bound, "RCP {bits:#x}: {reciprocal}");
            let root = f64::from(f32::from_bits(ieee::reciprocal_root(bits)));
            assert!((root * x.sqrt() - 1.0).abs() <= bound, "RSQRT {bits:#x}: {root}");
        }
    }
    // 指数は結果の指数だけを決める (偶数・奇数、正・負の指数の両方で同じ誤差の範囲)。
    for field in [1u32, 2, 3, 100, 125, 126, 129, 130, 200, 253, 254] {
        for mantissa in [0u32, 1, 0x40_0000, 0x7F_FFFF, 0x12_3456] {
            let bits = field << 23 | mantissa;
            let x = f64::from(f32::from_bits(bits));
            let root = f64::from(f32::from_bits(ieee::reciprocal_root(bits)));
            assert!((root * x.sqrt() - 1.0).abs() <= bound, "RSQRT {bits:#x}: {root}");
        }
    }
}

proptest! {
    /// MXCSR の書けるビット (u16) を書けば同じ値が読め、丸め (RC: 13・14)、FTZ (15、下位桁あふれの隠し 11 が
    /// 立つときだけ効く)、DAZ (6)、例外の隠し (7 から 12) がそのビットで決まり、例外のフラグ (0 から 5) は前のフラグに足される。予約のビットの無い値は set_mxcsr でも同じに書ける。
    #[test]
    fn mxcsr_bits_decide_rounding_flush_and_daz(bits: u16, raise: u16) {
        let control = Mxcsr::from_bits(bits);
        prop_assert_eq!(control.bits(), bits);
        prop_assert_eq!(control.get(), u32::from(bits));
        let mode = control.mode();
        prop_assert_eq!(mode.rounding, Rounding::from_control(((bits >> 13) & 3) << 10));
        prop_assert_eq!(mode.flush, bits & 0x8000 != 0 && bits & 0x0800 != 0);
        prop_assert_eq!(mode.daz, bits & 0x0040 != 0);
        prop_assert_eq!(control.masked(), Exceptions::from_bits((bits >> 7) & 0x3F));
        let mut raised = control;
        raised.raise_flags(Exceptions::from_bits(raise & 0x3F));
        prop_assert_eq!(raised.bits(), bits | (raise & 0x3F));
        prop_assert_eq!(Mxcsr::new(u32::from(bits)), Ok(control));
        let reserved = u32::from(raise | 1) << 16;
        prop_assert_eq!(Mxcsr::new(u32::from(bits) | reserved), Err(ReservedMxcsr(u32::from(bits) | reserved)));
        let mut sse = Sse::INIT;
        sse.set_mxcsr_bits(bits);
        prop_assert_eq!((sse.mxcsr_bits(), sse.mxcsr()), (bits, u32::from(bits)));
        let mut written = Sse::INIT;
        prop_assert_eq!(written.set_mxcsr(u32::from(bits)), Ok(()));
        prop_assert_eq!(written, sse);
    }
}
