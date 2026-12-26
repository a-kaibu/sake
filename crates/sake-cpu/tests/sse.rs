//! SSE・SSE2 の計算の性質。整数の欄は広い整数で計算して欄の幅で割った余り、実数の欄はホストの浮動小数点と比べる。
//! 全ての丸め方と例外の旗の値は checks/x86-oracle が実 CPU と比べる。

use core::cmp::Ordering;

use proptest::prelude::*;
use sake_cpu::alu::{Update, low32};
use sake_cpu::f80::Exceptions;
use sake_cpu::ieee::{self, Mode, Size, min_max, reciprocal, reciprocal_root};
use sake_cpu::inst::MemRef;
use sake_cpu::inst::sse::{Binary, Float, Int, Lane, Lanes, Predicate, Way, Xmm};
use sake_cpu::sse::{self, Mxcsr, Sse, lanes};
use sake_cpu::Flags;

const WIDTHS: [Lane; 4] = [Lane::B, Lane::W, Lane::D, Lane::Q];
const SIZES: [Size; 2] = [Size::Single, Size::Double];
const INTS: [Int; 16] = [
    Int::Add, Int::Sub, Int::AddSigned, Int::SubSigned, Int::AddUnsigned, Int::SubUnsigned, Int::Equal, Int::Greater,
    Int::MulLow, Int::MulHigh, Int::MulHighUnsigned, Int::Average, Int::MinUnsigned, Int::MaxUnsigned, Int::MinSigned, Int::MaxSigned,
];
const FLOATS: [Float; 6] = [Float::Add, Float::Sub, Float::Mul, Float::Div, Float::Min, Float::Max];

fn one_of<T: Copy + core::fmt::Debug + 'static>(all: &'static [T]) -> impl Strategy<Value = T> {
    prop::sample::select(all)
}

/// 欄のバイトの数。
const fn bytes(width: Lane) -> usize {
    match width {
        Lane::B => 1,
        Lane::W => 2,
        Lane::D => 4,
        Lane::Q => 8,
    }
}

/// 16 バイトを欄に切った、下からの値。
fn cut(value: u128, width: Lane) -> Vec<u64> {
    value.to_le_bytes().chunks(bytes(width)).map(|lane| lane.iter().rev().fold(0, |all, byte| all << 8 | u64::from(*byte))).collect()
}

/// 端に寄せた 128 ビット。
fn wide() -> impl Strategy<Value = u128> {
    prop_oneof![any::<u128>(), prop::array::uniform16(prop::sample::select(&[0u8, 1, 0x7F, 0x80, 0xFF][..])).prop_map(u128::from_le_bytes)]
}

/// 特別な値に寄せた、大きさ `size` の実数のビット。
fn real(size: Size) -> BoxedStrategy<u64> {
    match size {
        Size::Single => prop_oneof![any::<u32>(), prop::sample::select(&[0u32, 0x8000_0000, 0x7F80_0000, 0xFF80_0000, 0x7FC0_0001, 0x7F80_0001, 1, 0x3F80_0000, 0xBF80_0000][..])].prop_map(u64::from).boxed(),
        Size::Double => prop_oneof![any::<u64>(), prop::sample::select(&[0u64, 1 << 63, 0x7FF0 << 48, 0xFFF0 << 48, 0x7FF8 << 48, 0x7FF0 << 48 | 1, 1, 0x3FF0 << 48, 0xBFF0 << 48][..])].boxed(),
    }
}

fn sized() -> impl Strategy<Value = (Size, u64, u64)> {
    one_of(&SIZES).prop_flat_map(|size| (Just(size), real(size), real(size)))
}

/// ビットを倍精度の値にしたもの (単精度から広げても正確)。
fn value(size: Size, bits: u64) -> f64 {
    match size {
        Size::Single => f64::from(f32::from_bits(low32(bits))),
        Size::Double => f64::from_bits(bits),
    }
}

