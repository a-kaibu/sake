//! 並びの区切りとタブの位置の証明 (docs/proofs.tsv)。

use super::{Piece, piece, tab_stop};

/// 行の終わりは CR と LF だけ、二文字を取るのは違う二つの行の終わりか、印を読むときの `&&` だけ。
#[kani::proof]
#[kani::unwind(1)]
fn user_draw_text_piece() {
    let (first, second, marks): (u16, Option<u16>, bool) = kani::any();
    let (found, taken) = piece(first, second, marks);
    let ends = |unit: u16| unit == 13 || unit == 10;
    assert_eq!(found == Piece::Break, ends(first));
    assert_eq!(found == Piece::Tab, first == 9);
    assert_eq!(found == Piece::Mark, marks && first == 38 && second != Some(38));
    let pair = ends(first) && second.is_some_and(|second| ends(second) && second != first) || marks && first == 38 && second == Some(38);
    assert_eq!(taken, if pair { 2 } else { 1 });
    if let Piece::Letter(letter) = found {
        assert_eq!(letter, first);
    }
    kani::cover!(pair && marks);
    kani::cover!(found == Piece::Mark);
}

/// タブの行き先は今より右の一番近い倍数 (測った書体の幅の 40・48・56)。
#[kani::proof]
#[kani::unwind(4)]
fn user_draw_text_tab() {
    let at: i32 = kani::any();
    for step in [40, 48, 56] {
        match tab_stop(at, step) {
            Some(next) => {
                assert!(at >= 0 && next > at && next % step == 0);
                assert!(next - at <= step);
            }
            None => assert!(at < 0 || at > i32::MAX - step),
        }
    }
    kani::cover!(tab_stop(at, 40).is_some());
    assert!(tab_stop(at, 0).is_none());
}
