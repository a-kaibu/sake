use proptest::prelude::*;

use super::super::super::fake::Fake;
use super::super::tests::{control, file, image};
use super::super::{Found, Step, Walk};
use super::{Animation, Copy, Rows};

/// 色が四つの全体のパレット。
const PALETTE: [u8; 12] = [0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255];

/// 流れを `fake` に読ませて、作成の呼び順をたどる。
fn created(fake: &mut Fake<'_>) -> Found {
    let (mut walk, mut ask) = Walk::new();
    loop {
        let answer = fake.answer(&ask);
        match walk.step(&answer) {
            Step::Ask(next) => ask = next,
            Step::Found(found) => return found,
            end @ (Step::Failed(_) | Step::Unmeasured) => panic!("{end:?}"),
        }
    }
}

/// 行 `rows` を写し終えるまで答えて、呼び順とファイルを返す。
fn copied(fake: &mut Fake<'_>, animation: &mut Animation, rows: (u32, u32), height: u32) -> (String, Option<Vec<u8>>) {
    fake.log.clear();
    let mut step = animation.copy(Rows { top: rows.0, bottom: rows.1 }, height);
    for _ in 0..1000 {
        match step {
            Copy::Ask(ask) => step = animation.answered(&fake.answer(&ask)),
            Copy::Ready(file) => return (fake.trace(), Some(file)),
            Copy::Unmeasured => return (fake.trace(), None),
        }
    }
    panic!("終わらない");
}

/// 実機の記録: 小さい絵は初めの写しで呼ばず、上へ戻る写しだけが読み直す。大きい絵の全体の写しは、二度目から読み直す。
#[test]
fn copies_follow_windows() {
    let small = file((5, 4), &PALETTE, &[image(5, 4, 0, &[])]);
    let mut fake = Fake::new(&small);
    let mut animation = Animation::new(created(&mut fake));
    for (rows, expected) in [((0, 1), ""), ((1, 2), ""), ((0, 4), "s0:36 r4096"), ((0, 1), "s0:36 r4096"), ((1, 2), "")] {
        assert_eq!(copied(&mut fake, &mut animation, rows, 4).0, expected, "{rows:?}");
    }
    let large = file((100, 60), &PALETTE, &[image(100, 60, 0, &[])]);
    let mut fake = Fake::new(&large);
    let mut animation = Animation::new(created(&mut fake));
    let (first, made) = copied(&mut fake, &mut animation, (0, 60), 60);
    assert_eq!(first, "r3877");
    assert_eq!(made.unwrap(), large);
    assert_eq!(copied(&mut fake, &mut animation, (0, 60), 60).0, "s0:36 r4096 r4096");
}

/// 読んだ小塊から作るファイルは、最初の絵だけを持つ。
#[test]
fn the_first_picture_makes_a_file() {
    let two = file((5, 4), &PALETTE, &[control(), image(5, 4, 0, &PALETTE), image(5, 4, 0, &[])]);
    let mut fake = Fake::new(&two);
    let mut animation = Animation::new(created(&mut fake));
    let made = copied(&mut fake, &mut animation, (0, 4), 4).1.unwrap();
    let first = file((5, 4), &PALETTE, &[control(), image(5, 4, 0, &PALETTE)]);
    assert_eq!(made, first);
}

/// 窓に収まらない絵の一部の写しは、呼び順を測っていない。
#[test]
fn partial_copies_of_a_large_picture_stop() {
    let large = file((100, 200), &PALETTE, &[image(100, 200, 0, &[])]);
    let mut fake = Fake::new(&large);
    let mut animation = Animation::new(created(&mut fake));
    assert_eq!(copied(&mut fake, &mut animation, (0, 1), 200).1, None);
    assert!(copied(&mut fake, &mut animation, (100, 200), 200).1.is_some());
    assert_eq!(copied(&mut fake, &mut animation, (0, 1), 200).1, None);
    assert_eq!(animation.answered(&crate::incoming::Answer::default()), Copy::Unmeasured);
}

proptest! {
    /// どの順にどの行を写しても、写せれば同じファイルができる。
    #[test]
    fn any_order_of_rows_gives_the_same_picture(rows in proptest::collection::vec((0_u32..60, 1_u32..61), 1..8)) {
        let data = file((100, 60), &PALETTE, &[image(100, 60, 0, &[])]);
        let mut fake = Fake::new(&data);
        let mut animation = Animation::new(created(&mut fake));
        for (top, height) in rows {
            let bottom = top.saturating_add(height).min(60);
            if let Some(made) = copied(&mut fake, &mut animation, (top, bottom), 60).1 {
                prop_assert_eq!(&made, &data);
            }
        }
    }
}
