//! 番号の試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Handles, Names};

#[test]
fn every_handle_has_its_own_number() {
    let mut names = Handles::default();
    // 下位 16 ビットに近い空き、特別な値を避けた所、上位だけが違うもの、0xFFFF を回る所。
    let cases = [(0x0001_0002, 0x100), (0x0001_0202, 0x200), (0x0005_0200, 0x204), (0xABCD_FEFF, 0xFEFC), (0x0101_FEFF, 0xFF00), (0x0102_FEFF, 0x104), (0x100, 0x108)];
    for (wide, thin) in cases {
        assert_eq!(names.narrow(wide), Some(thin), "{wide:#x}");
    }
    for (wide, thin) in cases {
        assert_eq!((names.narrow(wide), names.wide(thin)), (Some(thin), wide));
    }
    for (wide, thin) in [(0, 0), (1, 1), (0xFFFF_FFFF, 0xFFFF), (0xFFFF_FFFE, 0xFFFE), (0xFF, 0xFF), (0xFFFF_FF01, 0xFF01)] {
        assert_eq!((names.narrow(wide), names.wide(thin)), (Some(thin), wide));
    }
    assert_eq!(names.wide(0x1234), 0x1234);
}

#[test]
fn a_forgotten_number_is_free_again() {
    let mut names = Handles::default();
    assert_eq!((names.narrow(0x7_0400), names.narrow(0x8_0400)), (Some(0x400), Some(0x404)));
    names.forget(0x400);
    names.forget(0x500);
    assert_eq!((names.wide(0x400), names.wide(0x404)), (0x400, 0x8_0400));
    assert_eq!((names.narrow(0x9_0400), names.narrow(0x7_0400)), (Some(0x400), Some(0x408)));
}

#[test]
fn numbers_run_out() {
    let mut names = Handles::default();
    let given = (0x1_0000..0x8_0000).step_by(4).take_while(|value| names.narrow(*value).is_some()).count();
    // 0x100 から 0xFF00 までの 4 の倍数。
    assert_eq!(given, 0x3F81);
    let full = names.clone();
    assert_eq!((names.narrow(0x7777_0000), &names), (None, &full));
    names.forget(0x2000);
    assert_eq!(names.narrow(0x7777_0000), Some(0x2000));
}

#[test]
fn a_retired_number_is_reused_last() {
    let mut names = Handles::default();
    let given = (0x1_0000..0x8_0000).step_by(4).map_while(|value| names.narrow(value).map(|number| (value, number))).collect::<Vec<_>>();
    let [(first, one), (second, two), ..] = given[..] else { panic!("番号が付かない") };
    names.retire(one);
    names.retire(two);
    // 付けていない番号。
    names.retire(0x10);
    // 空くまでは、無くなったハンドルを指す。もう一度渡したハンドルの番号は、使われている番号に戻る。
    assert_eq!((names.wide(one), names.wide(two)), (first, second));
    assert_eq!(names.narrow(second), Some(two));
    assert_eq!((names.narrow(0x7777_0000), names.wide(one)), (Some(one), 0x7777_0000));
    assert_eq!(names.narrow(0x6666_0000), None);
}

/// 番号と、ハンドルと、無くなったか。
type Given = BTreeMap<u16, (u32, bool)>;

/// 4 の倍数の番号を全て付け終えた表。
fn filled() -> (Handles, Given) {
    let (mut names, mut given) = (Handles::default(), Given::new());
    for value in (0x1_0000..0x8_0000).step_by(4) {
        let Some(number) = names.narrow(value) else { break };
        given.insert(number, (value, false));
    }
    (names, given)
}

/// 特別な値 (絶対値が 0x100 より小さい) でない、`value` に近い 4 の倍数から順に探した番号。
fn numbered(given: &Given, value: u32) -> Option<u16> {
    let near = u16::try_from(value & 0xFFFC).unwrap();
    let candidates = || (0..=u16::MAX).step_by(4).map(|step| near.wrapping_add(step)).filter(|number| (0x100..=0xFF00).contains(number));
    candidates().find(|number| !given.contains_key(number)).or_else(|| candidates().find(|number| given.get(number).is_some_and(|(_, retired)| *retired)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    /// 番号は、近い空きから、無ければ無くなったハンドルのものから付き、忘れるまで同じハンドルを指す。
    #[test]
    fn numbers_match_a_table(full: bool, steps in prop::collection::vec((0..4_u8, prop_oneof![(0..3_u32, 0..0x400_u32).prop_map(|(high, low)| high << 16 | low), any::<u32>()], any::<u16>()), 0..40)) {
        let (mut names, mut given) = if full { filled() } else { Default::default() };
        for (kind, value, number) in steps {
            // 半分は、付けた番号から選ぶ。
            let number = if number & 1 == 0 { given.range(number..).next().map_or(number, |(number, _)| *number) } else { number };
            match kind {
                0 => {
                    names.forget(number);
                    given.remove(&number);
                }
                1 => {
                    names.retire(number);
                    if let Some((_, retired)) = given.get_mut(&number) {
                        *retired = true;
                    }
                }
                _ => {
                    let signed = value.cast_signed();
                    let known = given.iter().find(|(_, (wide, _))| *wide == value).map(|(number, _)| *number);
                    let expected = if (-0xFF..=0xFF).contains(&signed) {
                        Some(u16::try_from(value & 0xFFFF).unwrap())
                    } else {
                        let number = known.or_else(|| numbered(&given, value));
                        given.extend(number.map(|number| (number, (value, false))));
                        number
                    };
                    prop_assert_eq!(names.narrow(value), expected);
                    prop_assert!(expected.is_none_or(|number| names.wide(number) == value));
                }
            }
            prop_assert_eq!(names.wide(number), given.get(&number).map_or_else(|| if number > 0xFF00 { u32::from(number) | 0xFFFF_0000 } else { number.into() }, |(wide, _)| *wide));
        }
    }
}
