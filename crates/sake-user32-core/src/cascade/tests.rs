use proptest::prelude::{Just, ProptestConfig, Strategy, prop_assert, prop_assert_eq, prop_oneof, proptest};

use super::{Area, Asked, Cascade, Corner, DEFAULT, Extent};

/// 1024x768 の画面。作業の領域は下の 48 を除く (guest/cwdefault.golden の screen・work)。
const XGA: Area = Area { screen: Extent { width: 1024, height: 768 }, work: Extent { width: 1024, height: 720 } };

const ALL: Asked = Asked { corner: Corner { left: DEFAULT, top: DEFAULT }, size: Extent { width: DEFAULT, height: DEFAULT } };

fn area() -> impl Strategy<Value = Area> {
    (320..4000i32, 240..3000i32).prop_map(|(width, height)| Area { screen: Extent { width, height }, work: Extent { width, height: height.saturating_sub(40) } })
}

fn length() -> impl Strategy<Value = i32> {
    prop_oneof![Just(DEFAULT), 0..2000i32]
}

fn asked() -> impl Strategy<Value = Asked> {
    (length(), length(), length(), length()).prop_map(|(left, top, width, height)| Asked { corner: Corner { left, top }, size: Extent { width, height } })
}

/// 既定のウィンドウを `count` 個作ったときの位置の並び。
fn walk(area: Area, count: usize) -> Vec<i32> {
    let mut cascade = Cascade::default();
    let mut out = Vec::new();
    for _ in 0..count {
        let (placed, next) = cascade.place(area, ALL);
        cascade = next;
        out.push(placed.corner.left);
    }
    out
}

#[test]
fn the_positions_repeat_after_the_last_one_that_fits() {
    assert_eq!(walk(XGA, 9), [26, 26, 52, 78, 104, 130, 156, 26, 26]);
    assert_eq!(XGA.default_size(), Extent { width: 768, height: 519 });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// 既定の大きさのウィンドウは、作業の領域の最小化の段より上に収まる。
    #[test]
    fn a_default_window_stays_above_the_icon_row(area in area(), count in 1..80usize) {
        let size = area.default_size();
        for left in walk(area, count) {
            prop_assert!(left.saturating_add(size.width) <= area.work.width);
            prop_assert!(left.saturating_add(size.height) <= area.work.height.saturating_sub(28));
        }
    }

    /// 段が進むのは、位置を既定にしたときだけ。既定の無い指定はそのまま。
    #[test]
    fn only_a_default_position_advances(area in area(), asked in asked(), before in 0..5usize) {
        let mut cascade = Cascade::default();
        for _ in 0..before {
            cascade = cascade.place(area, ALL).1;
        }
        let (placed, next) = cascade.place(area, asked);
        if asked.corner.left != DEFAULT {
            prop_assert_eq!(next, cascade);
        }
        let none = asked.corner.left != DEFAULT && asked.corner.top != DEFAULT && asked.size.width != DEFAULT;
        if none {
            prop_assert_eq!(placed, asked);
        }
        prop_assert!(placed.corner.left != DEFAULT && placed.size.width != DEFAULT);
    }
}
