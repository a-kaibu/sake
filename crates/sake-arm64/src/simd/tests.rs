extern crate std;

use sake_isa::Operands;
use crate::fp::Precision;
use std::vec;

use super::*;
use proptest::prelude::*;

const LANES: [Lane; 4] = [Lane::B, Lane::H, Lane::S, Lane::D];

fn lanes() -> impl Strategy<Value = Lane> {
    prop::sample::select(LANES.to_vec())
}

/// 端の値を多く含む要素。
fn element() -> impl Strategy<Value = u64> {
    prop_oneof![
        any::<u64>(),
        prop::sample::select(vec![0, 1, u64::MAX, 0x8080_8080_8080_8080, 0x7F7F_7F7F_7F7F_7F7F, 0x8000_8000_8000_8000, 0x7FFF_FFFF_7FFF_FFFF]),
        prop::sample::select(vec![0x8000_0000_8000_0000, 1 << 63, (1 << 63) - 1]),
    ]
}

/// 要素の値を、桁ごとに足し合わせて読む。
fn read(sign: Sign, lane: Lane, bits: u64) -> i128 {
    (0..lane.bits()).map(|bit| {
        let weight = i128::from(bits >> bit & 1) << bit;
        if sign.is_signed() && bit.wrapping_add(1) == lane.bits() { weight.wrapping_neg() } else { weight }
    }).sum()
}

/// 要素へ収まらなければ、最も近い端の値。
fn clamp(sign: Sign, lane: Lane, value: i128) -> (u64, bool) {
    let bits = lane.bits();
    let most = i128::from(u64::MAX >> 64u32.wrapping_sub(if sign.is_signed() { bits.wrapping_sub(1) } else { bits }));
    let least = if sign.is_signed() { most.wrapping_add(1).wrapping_neg() } else { 0 };
    let near = value.clamp(least, most);
    (wrap(lane, near), near != value)
}

fn wrap(lane: Lane, value: i128) -> u64 {
    u64::try_from(value.rem_euclid(1i128 << lane.bits())).unwrap()
}

/// 2^`amount` で割り、`fraction` が `Rounded` なら最も近い整数 (中央は上) へ、でなければ下へ丸める。
fn quotient(value: i128, amount: u32, fraction: Fraction) -> i128 {
    let divisor = 1i128 << amount;
    value.wrapping_add(if fraction == Fraction::Rounded { divisor >> 1 } else { 0 }).div_euclid(divisor)
}

fn polynomial(a: u64, b: u64) -> u64 {
    (0..8).filter(|bit| b >> bit & 1 == 1).fold(0, |sum, bit| sum ^ (a & 0xFF) << bit)
}

