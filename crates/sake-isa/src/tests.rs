//! 番地と障害の性質。番地の計算は、一回り広い整数で計算して端で回した値と比べる。

use proptest::prelude::*;

use super::{Access, Addr64, Address, Alignment, Cause, Fraction, Gate, MemFault, QuietNan, Sign};

/// 端と小さな数の混ざる 64 ビットの数。
fn edgy() -> impl Strategy<Value = u64> {
    prop_oneof![any::<u64>(), 0..5u64, 0xFFFF_FFFF_FFFF_FFFA..=u64::MAX, 0xFFFF_FFF0..0x1_0000_0010u64]
}

/// `value` を 2 の `bits` 乗で割った余り。
fn wrapped(value: u128, bits: u32) -> u64 {
    u64::try_from(value.checked_rem(1 << bits).unwrap()).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 16 バイトを読む元だけが揃いを求める。
    #[test]
    fn only_whole_operands_need_alignment(bytes in prop_oneof![any::<u8>(), Just(16)]) {
        prop_assert_eq!(Alignment::of_operand(bytes) == Alignment::Sixteen, bytes == 16);
    }

    /// 静かな NaN でも例外を起こすことを表す欄が立っているときだけ無効な演算にする。
    #[test]
    fn a_signaling_bit_names_the_quiet_nan(set: bool) {
        prop_assert_eq!(QuietNan::raises_if(set).raises(), set);
        prop_assert_eq!(QuietNan::raises_if(set) == QuietNan::Raises, set);
    }

    /// 丸めるかを表す欄が立っているときだけ丸める。
    #[test]
    fn a_rounding_bit_names_the_fraction(set: bool) {
        prop_assert_eq!(Fraction::rounded_if(set) == Fraction::Rounded, set);
    }

    /// 符号なしを表す欄が立っていなければ符号つきで、逆の見方は欄を裏返すのと同じ。
    #[test]
    fn an_unsigned_bit_names_the_sign(unsigned: bool) {
        let sign = Sign::from_unsigned_bit(unsigned);
        prop_assert_eq!(sign.is_signed(), !unsigned);
        prop_assert_eq!(sign.opposite(), Sign::from_unsigned_bit(!unsigned));
    }

    /// 番地は持たせた値のままで、進めると空間の端で回る。
    #[test]
    fn an_address_wraps_at_the_end_of_the_space(at in edgy(), by in edgy()) {
        prop_assert_eq!(Addr64::new(at).get(), at);
        prop_assert_eq!(Addr64::new(at).wrapping_add(by).get(), wrapped(u128::from(at).saturating_add(by.into()), 64));
    }

    /// 番地は幅の端で回り、進めた距離は引くと戻る。
    #[test]
    fn a_distance_wraps_with_the_width_of_the_address(at in edgy(), low in any::<u32>(), by in edgy()) {
        let sum = |at: u64| u128::from(at).saturating_add(by.into());
        prop_assert_eq!(Addr64::new(at).plus(by).get(), wrapped(sum(at), 64));
        prop_assert_eq!(Addr64::new(at).plus(by).since(Addr64::new(at)), by);
        prop_assert_eq!(u64::from(low.plus(by)), wrapped(sum(low.into()), 32));
        prop_assert_eq!(low.plus(by).since(low), wrapped(by.into(), 32));
    }

    /// 読んで書く命令の障害は、読む障害も書く障害として伝える。番地と理由は変えない。
    #[test]
    fn an_update_reports_its_reads_as_writes(addr in any::<u32>(), access in prop::sample::select(&[Access::Read, Access::Write, Access::Execute][..]), cause in prop::sample::select(&[Cause::NotPresent, Cause::Protection, Cause::Guard][..])) {
        let fault = MemFault { addr, access, cause };
        let reported = if access == Access::Execute { Access::Execute } else { Access::Write };
        prop_assert_eq!(fault.of_update(), MemFault { addr, access: reported, cause });
    }

    /// 門は、両端を含む範囲の番地だけを含む。
    #[test]
    fn a_gate_holds_its_ends(first in 0..20u32, last in 0..20u32, high in edgy()) {
        let gate = Gate { first, last };
        let wide = Gate { first: Addr64::new(high), last: Addr64::new(high) };
        for addr in 0..22 {
            prop_assert_eq!(gate.contains(addr), (first..=last).any(|inside| inside == addr));
            prop_assert_eq!(wide.contains(Addr64::new(addr.into())), u64::from(addr) == high);
        }
        prop_assert!(wide.contains(Addr64::new(high)));
    }
}