/// 倍精度で計算した答えを大きさ `size` へ丸めたビット。二倍より二ビット多い精度なので、二度の丸めは一度と同じ。
fn stored(size: Size, value: f64) -> u64 {
    match size {
        Size::Single => ieee::convert(Size::Double, Size::Single, value.to_bits(), Mode::NEAREST).bits,
        Size::Double => value.to_bits(),
    }
}

/// 合図を送る NaN か (仮数の一番上のビットが 0)。
fn signals(size: Size, bits: u64) -> bool {
    let quiet = match size {
        Size::Single => 1 << 22,
        Size::Double => 1 << 51,
    };
    value(size, bits).is_nan() && bits & quiet == 0
}

const fn exceptions(bits: u16) -> Exceptions {
    Exceptions::from_bits(bits & 0x3F)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// 欄の読み書きは、バイトの列を欄の幅で切ったものと同じ。
    #[test]
    fn lanes_are_cuts_of_the_bytes(a in wide(), width in one_of(&WIDTHS), at in 0..18u32, new in any::<u64>()) {
        let old = cut(a, width);
        let index = usize::try_from(at).unwrap();
        prop_assert_eq!(lanes::lane(a, width, at), old.get(index).copied().unwrap_or_default());
        let mut expected = old.clone();
        let kept = new & (u64::MAX >> 64_usize.saturating_sub(bytes(width).saturating_mul(8)));
        if let Some(slot) = expected.get_mut(index) {
            *slot = kept;
        }
        prop_assert_eq!(cut(lanes::with_lane(a, width, at, new), width), expected);
        let above = i128::from(kept) >= 1 << bytes(width).saturating_mul(8).saturating_sub(1);
        prop_assert_eq!(i128::from(lanes::signed(width, new)), i128::from(kept).saturating_sub(if above { 1 << bytes(width).saturating_mul(8) } else { 0 }));
        let mask = old.iter().enumerate().fold(0, |mask: u32, (index, lane)| mask | u32::from(lane >> bytes(width).saturating_mul(8).saturating_sub(1) == 1) << index);
        prop_assert_eq!(lanes::move_mask(width, a), mask);
    }

    /// バイトの単位のずらしは、空いた所を 0 で埋める。
    #[test]
    fn a_byte_shift_moves_whole_bytes(a in wide(), count in prop_oneof![0..20u8, any::<u8>()], left in any::<bool>()) {
        let from = a.to_le_bytes();
        let by = usize::from(count);
        let expected = core::array::from_fn(|at| if left { at.checked_sub(by) } else { at.checked_add(by) }.and_then(|at| from.get(at)).copied().unwrap_or_default());
        prop_assert_eq!(lanes::shift_bytes(left, a, count), u128::from_le_bytes(expected));
    }

    /// 整数の演算は、広い整数で計算した値を、飽和なら端に、他は欄の幅で割った余りにしたもの。
    #[test]
    fn whole_lanes_match_wide_integers(op in one_of(&INTS), width in one_of(&WIDTHS), a in wide(), b in wide(), same in any::<bool>()) {
        let b = if same { a } else { b };
        // 掛け算の命令は 8 バイトの欄に無い。
        let multiplies = matches!(op, Int::MulLow | Int::MulHigh | Int::MulHighUnsigned);
        let width = if multiplies && width == Lane::Q { Lane::W } else { width };
        let bits = bytes(width).saturating_mul(8);
        let half = 1_i128 << bits.saturating_sub(1);
        let most = (1_i128 << bits).saturating_sub(1);
        let expected = |a: u64, b: u64| {
            let (a, b) = (i128::from(a), i128::from(b));
            let signed = |value: i128| if value >= half { value.saturating_sub(most).saturating_sub(1) } else { value };
            let (x, y) = (signed(a), signed(b));
            let edge = |value: i128| value.clamp(half.saturating_neg(), half.saturating_sub(1));
            let value = match op {
                Int::Add => a.saturating_add(b),
                Int::Sub => a.saturating_sub(b),
                Int::AddSigned => edge(x.saturating_add(y)),
                Int::SubSigned => edge(x.saturating_sub(y)),
                Int::AddUnsigned => a.saturating_add(b).min(most),
                Int::SubUnsigned => a.saturating_sub(b).max(0),
                Int::Equal => if a == b { most } else { 0 },
                Int::Greater => if x > y { most } else { 0 },
                Int::MulLow => x.saturating_mul(y),
                Int::MulHigh => x.saturating_mul(y) >> bits,
                Int::MulHighUnsigned => a.saturating_mul(b) >> bits,
                Int::Average => a.saturating_add(b).saturating_add(1) >> 1,
                Int::MinUnsigned => a.min(b),
                Int::MaxUnsigned => a.max(b),
                Int::MinSigned => x.min(y),
                Int::MaxSigned => x.max(y),
            };
            u64::try_from(value & most).unwrap()
        };
        let whole: Vec<u64> = cut(a, width).into_iter().zip(cut(b, width)).map(|(a, b)| expected(a, b)).collect();
        prop_assert_eq!(&cut(lanes::lanewise(width, a, b, |x, y| lanes::int(op, width, x, y)), width), &whole);
        let mut control = Mxcsr::INIT;
        prop_assert_eq!(control.binary(Binary::Int(op, width), a, b).map(|value| cut(value, width)), Ok(whole));
    }

    /// 二つの値の実数の演算は、最も近い値への丸めならホストの演算と同じ。大小は、NaN か 0 どうしなら二つ目。
    #[test]
    fn real_lanes_match_the_host(op in one_of(&FLOATS), (size, a, b) in sized()) {
        let (x, y) = (value(size, a), value(size, b));
        let made = sse::float(op, size, a, b, Mode::NEAREST);
        let picks = |first: bool| if first { a } else { b };
        let expected = match op {
            Float::Min => picks(x < y),
            Float::Max => picks(x > y),
            Float::Sub => stored(size, x - y),
            Float::Mul => stored(size, x * y),
            Float::Div => stored(size, x / y),
            Float::Add | Float::Sqrt | Float::Rcp | Float::Rsqrt | Float::Compare(_) => stored(size, x + y),
        };
        if matches!(op, Float::Min | Float::Max) {
            prop_assert_eq!(made, min_max(size, a, b, op == Float::Max, false));
            prop_assert_eq!(made.bits, expected);
            prop_assert_eq!(made.raised.contains(Exceptions::INVALID), x.is_nan() || y.is_nan());
        } else if value(size, expected).is_nan() {
            prop_assert!(value(size, made.bits).is_nan());
        } else {
            prop_assert_eq!(made.bits, expected);
        }
    }

    /// 比べ方の八つの述語はホストの比較と同じで、順の無い組を無効とするのは大小の述語だけ (合図を送る NaN はいつも)。
    #[test]
    fn predicates_match_the_host((size, a, b) in sized(), same in any::<bool>()) {
        let b = if same { a } else { b };
        let (x, y) = (value(size, a), value(size, b));
        let order = x.partial_cmp(&y);
        let answers = [x == y, x < y, x <= y, order.is_none(), x != y, !matches!(order, Some(Ordering::Less)), order.is_none_or(Ordering::is_gt), order.is_some()];
        for (predicate, holds) in Predicate::ALL.into_iter().zip(answers) {
            prop_assert_eq!(predicate.holds(order), holds, "{:?}", predicate);
            prop_assert_eq!(predicate.signaling(), matches!(predicate.number(), 1 | 2 | 5 | 6));
            let made = sse::float(Float::Compare(predicate), size, a, b, Mode::NEAREST);
            let all = if size == Size::Single { 0xFFFF_FFFF } else { u64::MAX };
            prop_assert_eq!(made.bits, if holds { all } else { 0 });
            let invalid = signals(size, a) || signals(size, b) || (order.is_none() && predicate.signaling());
            prop_assert_eq!(made.raised.contains(Exceptions::INVALID), invalid);
        }
        // 旗へ書く比較: 順が無ければ ZF・PF・CF の全て、小さければ CF、等しければ ZF。
        let flags = match order {
            None => Flags::ZF | Flags::PF | Flags::CF,
            Some(Ordering::Less) => Flags::CF,
            Some(Ordering::Equal) => Flags::ZF,
            Some(Ordering::Greater) => 0,
        };
        for signaling in [false, true] {
            let mut sse = Sse::INIT;
            sse.set_xmm(3, a.into());
            let update = sse.compare_flags(size, signaling, 3, b.into());
            prop_assert_eq!(update.map(|update| (update.mask(), update.value())), Ok((Flags::STATUS, flags)));
            let mut control = Mxcsr::INIT;
            prop_assert_eq!(control.compare_flags(size, signaling, a.into(), b.into()).map(Update::value), Ok(flags));
            let invalid = signals(size, a) || signals(size, b) || (signaling && order.is_none());
            prop_assert_eq!(control.bits() & Exceptions::INVALID.bits() != 0, invalid);
            prop_assert_eq!(sse.mxcsr_bits(), control.bits());
        }
    }

    /// 一つの欄の命令は一番下の欄だけを、全ての欄の命令はどの欄も、別々に計算する。旗は全ての欄のものを合わせる。
    #[test]
    fn a_scalar_touches_only_the_lowest_lane(op in one_of(&FLOATS), size in one_of(&SIZES), a in wide(), b in wide(), dst in 0..8u8) {
        let width = lanes::width(size).1;
        let (from, with) = (cut(a, width), cut(b, width));
        for (shape, touched) in [(Lanes::scalar(size), 1), (Lanes::packed(size), from.len())] {
            prop_assert_eq!(shape.size(), size);
            prop_assert_eq!(usize::try_from(shape.count()).unwrap(), touched);
            let results: Vec<_> = from.iter().zip(&with).take(touched).map(|(a, b)| sse::float(op, size, *a, *b, Mode::NEAREST)).collect();
            let expected: Vec<u64> = results.iter().map(|result| result.bits).chain(from.iter().copied().skip(touched)).collect();
            let mut sse = Sse::INIT;
            sse.set_xmm(dst, a);
            prop_assert_eq!(sse.binary(Binary::Float(op, shape), dst, b), Ok(()));
            prop_assert_eq!(cut(sse.reg(dst), width), expected);
            for other in (0..8).filter(|other| *other != dst) {
                prop_assert_eq!(sse.reg(other), 0);
            }
            let raised = results.iter().fold(Mxcsr::INIT.bits(), |bits, result| bits | result.raised.bits());
            prop_assert_eq!(sse.mxcsr_bits(), raised);
        }
    }

    /// 隠した例外は旗を立てるだけで、隠していない例外が一つでも起きれば、その例外を返して止まる。欄の順では変わらない。
    #[test]
    fn unmasked_exceptions_stop(cases in prop::collection::vec((one_of(&FLOATS), sized()), 1..5), masked in any::<u8>(), old in 0..0x40u16) {
        let masks = exceptions(masked.into());
        let start = Mxcsr::from_bits(masks.bits() << 7 | old);
        let results: Vec<_> = cases.iter().map(|(op, (size, a, b))| sse::float(*op, *size, *a, *b, Mode::NEAREST)).collect();
        let mut control = start;
        let answer = control.settle(&results);
        let raised = results.iter().fold(0, |all, result| all | result.raised.bits());
        // 計算の前に分かる例外 (無効・非正規化数・0 での除算) が止めれば、計算の後の例外は起きない。
        let before = raised & 0x7;
        if before & !masks.bits() != 0 {
            prop_assert_eq!(answer, Err(exceptions(before & !masks.bits())));
            prop_assert_eq!(control.bits(), start.bits() | before);
        } else {
            let tiny = results.iter().any(|result| result.tiny) && !masks.contains(Exceptions::UNDERFLOW);
            let large = raised & Exceptions::OVERFLOW.bits() & !masks.bits() != 0;
            if !tiny && !large {
                let left = raised & !masks.bits();
                prop_assert_eq!(control.bits(), start.bits() | raised);
                prop_assert_eq!(answer, if left == 0 { Ok(()) } else { Err(exceptions(left)) });
            } else {
                let stopped = answer.map_or_else(|stopped| stopped, |()| Exceptions::NONE);
                prop_assert_eq!((stopped.contains(Exceptions::UNDERFLOW), stopped.contains(Exceptions::OVERFLOW)), (tiny, large));
                prop_assert_eq!(control.bits() & stopped.bits(), stopped.bits());
                prop_assert_eq!(stopped.bits() & masks.bits(), 0);
            }
        }
        let mut other = start;
        prop_assert_eq!(other.settle(&results.iter().rev().copied().collect::<Vec<_>>()), answer);
        prop_assert_eq!(other.bits(), control.bits());
    }

    /// 整数からの変換は正確な値を一度だけ丸めたもの。二つ並んだ整数は、下の欄から倍精度になる。
    #[test]
    fn integers_convert_with_one_rounding(value in prop_oneof![any::<i64>(), any::<i32>().prop_map(i64::from), -9..9i64], pair in any::<[i32; 2]>()) {
        let low = u32::try_from(value & 0xFFFF_FFFF).unwrap();
        let high = i32::try_from(value >> 32).unwrap();
        let double = f64::from(high) * 4_294_967_296.0 + f64::from(low);
        prop_assert_eq!(ieee::from_int(Size::Double, value, Mode::NEAREST).bits, double.to_bits());
        if let Ok(value) = i32::try_from(value) {
            prop_assert_eq!(ieee::from_int(Size::Single, value.into(), Mode::NEAREST).bits, stored(Size::Single, f64::from(value)));
        }
        let mut sse = Sse::INIT;
        sse.from_ints(5, pair.map(i32::cast_unsigned));
        prop_assert_eq!(cut(sse.reg(5), Lane::Q), pair.map(|value| f64::from(value).to_bits()).to_vec());
    }

    /// 逆数と平方根の逆数の近似は、相対の誤りが 1.5 × 2^-12 まで。0 と無限大と負の数と NaN は規則の値。
    #[test]
    fn approximations_are_close(bits in real(Size::Single).prop_map(low32)) {
        let x = f32::from_bits(bits);
        let (inverse, root) = (f32::from_bits(reciprocal(bits)), f32::from_bits(reciprocal_root(bits)));
        const NEAR: f64 = 1.5 / 4096.0;
        prop_assert_eq!(inverse.is_sign_negative(), x.is_sign_negative());
        if x.is_nan() {
            prop_assert_eq!((reciprocal(bits), reciprocal_root(bits)), (bits | 0x40_0000, bits | 0x40_0000));
        } else if x.is_normal() {
            if x.abs() < 8.0e37 {
                prop_assert!((f64::from(inverse) * f64::from(x) - 1.0).abs() <= NEAR, "{x} {inverse}");
            } else {
                prop_assert!(inverse.abs() <= 1.0 / 8.0e37);
            }
            if x > 0.0 {
                prop_assert!((f64::from(root) * f64::from(x).sqrt() - 1.0).abs() <= NEAR, "{x} {root}");
            } else {
                prop_assert_eq!(root.to_bits(), 0xFFC0_0000);
            }
        } else if x.is_infinite() {
            prop_assert_eq!(reciprocal(bits), bits & 0x8000_0000);
            prop_assert_eq!(root.to_bits(), if x > 0.0 { 0 } else { 0xFFC0_0000 });
        } else {
            // 非正規化数は 0 として読む。
            prop_assert_eq!((inverse.abs(), root.abs()), (f32::INFINITY, f32::INFINITY));
            prop_assert_eq!(root.is_sign_negative(), x.is_sign_negative());
        }
    }

    /// 写しの向き: 読む命令は登録へ、書く命令は相手へ。
    #[test]
    fn a_move_ends_where_it_points(xmm in 0..8u8, at in any::<u32>()) {
        let (own, other) = (Xmm::Reg(xmm), Xmm::Mem(MemRef::absolute(at)));
        prop_assert_eq!(Way::Load.ends(xmm, other), (own, other));
        prop_assert_eq!(Way::Store.ends(xmm, other), (other, own));
    }
}
