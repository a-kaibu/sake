//! 番号の試験。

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
