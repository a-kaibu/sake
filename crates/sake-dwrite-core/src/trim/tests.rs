//! 切り詰めの試験。字の幅は 8、切る単位と区切りは guest/dwtrim.golden で測った規則のとおり。

use super::{CutAt, Kept, Trim, Unit, cut, inked};
use crate::wrap::{Cluster, Role};
use proptest::prelude::*;

fn unit(point: char) -> Unit {
    let role = match point {
        ' ' => Role::Space,
        '\t' => Role::Tab,
        '\n' => Role::Newline,
        _ => Role::Plain,
    };
    Unit { cluster: Cluster { width: 8.0, length: 1, role, wraps: point == ' ', forced: false }, point: u32::from(point) }
}

fn units(text: &str) -> Vec<Unit> {
    text.chars().map(unit).collect()
}

fn trim(grain: CutAt, delimiter: u32, count: u32) -> Trim {
    Trim { grain, delimiter, count }
}

#[test]
fn trailing_white_is_not_inked_but_a_tab_is() {
    let count = |text: &str| inked(units(text).iter().map(|unit| &unit.cluster));
    assert_eq!([count("ab  "), count("a\t "), count("  "), count("a b\n")], [2, 2, 0, 3]);
}

#[test]
fn lines_are_cut_as_measured() {
    let line = units("ab cd/ef");
    let kept = |head, tail| Kept { head, tail };
    let none = trim(CutAt::Character, 0, 0);
    // 文字ごと: 幅に入る最も広い初め。切り口の空白は数えない。
    assert_eq!(cut(&line, 28.0, none), (kept(2, 8), 16.0));
    assert_eq!(cut(&line, 32.0, none), (kept(4, 8), 32.0));
    // 単語ごと: 折り返せる所 (空白の後ろ) まで。
    assert_eq!(cut(&line, 40.0, trim(CutAt::Word, 0, 0)), (kept(2, 8), 16.0));
    // 何も入らなければ初めの一つ。全て入っても最後の一つは切る。
    assert_eq!(cut(&line, 4.0, none), (kept(1, 8), 8.0));
    assert_eq!(cut(&line, 100.0, none), (kept(7, 8), 56.0));
    // 区切りの後ろ ("/ef" は 24) が入れば、残りに初めの部分を入れる。
    let slash = |count| trim(CutAt::Character, u32::from('/'), count);
    assert_eq!(cut(&line, 48.0, slash(1)), (kept(2, 5), 40.0));
    assert_eq!(cut(&line, 24.0, slash(1)), (kept(0, 5), 24.0));
    // 区切りが足りなければ最も遠い区切り。
    assert_eq!(cut(&line, 48.0, slash(9)), cut(&line, 48.0, slash(1)));
    // 区切りの後ろが入らなければ、幅に入る終わり。
    assert_eq!(cut(&line, 16.0, slash(1)), (kept(0, 6), 16.0));
    assert_eq!(cut(&line, 4.0, slash(1)), (kept(0, 7), 8.0));
}

fn text() -> impl Strategy<Value = Vec<Unit>> {
    prop::collection::vec(prop::sample::select(vec!['a', 'b', ' ', '/', '\t']).prop_map(unit), 1..24)
}

fn how() -> impl Strategy<Value = Trim> {
    (prop::sample::select(vec![CutAt::Character, CutAt::Word]), prop::sample::select(vec![0, u32::from('/')]), 0..4_u32).prop_map(|(grain, delimiter, count)| Trim { grain, delimiter, count })
}

proptest! {
    #[test]
    fn a_cut_keeps_a_prefix_and_a_suffix_within_the_width(line in text(), side in 0..200_u16, how in how()) {
        let side = f32::from(side);
        let (kept, width) = cut(&line, side, how);
        prop_assert!(kept.head <= kept.tail && kept.tail <= line.len());
        // 幅を超えるのは、一つだけ残すときに限る。
        prop_assert!(width <= side || kept.head.saturating_add(line.len().saturating_sub(kept.tail)) == 1);
        prop_assert!(width >= 0.0);
        // 残したまとまりの幅の和より広くはならない。
        let whole: f32 = line.iter().take(kept.head).chain(line.iter().skip(kept.tail)).map(|unit| unit.cluster.width).sum();
        prop_assert!(width <= whole);
    }

    #[test]
    fn a_wider_box_never_keeps_a_narrower_head(line in text(), side in 0..200_u16, more in 0..40_u16, grain in prop::sample::select(vec![CutAt::Character, CutAt::Word])) {
        let how = Trim { grain, delimiter: 0, count: 0 };
        let narrow = cut(&line, f32::from(side), how);
        let wide = cut(&line, f32::from(side.saturating_add(more)), how);
        // 初めの一つを残すしかない幅の答えを除く。
        prop_assert!(narrow.1 > f32::from(side) || wide.0.head >= narrow.0.head || narrow.0.head == 1);
    }
}
