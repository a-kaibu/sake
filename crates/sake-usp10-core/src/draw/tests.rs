use super::{lines_of, Joint, joint};
use proptest::prelude::*;

/// 札のある部分は隣とつながり、札の無い部分と書体に無い数字は一つずつ。部分が無ければ空の並びが一つ。
#[test]
fn only_joined_neighbours_share_a_line() {
    let glyphs = [[1], [2], [3], [4], [5], [6], [7], [8]];
    let scripts = [2u16, 5, 14, 14, 1, 5, 0, 2];
    let parts = || scripts.iter().copied().zip(glyphs.iter().map(<[u16; 1]>::as_slice));
    let latin = [u32::from_be_bytes(*b"latn")];
    assert_eq!(lines_of(parts(), Some(&latin)), [vec![1, 2], vec![3], vec![4], vec![5, 6], vec![7], vec![8]]);
    assert_eq!(lines_of(parts(), None), [vec![1, 2, 3, 4, 5, 6, 7, 8]]);
    assert_eq!(lines_of([], Some(&latin)), [Vec::new()]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな部分の並びでも、分けた並びをつなぐとグリフは元の順のまま。札を見ないときは一つで、札の要る部分が札の無い書体で隣とつながることは無い。
    #[test]
    fn joined_lines_keep_every_glyph_in_order(parts in prop::collection::vec((0u16..24, prop::collection::vec(any::<u16>(), 1..4)), 0..8)) {
        let borrowed = || parts.iter().map(|(script, glyphs)| (*script, glyphs.as_slice()));
        let all: Vec<u16> = parts.iter().flat_map(|(_, glyphs)| glyphs.iter().copied()).collect();
        let bare = lines_of(borrowed(), Some(&[]));
        prop_assert_eq!(bare.concat(), all.clone());
        prop_assert_eq!(lines_of(borrowed(), None), vec![all]);
        let alone = parts.iter().filter(|(script, _)| joint(*script) != Joint::Always).count();
        prop_assert!(bare.len() >= alone.max(1));
    }
}
