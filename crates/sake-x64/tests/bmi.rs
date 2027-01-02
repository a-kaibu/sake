//! BMI1・BMI2・LZCNT・CRC32 の計算は、ビットを一つずつ数える定義と同じ答えになる。

#[cfg(test)]
mod definitions {
    use proptest::prelude::*;
    use sake_cpu::Flags;
    use sake_isa::Operands;
    use sake_x64::Width;
    use sake_x64::alu::Update;
    use sake_x64::alu::bmi;

    /// 幅の中のビットの番号。
    fn places(width: Width) -> std::ops::Range<u32> {
        0..width.bits()
    }

    fn bit(value: u64, at: u32) -> bool {
        value.checked_shr(at).unwrap_or(0) & 1 != 0
    }

    /// 番号ごとの真偽から値を組む。
    fn built(width: Width, of: impl Fn(u32) -> bool) -> u64 {
        places(width).filter(|at| of(*at)).fold(0, |sum, at| sum | 1 << at)
    }

    fn lowest(width: Width, a: u64) -> Option<u32> {
        places(width).find(|at| bit(a, *at))
    }

    /// 決める状態のビットが、この値になっていること。
    fn flags(update: Update, result: u64, width: Width, carry: bool, undefined: u32) -> Result<(), TestCaseError> {
        let sign = bit(result, width.bits().wrapping_sub(1));
        let decided = Flags::STATUS & !undefined;
        let want = [(result == 0, Flags::ZF), (sign, Flags::SF), (carry, Flags::CF)].iter().filter(|(set, _)| *set).fold(0, |sum, (_, flag)| sum | flag);
        prop_assert_eq!(update.mask(), Flags::STATUS);
        prop_assert_eq!(update.undefined(), undefined);
        prop_assert_eq!(update.value() & decided, want & decided);
        Ok(())
    }

    fn width() -> impl Strategy<Value = Width> {
        prop_oneof![Just(Width::W32), Just(Width::W64)]
    }

    /// 端の値が出やすい値。
    fn value() -> impl Strategy<Value = u64> {
        prop_oneof![any::<u64>(), 0u64..0x50, (0u32..64).prop_map(|at| 1 << at), Just(u64::MAX), Just(0xFFFF_FFFF_0000_0000)]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn bit_manipulation_matches_the_definitions(width in width(), a in value(), b in value(), count in any::<u8>()) {
            // ANDN・BLS*・BZHI が定めないビット。
            let low = Flags::AF | Flags::PF;
            let size = width.bits();

            let (result, update) = bmi::and_not(width, Operands { a, b });
            prop_assert_eq!(result, built(width, |at| !bit(a, at) && bit(b, at)));
            flags(update, result, width, false, low)?;

            let first = lowest(width, a);
            let (result, update) = bmi::reset_lowest(width, a);
            prop_assert_eq!(result, built(width, |at| bit(a, at) && Some(at) != first));
            flags(update, result, width, first.is_none(), low)?;

            let (result, update) = bmi::mask_through_lowest(width, a);
            prop_assert_eq!(result, built(width, |at| first.is_none_or(|first| at <= first)));
            flags(update, result, width, first.is_none(), low)?;

            let (result, update) = bmi::isolate_lowest(width, a);
            prop_assert_eq!(result, built(width, |at| Some(at) == first));
            flags(update, result, width, first.is_some(), low)?;

            let index = u32::from(b.to_le_bytes()[0]);
            let (result, update) = bmi::zero_high(width, Operands { a, b });
            prop_assert_eq!(result, built(width, |at| at < index && bit(a, at)));
            flags(update, result, width, index >= size, low)?;

            let [start, length, ..] = b.to_le_bytes();
            let (result, update) = bmi::extract(width, Operands { a, b });
            let source = a & width.mask();
            prop_assert_eq!(result, built(width, |at| at < u32::from(length) && bit(source, at.wrapping_add(u32::from(start)))));
            prop_assert_eq!(update.undefined(), Flags::AF | Flags::SF | Flags::PF);
            prop_assert_eq!(update.value() & (Flags::ZF | Flags::CF | Flags::OF), if result == 0 { Flags::ZF } else { 0 });

            // PDEP は mask の立った位置へ順に置き、PEXT はその逆に詰める。
            let spots: Vec<u32> = places(width).filter(|at| bit(b, *at)).collect();
            let deposited = built(width, |at| spots.iter().position(|spot| *spot == at).and_then(|k| u32::try_from(k).ok()).is_some_and(|k| bit(a, k)));
            prop_assert_eq!(bmi::deposit(width, Operands { a, b }), deposited);
            let gathered = built(width, |k| usize::try_from(k).ok().and_then(|k| spots.get(k)).is_some_and(|spot| bit(a, *spot)));
            prop_assert_eq!(bmi::gather(width, Operands { a, b }), gathered);

            for leading in [false, true] {
                let order = |at: u32| if leading { size.wrapping_sub(1).wrapping_sub(at) } else { at };
                let zeros = places(width).take_while(|at| !bit(a, order(*at))).count();
                let (result, update) = bmi::zeros(leading, width, a);
                prop_assert_eq!(usize::try_from(result).ok(), Some(zeros));
                let empty = a & width.mask() == 0;
                prop_assert_eq!(update.undefined(), Flags::OF | Flags::SF | Flags::AF | Flags::PF);
                prop_assert_eq!(update.value() & (Flags::CF | Flags::ZF), if empty { Flags::CF } else if zeros == 0 { Flags::ZF } else { 0 });
            }

            let by = u32::from(count) & size.wrapping_sub(1);
            prop_assert_eq!(bmi::shift_left(width, Operands { a, b: u64::from(count) }), built(width, |at| at >= by && bit(a, at.wrapping_sub(by))));
            prop_assert_eq!(bmi::shift_right(width, Operands { a, b: u64::from(count) }), built(width, |at| at.wrapping_add(by) < size && bit(a, at.wrapping_add(by))));
            prop_assert_eq!(bmi::shift_arithmetic(width, Operands { a, b: u64::from(count) }), built(width, |at| bit(a, at.wrapping_add(by).min(size.wrapping_sub(1)))));
            prop_assert_eq!(bmi::rotate_right(width, a, count), built(width, |at| bit(a, at.wrapping_add(by) & size.wrapping_sub(1))));

            // CRC32 は SDM の定義: 値と初めの値をビットの逆順にして、生成多項式 0x11EDC6F41 で割った余りの逆順。
            for crc_width in [Width::W8, Width::W16, Width::W32, Width::W64] {
                let bits = crc_width.bits();
                let source = u128::from((a & crc_width.mask()).reverse_bits() >> 64u32.wrapping_sub(bits));
                let mut rest = source << 32 ^ u128::from(u32::from_le_bytes([count, count, count, count]).reverse_bits()) << bits;
                for at in (32..bits.wrapping_add(32)).rev() {
                    if rest >> at & 1 != 0 {
                        rest ^= 0x1_1EDC_6F41 << at.wrapping_sub(32);
                    }
                }
                let want = u32::try_from(rest).map(u32::reverse_bits);
                prop_assert_eq!(Ok(bmi::crc32c(crc_width, u32::from_le_bytes([count, count, count, count]), a)), want);
            }

            let product = u128::from(a & width.mask()).wrapping_mul(u128::from(b & width.mask()));
            let (high, lower) = bmi::multiply(width, Operands { a, b });
            prop_assert_eq!(u128::from(high) << size | u128::from(lower), product);
        }
    }
}
