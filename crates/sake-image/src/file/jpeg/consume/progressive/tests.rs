use super::*;

/// 期待する読み足しは Windows 実機の記録 (guest/wicstpg.golden)。
#[test]
fn rows_need_the_last_scan_down_to_them() {
    let Planned::Progressive(plan) = Plan::of(include_bytes!("../data/prog420.jpg")) else { panic!("段階のある絵でない") };
    assert_eq!((plan.advance(4096, 17, Shrink::Whole), plan.advance(4096, 32, Shrink::Whole)), (Reached::Ready, Reached::More));
    assert_eq!((plan.ready(4096), plan.ready(4650)), (30, 96));
    assert_eq!(plan.advance(4650, 96, Shrink::Half), Reached::Unmeasured);
}

/// 色を間引かない絵は、次の MCU の行を見ない。
#[test]
fn full_colour_rows_need_no_rows_below() {
    let Planned::Progressive(plan) = Plan::of(include_bytes!("../data/prog444.jpg")) else { panic!("色を間引かない絵でない") };
    for (rows, reached) in [(32, Reached::Ready), (40, Reached::More)] {
        assert_eq!(plan.advance(8192, rows, Shrink::Whole), reached, "{rows}");
    }
}

#[test]
fn sequential_and_cut_files_are_told_apart() {
    let data = include_bytes!("../data/prog420.jpg");
    assert_eq!(Plan::of(include_bytes!("../data/big.jpg")), Planned::Sequential);
    assert_eq!(Plan::of(&data[..4096]), Planned::More);
    assert_eq!(Plan::of(&[0xff, 0xd8, 0x00, 0x00]), Planned::Unmeasured);
}