proptest! {
    #[test]
    fn lanes_split_and_join_registers(value in any::<u128>(), lane in lanes(), one in any::<u64>(), at in 0u32..16) {
        let count = 128u32 >> lane.bits().trailing_zeros();
        let at = at & count.wrapping_sub(1);
        let joined = (0..count).fold(0, |whole, index| put(whole, lane, index, get(value, lane, index)));
        prop_assert_eq!(joined, value);
        let size = usize::try_from(lane.bits() / 8).unwrap();
        let bytes = value.to_le_bytes();
        let mut own = [0; 8];
        own[..size].copy_from_slice(bytes.chunks_exact(size).nth(usize::try_from(at).unwrap()).unwrap());
        prop_assert_eq!(get(value, lane, at), u64::from_le_bytes(own));
        let changed = put(value, lane, at, one);
        for index in 0..count {
            prop_assert_eq!(get(changed, lane, index), if index == at { one & ones(lane.bits()) } else { get(value, lane, index) });
            prop_assert_eq!(get(splat(lane, one), lane, index), one & ones(lane.bits()));
        }
        for precision in [Precision::Half, Precision::Single, Precision::Double] {
            prop_assert_eq!(Lane::of(precision).bits(), precision.bits());
        }
    }

    #[test]
    fn integer_lanes_match_wide_arithmetic(
        lane in lanes(), sign in any::<bool>().prop_map(Sign::from_unsigned_bit), old in element(), n in element(), m in element(), amount in 1u32..=64, fraction in any::<bool>().prop_map(Fraction::rounded_if)
    ) {
        let [o, a, b] = [old, n, m].map(|bits| read(sign, lane, bits));
        let (sum, difference) = (a.wrapping_add(b), a.wrapping_sub(b));
        let run = |op| {
            let mut status = Status::CLEAR;
            let found = binary(op, sign, lane, Sources { old, n, m }, &mut status);
            (found & ones(lane.bits()), status == Status::SATURATED)
        };
        let exact = |value| (wrap(lane, value), false);
        let holds = |yes: bool| (if yes { ones(lane.bits()) } else { 0 }, false);
        prop_assert_eq!(run(LaneOp::Add), exact(sum));
        prop_assert_eq!(run(LaneOp::Sub), exact(difference));
        prop_assert_eq!(run(LaneOp::HalvingAdd { fraction }), exact(quotient(sum, 1, fraction)));
        prop_assert_eq!(run(LaneOp::HalvingSub), exact(quotient(difference, 1, Fraction::Cut)));
        prop_assert_eq!(run(LaneOp::SaturatingAdd), clamp(sign, lane, sum));
        prop_assert_eq!(run(LaneOp::SaturatingSub), clamp(sign, lane, difference));
        prop_assert_eq!(run(LaneOp::Greater), holds(a > b));
        prop_assert_eq!(run(LaneOp::GreaterEqual), holds(a >= b));
        prop_assert_eq!(run(LaneOp::Equal), holds(a == b));
        prop_assert_eq!(run(LaneOp::Test), holds(n & m & ones(lane.bits()) != 0));
        prop_assert_eq!(run(LaneOp::Max), exact(a.max(b)));
        prop_assert_eq!(run(LaneOp::Min), exact(a.min(b)));
        prop_assert_eq!(run(LaneOp::Difference), exact(difference.abs()));
        prop_assert_eq!(run(LaneOp::DifferenceAdd), exact(o.wrapping_add(difference.abs())));

        // ずらす量は、下位 8 ビットの符号つきの数。
        let by = u32::from(m.to_le_bytes()[0].cast_signed().unsigned_abs());
        for saturate in [false, true] {
            let expected = if m.to_le_bytes()[0].cast_signed() < 0 {
                exact(if by > 65 { if fraction == Fraction::Rounded || a >= 0 { 0 } else { -1 } } else { quotient(a, by, fraction) })
            } else if by >= lane.bits() {
                let end = a.signum().wrapping_mul(1i128 << 100);
                if saturate { clamp(sign, lane, end) } else { (0, false) }
            } else if saturate {
                clamp(sign, lane, a << by)
            } else {
                exact(a << by)
            };
            prop_assert_eq!(run(LaneOp::Shift { fraction, saturate }), expected);
        }

        if lane != Lane::D {
            let double = lane.doubled();
            let product = a.wrapping_mul(b);
            prop_assert_eq!(run(LaneOp::Mul), exact(product));
            prop_assert_eq!(run(LaneOp::MulAdd), exact(o.wrapping_add(product)));
            prop_assert_eq!(run(LaneOp::MulSub), exact(o.wrapping_sub(product)));
            if sign.is_signed() {
                prop_assert_eq!(run(LaneOp::DoubleMulHigh { fraction }), clamp(Sign::Signed, lane, quotient(product.wrapping_mul(2), lane.bits(), fraction)));
            }
            let run = |op| {
                let mut status = Status::CLEAR;
                (long(op, sign, lane, Sources { old, n, m }, &mut status), status == Status::SATURATED)
            };
            let base = read(sign, double, old);
            let exact = |value| (wrap(double, value), false);
            prop_assert_eq!(run(LongOp::AddSub(AddSub::Add)), exact(sum));
            prop_assert_eq!(run(LongOp::AddSub(AddSub::Sub)), exact(difference));
            prop_assert_eq!(run(LongOp::Difference), exact(difference.abs()));
            prop_assert_eq!(run(LongOp::DifferenceAdd), exact(base.wrapping_add(difference.abs())));
            prop_assert_eq!(run(LongOp::Mul), exact(product));
            prop_assert_eq!(run(LongOp::MulAccumulate(AddSub::Add)), exact(base.wrapping_add(product)));
            prop_assert_eq!(run(LongOp::MulAccumulate(AddSub::Sub)), exact(base.wrapping_sub(product)));
            if sign.is_signed() {
                let doubled = clamp(Sign::Signed, double, product.wrapping_mul(2));
                prop_assert_eq!(run(LongOp::DoubleMul), doubled);
                let sum = clamp(Sign::Signed, double, base.wrapping_sub(read(Sign::Signed, double, doubled.0)));
                prop_assert_eq!(run(LongOp::DoubleMulAccumulate(AddSub::Sub)), (sum.0, sum.1 || doubled.1));
            }
            prop_assert_eq!(widened(AddSub::Sub, sign, lane, Operands { a: old, b: m }), wrap(double, base.wrapping_sub(b)));
            let halves = read(Sign::Unsigned, double, old).wrapping_add(read(Sign::Unsigned, double, n));
            prop_assert_eq!(high_half(AddSub::Add, fraction, lane, Operands { a: old, b: n }), wrap(lane, quotient(halves, lane.bits(), fraction)));
            // 幅を変えるずらし。
            let less = amount & lane.bits().wrapping_sub(1);
            prop_assert_eq!(widen(sign, less, lane, n), wrap(double, a << less));
            let amount = less.wrapping_add(1);
            let mut status = Status::CLEAR;
            prop_assert_eq!(narrow(None, fraction, amount, lane, old, &mut status), wrap(lane, quotient(base, amount, fraction)));
            let to = if fraction == Fraction::Rounded { sign } else { Sign::Unsigned };
            let kind = Some(Saturate { from: sign, to });
            let found = narrow(kind, fraction, amount, lane, old, &mut status);
            prop_assert_eq!((found, status == Status::SATURATED), clamp(to, lane, quotient(base, amount, fraction)));
        }
        if lane == Lane::B {
            prop_assert_eq!(run(LaneOp::PolyMul), (polynomial(n, m) & 0xFF, false));
            prop_assert_eq!(long(LongOp::PolyMul, Sign::Unsigned, lane, Sources { old: 0, n, m }, &mut Status::CLEAR.clone()), polynomial(n, m));
        }

        // 即値だけずらす。
        let run = |op, amount| {
            let mut status = Status::CLEAR;
            (shift(op, amount, lane, Changed { old, n }, &mut status), status == Status::SATURATED)
        };
        let less = amount & lane.bits().wrapping_sub(1);
        let moved = quotient(a, less.wrapping_add(1), fraction);
        prop_assert_eq!(run(ShiftOp::Right { sign, fraction, accumulate: false }, less.wrapping_add(1)), exact(moved));
        prop_assert_eq!(run(ShiftOp::Right { sign, fraction, accumulate: true }, less.wrapping_add(1)), exact(o.wrapping_add(moved)));
        prop_assert_eq!(run(ShiftOp::Left, less), exact(a << less));
        for bit in 0..lane.bits() {
            let from = |value: u64, at: u32| value >> at & 1;
            let left = if bit < less { from(old, bit) } else { from(n, bit.wrapping_sub(less)) };
            prop_assert_eq!(from(run(ShiftOp::LeftInsert, less).0, bit), left);
            let source = bit.wrapping_add(less).wrapping_add(1);
            let right = if source < lane.bits() { from(n, source) } else { from(old, bit) };
            prop_assert_eq!(from(run(ShiftOp::RightInsert, less.wrapping_add(1)).0, bit), right);
        }
        for to in [Sign::Unsigned, Sign::Signed] {
            let kind = Saturate { from: sign, to };
            prop_assert_eq!(run(ShiftOp::LeftSaturate(kind), less), clamp(to, lane, a << less));
        }
    }

    #[test]
    fn unary_lanes_match_a_bit_by_bit_model(lane in lanes(), old in element(), n in element()) {
        let bits = lane.bits();
        let top = bits.wrapping_sub(1);
        let run = |op| {
            let mut status = Status::CLEAR;
            (unary(op, lane, Changed { old, n }, &mut status) & ones(bits), status == Status::SATURATED)
        };
        let bit = |at: u32| n >> at & 1;
        let from_top = |same: u64| u64::try_from((0..bits).rev().take_while(|&at| bit(at) == same).count()).unwrap();
        prop_assert_eq!(run(LaneUnary::LeadingZeros).0, from_top(0));
        prop_assert_eq!(run(LaneUnary::LeadingSigns).0, from_top(bit(top)).wrapping_sub(1));
        prop_assert_eq!(run(LaneUnary::Ones).0, (0..bits).map(bit).sum::<u64>());
        prop_assert_eq!(run(LaneUnary::Not).0, (0..bits).map(|at| (bit(at) ^ 1) << at).sum::<u64>());
        prop_assert_eq!(run(LaneUnary::ReverseBits).0, (0..bits).map(|at| bit(at) << top.wrapping_sub(at)).sum::<u64>());
        let value = read(Sign::Signed, lane, n);
        prop_assert_eq!(run(LaneUnary::Abs { saturate: false }), (wrap(lane, value.abs()), false));
        prop_assert_eq!(run(LaneUnary::Abs { saturate: true }), clamp(Sign::Signed, lane, value.abs()));
        prop_assert_eq!(run(LaneUnary::Neg { saturate: false }), (wrap(lane, value.wrapping_neg()), false));
        prop_assert_eq!(run(LaneUnary::Neg { saturate: true }), clamp(Sign::Signed, lane, value.wrapping_neg()));
        for sign in [Sign::Unsigned, Sign::Signed] {
            let sum = read(sign, lane, old).wrapping_add(read(sign.opposite(), lane, n));
            prop_assert_eq!(run(LaneUnary::AddMixed { sign }), clamp(sign, lane, sum));
        }
        for (test, holds) in [
            (ZeroTest::Greater, value > 0),
            (ZeroTest::GreaterEqual, value >= 0),
            (ZeroTest::Equal, value == 0),
            (ZeroTest::LessEqual, value <= 0),
            (ZeroTest::Less, value < 0),
        ] {
            prop_assert_eq!(run(LaneUnary::Compare(test)).0, if holds { ones(bits) } else { 0 });
        }
    }
}
