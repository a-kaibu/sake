//! スタックに入れる文字列と番地の合計を、実際に並べたバイト数と照らす。

use proptest::prelude::*;
use super::{Contents, fits, initial};

#[test]
fn the_limit_includes_the_aligned_path_and_each_pointer() {
    let long = vec![b'a'; 1 << 20];
    // executable_path= と道の終端を合わせて 24 バイト。空の引数に 9 バイト、環境の番地と末尾の 0 にも 9 バイト。
    let contents = Contents { path: b"1234567", arguments: &[b""], environment: &[&long[..0x10_0000 - 42]] };
    assert!(initial(1 << 40, None, contents).is_some());
    assert!(initial(1 << 40, None, Contents { path: b"12345678", ..contents }).is_none());
    assert!(initial(1 << 40, None, Contents { arguments: &[b"", b""], ..contents }).is_none());
    // 同じ文字列を渡すと、渡す側の場所を増やさずに上限を超える。
    assert!(initial(1 << 40, None, Contents { environment: &[&long, &long], ..contents }).is_none());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_limit_counts_the_strings_and_their_slots(
        path in 0..32_usize, count in 0..2048_usize, len in 0..2048_usize,
    ) {
        let path = vec![b'a'; path];
        let word = vec![b'b'; len];
        let arguments = vec![word.as_slice(); count];
        let mut start = b"executable_path=".to_vec();
        start.extend_from_slice(&path);
        start.push(0);
        while !start.len().is_multiple_of(8) {
            start.push(0);
        }
        let size = count.saturating_mul(len.saturating_add(9)).saturating_add(start.len());
        let contents = Contents { path: &path, arguments: &arguments, environment: &[] };
        prop_assert_eq!(fits(contents).is_some(), size <= 1 << 20);
    }
}
