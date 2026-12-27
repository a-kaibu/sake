use super::{Asked, Dots, Letter, Repeated, Role, Tabs, Trimming, arrange};
use crate::text::kinds::Kind;

/// 三字の文章の、役・種類の代わり・幅・上限・削り方・旗の全ての組で、割り付けが終わり、行の数は字の数を超えず、入った字の数は文章を超えないこと。
/// 高さで切らず削らない並べ方では、全ての字がどれかの行に入り、折り返した行の幅は、一字の行の他は上限を超えないこと。
#[test]
fn every_short_text_is_laid_out() {
    let roles = [Role::Ink(Kind::Letter), Role::Ink(Kind::Ideograph), Role::Ink(Kind::Closing), Role::Ink(Kind::Glue), Role::Ink(Kind::Dash), Role::Space, Role::Held, Role::Feed, Role::Hidden, Role::Tab, Role::Mark];
    let trimmings = [Trimming::None, Trimming::Character, Trimming::Word, Trimming::EllipsisCharacter, Trimming::EllipsisWord, Trimming::EllipsisPath];
    let mut settled = 0_u32;
    for index in 0..roles.len().pow(3) {
        let role = |place: u32| roles[index / roles.len().pow(place) % roles.len()];
        let letters = [(0, 2), (1, 3), (2, 2)].map(|(place, width)| {
            let role = role(place);
            let advance = if matches!(role, Role::Ink(_) | Role::Space | Role::Held) { width } else { 0 };
            Letter { role, advance, untracked: advance, separator: false }
        });
        for case in 0..trimmings.len() * 9 * 3 * 4 {
            let (trimming, rest) = (trimmings[case % 6], case / 6);
            let limit = [None, Some(0), Some(1), Some(2), Some(3), Some(4), Some(5), Some(6), Some(9)][rest % 9];
            let rows = [None, Some(1), Some(2)][rest / 9 % 3];
            let (wraps, trailing) = (rest / 27 % 2 == 0, rest / 54 == 0);
            let asked = Asked { limit, wraps, rows, trimming, trailing, newline: 1, dots: Dots { pieces: 1, plain: 1, tracked: 1 }, tabs: Tabs::default() };
            let Ok((fit, shown)) = arrange(&letters, &asked) else { continue };
            settled += 1;
            assert!(fit.lines <= 3 && fit.letters <= 3 && fit.width >= 0, "{letters:?} {asked:?} {fit:?}");
            assert_eq!(shown.len(), fit.lines, "{letters:?} {asked:?} {shown:?}");
            assert_eq!(shown.iter().map(|line| line.end - line.start).sum::<usize>(), fit.letters, "{letters:?} {asked:?} {shown:?}");
            assert_eq!(shown.iter().map(|line| line.width).max().unwrap_or(0), fit.width, "{letters:?} {asked:?} {shown:?}");
            assert!(shown.is_sorted_by(|above, below| above.end <= below.start), "{letters:?} {asked:?} {shown:?}");
            if trimming == Trimming::None && rows.is_none() {
                assert_eq!(fit.letters, 3, "{letters:?} {asked:?} {fit:?}");
                let widest = letters.iter().map(|letter| letter.advance).max().unwrap();
                let held = letters.iter().any(|letter| letter.role == Role::Held);
                let within = limit.is_none_or(|limit| fit.width <= limit.max(widest));
                assert!(!wraps || trailing || held || within, "{letters:?} {asked:?} {fit:?}");
            }
        }
    }
    assert!(settled > 500_000, "{settled}");
}

proptest::proptest! {
    #[test]
    fn repeated_letters_add_their_widths(width in 0_i64..100_000, count in 0_i64..16) {
        let summed: i64 = (0..count).map(|_| width).sum::<i64>();
        proptest::prop_assert_eq!(Repeated { width, count }.total(), summed);
    }
}
