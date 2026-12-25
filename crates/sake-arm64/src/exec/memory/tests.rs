use super::*;
use alloc::vec;
use proptest::prelude::*;

/// 整数の端と、各幅の符号の境を混ぜた値。
fn values() -> impl Strategy<Value = u64> {
    prop_oneof![
        any::<u64>(),
        proptest::sample::select(vec![0, 1, 0x7F, 0x80, 0xFF, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x7FFF_FFFF_FFFF_FFFF, 0x8000_0000_0000_0000, u64::MAX]),
    ]
}

fn ops() -> impl Strategy<Value = AtomicOp> {
    proptest::sample::select(vec![AtomicOp::Add, AtomicOp::Clear, AtomicOp::Xor, AtomicOp::Set, AtomicOp::SignedMax, AtomicOp::SignedMin, AtomicOp::UnsignedMax, AtomicOp::UnsignedMin, AtomicOp::Swap])
}

/// `bytes` バイトの下位を、符号つきの値として読む。
fn signed(value: u64, bytes: u32) -> i64 {
    let unused = 64_u32.strict_sub(bytes.strict_mul(8));
    (value.strict_shl(unused)).cast_signed().strict_shr(unused)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 一つの単位としての演算は、メモリの大きさの整数で計算した値を書く。相手のレジスタの上の余りは結果に現れない。
    #[test]
    fn atomic_operations_work_at_the_width_of_memory(op in ops(), size in proptest::sample::select(vec![MemSize::B1, MemSize::B2, MemSize::B4, MemSize::B8]), old in values(), operand in values()) {
        let bytes = u32::try_from(size.span().bytes()).unwrap();
        let cut = |value: u64| value & u64::MAX.strict_shr(64_u32.strict_sub(bytes.strict_mul(8)));
        let (a, b) = (cut(old), cut(operand));
        let expected = match op {
            AtomicOp::Add => a.wrapping_add(b),
            AtomicOp::Clear => a & !b,
            AtomicOp::Xor => a ^ b,
            AtomicOp::Set => a | b,
            AtomicOp::SignedMax => signed(a, bytes).max(signed(b, bytes)).cast_unsigned(),
            AtomicOp::SignedMin => signed(a, bytes).min(signed(b, bytes)).cast_unsigned(),
            AtomicOp::UnsignedMax => a.max(b),
            AtomicOp::UnsignedMin => a.min(b),
            AtomicOp::Swap => b,
        };
        prop_assert_eq!(cut(combine(op, size, a, operand)), cut(expected));
    }

    /// 組の二つの値は、つないで分けると、幅で切った値に戻る。
    #[test]
    fn pairs_join_and_split_back(size in proptest::sample::select(vec![Size::W, Size::X]), low in values(), high in values()) {
        prop_assert_eq!(split(size, join(size, low, high)), (size.cut(low), size.cut(high)));
    }

    /// 符号を広げる読みは、読んだ幅の符号つきの値を、レジスタの幅で切ったものになる。
    #[test]
    fn signed_loads_extend_from_the_width_read(size in proptest::sample::select(vec![Size::W, Size::X]), span in proptest::sample::select(vec![Span::B1, Span::B2, Span::B4]), value in values()) {
        let bytes = u32::try_from(span.bytes()).unwrap();
        let read = value & u64::MAX.strict_shr(64_u32.strict_sub(bytes.strict_mul(8)));
        prop_assert_eq!(widened(Widen::Sign(size), span, read), size.cut(signed(read, bytes).cast_unsigned()));
        prop_assert_eq!(widened(Widen::Zero, span, read), read);
    }
}
