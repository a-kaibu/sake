use proptest::prelude::*;

use super::{Kerns, Piece, kerning_runs};

fn piece() -> impl Strategy<Value = Piece> {
    prop_oneof![Just(Piece::Break), Just(Piece::Tab), Just(Piece::Mark), any::<u16>().prop_map(Piece::Letter)]
}

proptest! {
    /// 詰めの単位は全ての文字を順に保ち、行の終わりとタブの数より一つ多い。
    #[test]
    fn kerning_runs_keep_every_letter(text in proptest::collection::vec(piece(), 0..24)) {
        let runs = kerning_runs(text.iter().copied());
        let letters: Vec<u16> = text.iter().filter_map(|piece| match piece { Piece::Letter(letter) => Some(*letter), Piece::Break | Piece::Tab | Piece::Mark => None }).collect();
        let cuts = text.iter().filter(|piece| matches!(piece, Piece::Break | Piece::Tab)).count();
        prop_assert_eq!(runs.concat(), letters);
        prop_assert_eq!(runs.len(), cuts.saturating_add(1));
    }

    /// 字ごとに足した幅の和は、幅の和に詰め幅の全部を足したもの。尽きた後は幅を変えない。
    #[test]
    fn kerns_widen_in_order(added in proptest::collection::vec(-9i32..9, 0..12), width in 0i32..100) {
        let mut kerns = Kerns::new(added.clone());
        prop_assert_eq!(kerns.clone().total(width), added.iter().fold(width, |sum, &add| sum.saturating_add(add)));
        for &add in &added {
            prop_assert_eq!(kerns.widened(width), width.saturating_add(add));
        }
        prop_assert_eq!(kerns.widened(width), width);
        prop_assert_eq!(kerns.take(), 0);
    }
}
