use proptest::prelude::*;
use sake_geom::{Point, Rect, Size};

use super::{Across, Anchor, Down, Gutter, Layout, Row, layout, place};

const fn entry(name: i32) -> Row {
    Row::Entry { name, accelerator: None }
}

fn size(rows: &[Row], gutter: Gutter) -> (i32, i32) {
    let laid = layout(rows, gutter).unwrap();
    (laid.size.width, laid.size.height)
}

/// 記録のメニューの大きさ (名前の幅はメニューの書体の表の値)。
#[test]
fn recorded_menu_sizes() {
    // File (Open, Exit)、Help (About, Update)、More (First, Sub, Last)、区切りのある TrackPopupMenu。
    assert_eq!(size(&[entry(29), entry(18)], Gutter::Plain), (127, 50));
    assert_eq!(size(&[entry(33), entry(38)], Gutter::Plain), (136, 50));
    assert_eq!(size(&[entry(22), entry(20), entry(21)], Gutter::Plain), (120, 72));
    assert_eq!(size(&[entry(29), Row::Separator, entry(18)], Gutter::Plain), (127, 59));
    // システムメニュー (Restore, Move, Size, Minimize, Maximize, 区切り, Close Alt+F4)。
    let system = [entry(39), entry(30), entry(20), entry(49), entry(50), Row::Separator, Row::Entry { name: 29, accelerator: Some(35) }];
    assert_eq!(size(&system, Gutter::System), (185, 147));
    // タブのある項目と他の項目の名前の幅は、同じ列を使う。
    assert_eq!(size(&[Row::Entry { name: 24, accelerator: Some(33) }, entry(46)], Gutter::Plain).0, 177);
}

/// 記録のサブメニューと、右下に揃えたメニューの位置。
#[test]
fn recorded_positions() {
    let sub_item = Rect { left: 82, top: 75, right: 196, bottom: 97 };
    assert_eq!(Layout::beside(sub_item), Point { x: 193, y: 72 });
    let screen = Size { width: 1024, height: 768 };
    let corner = Anchor { at: Point { x: 100, y: 110 }, across: Across::Right, down: Down::Bottom };
    assert_eq!(place(corner, Size { width: 127, height: 59 }, screen), Ok(Point { x: 0, y: 51 }));
}

fn any_rows() -> impl Strategy<Value = Vec<Row>> {
    proptest::collection::vec(prop_oneof![Just(Row::Separator), (0i32..500, proptest::option::of(0i32..200)).prop_map(|(name, accelerator)| Row::Entry { name, accelerator })], 0..40)
}

proptest! {
    /// 項目は枠の中に上から隙間なく並び、どの項目の中の点もその項目を指す。
    #[test]
    fn rows_are_stacked_inside_the_border(rows in any_rows()) {
        let laid = layout(&rows, Gutter::Plain).unwrap();
        let mut top = 3;
        for (index, row) in laid.rows.iter().enumerate() {
            prop_assert_eq!(row.top, top);
            prop_assert!(row.left == 3 && row.right == laid.size.width.saturating_sub(3) && row.bottom > row.top);
            prop_assert_eq!(laid.row_at(Point { x: row.left, y: row.top }), Some(index));
            prop_assert_eq!(laid.row_at(Point { x: row.right.saturating_sub(1), y: row.bottom.saturating_sub(1) }), Some(index));
            top = row.bottom;
        }
        prop_assert_eq!(laid.size.height, top.saturating_add(3));
        prop_assert_eq!(laid.row_at(Point { x: 1, y: 1 }), None);
    }

    /// 置いたメニューは画面の中にある。
    #[test]
    fn a_placed_menu_is_inside_the_screen(x in -2000i32..3000, y in -2000i32..3000, width in 1i32..800, height in 1i32..800, right in any::<bool>(), bottom in any::<bool>()) {
        let screen = Size { width: 1024, height: 768 };
        let anchor = Anchor { at: Point { x, y }, across: if right { Across::Right } else { Across::Left }, down: if bottom { Down::Bottom } else { Down::Top } };
        if let Ok(at) = place(anchor, Size { width, height }, screen) {
            prop_assert!(at.x >= 0 && at.y >= 0 && at.x.saturating_add(width) <= screen.width && at.y.saturating_add(height) <= screen.height);
        }
    }

    /// 入れ子のメニューは、開いた項目の右上の角に、二つの枠が重なるように置く。
    #[test]
    fn a_nested_menu_overlaps_the_border(rows in any_rows(), x in -2000i32..2000, y in -2000i32..2000) {
        let laid = layout(&rows, Gutter::Plain).unwrap();
        for row in &laid.rows {
            let item = Rect { left: row.left.saturating_add(x), top: row.top.saturating_add(y), right: row.right.saturating_add(x), bottom: row.bottom.saturating_add(y) };
            let corner = Layout::beside(item);
            // 中の一番上の項目は、開いた項目と同じ高さに並び、左の端は親の項目の右の端に接する。
            prop_assert_eq!((corner.x.saturating_add(3), corner.y.saturating_add(3)), (item.right, item.top));
        }
    }
}
