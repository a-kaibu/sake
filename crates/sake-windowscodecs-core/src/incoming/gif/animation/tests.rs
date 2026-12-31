use proptest::prelude::*;

use super::super::super::fake::Fake;
use super::super::tests::{created, PALETTE, application, comment, control, file, image};
use super::{Animation, Rows, Step, Target};
use crate::incoming::gif::Held;

/// 呼び出しに答え終えるまで進めて、呼び順と結果を返す。
fn answered(fake: &mut Fake<'_>, animation: &mut Animation, mut step: Step) -> (String, Step) {
    for _ in 0..1000 {
        let Step::Ask(ask) = step else { return (fake.trace(), step) };
        step = animation.answered(&fake.answer(&ask));
    }
    panic!("終わらない");
}

/// 実機の記録の名前のファイルと、絵の大きさ。
fn named(name: &str) -> (Vec<u8>, Vec<(u32, u32)>) {
    let big = || image(100, 60, 0, &[]);
    match name {
        "one" => (file((5, 4), &PALETTE, &[image(5, 4, 0, &[])]), vec![(5, 4)]),
        "two" => (file((5, 4), &PALETTE, &[application(), control(), image(5, 4, 0, &[]), control(), image(3, 2, 1, &[])]), vec![(5, 4), (3, 2)]),
        "two100" => (file((100, 60), &PALETTE, &[big(), control(), big()]), vec![(100, 60), (100, 60)]),
        "two200" => (file((100, 200), &PALETTE, &[control(), image(100, 200, 0, &[]), image(100, 200, 0, &PALETTE)]), vec![(100, 200), (100, 200)]),
        "three" => (file((100, 60), &PALETTE, &[big(), image(100, 30, 0, &[]), comment(), image(10, 10, 0, &[])]), vec![(100, 60), (100, 30), (10, 10)]),
        other => panic!("{other}"),
    }
}

/// 実機の記録: 数え方、絵の選び方、写しを、どの順でしても流れの呼び順が合う。
#[test]
fn the_order_matches_windows() {
    let mut wrong = Vec::new();
    for line in include_str!("windows.txt").lines() {
        let (title, ops) = line.split_once('\t').unwrap();
        let (data, sizes) = named(title.split(' ').next().unwrap());
        let mut fake = Fake::new(&data);
        let mut animation = Animation::new(created(&mut fake));
        for (at, op) in ops.split('\t').enumerate() {
            let [kind, index, expected]: [&str; 3] = op.splitn(3, ':').collect::<Vec<_>>().try_into().unwrap();
            let index: u32 = index.parse().unwrap();
            fake.log.clear();
            let step = match kind {
                "c" => animation.count(),
                "g" | "m" => animation.seek(index),
                _ => {
                    let height = sizes[usize::try_from(index).unwrap()].1;
                    animation.copy(Target { index, height }, Rows { top: 0, bottom: height })
                }
            };
            let (trace, end) = answered(&mut fake, &mut animation, step);
            let right = match (&end, kind) {
                (Step::Known, "c") => animation.frames() == index,
                (Step::Known, "g") | (Step::Missing, "m") | (Step::Ready(_), "p") => true,
                (Step::Ask(_) | Step::Known | Step::Missing | Step::Short | Step::Ready(_) | Step::Blank | Step::Unmeasured, _) => false,
            };
            if trace != expected || !right {
                wrong.push(format!("{title} {at} {kind}{index} {end:.40?}\n  実機 {expected}\n  sake {trace}"));
                break;
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 読んだ小塊から作るファイルは、写す絵だけを持つ。画素の無いファイルは知っている絵を全部持つ。
#[test]
fn the_first_picture_makes_a_file() {
    let two = file((5, 4), &PALETTE, &[control(), image(5, 4, 0, &PALETTE), image(5, 4, 0, &[])]);
    let mut fake = Fake::new(&two);
    let mut animation = Animation::new(created(&mut fake));
    let step = animation.copy(Target { index: 0, height: 4 }, Rows { top: 0, bottom: 4 });
    let (_, Step::Ready(made)) = answered(&mut fake, &mut animation, step) else { panic!("写せない") };
    assert_eq!(made, file((5, 4), &PALETTE, &[control(), image(5, 4, 0, &PALETTE)]));
    let step = animation.count();
    assert_eq!(answered(&mut fake, &mut animation, step).1, Step::Known);
    assert_eq!(animation.frames(), 2);
    assert!(animation.outline().starts_with(&two[..13]));
    assert!(animation.outline().len() < two.len());
}

/// 窓に収まらない絵の一部の写しは、呼び順を測っていない。
#[test]
fn partial_copies_of_a_large_picture_stop() {
    let large = file((100, 200), &PALETTE, &[image(100, 200, 0, &[])]);
    let mut fake = Fake::new(&large);
    let mut animation = Animation::new(created(&mut fake));
    assert_eq!(animation.copy(Target { index: 0, height: 200 }, Rows { top: 0, bottom: 1 }), Step::Unmeasured);
    let step = animation.copy(Target { index: 0, height: 200 }, Rows { top: 100, bottom: 200 });
    assert!(matches!(answered(&mut fake, &mut animation, step).1, Step::Ready(_)));
    assert_eq!(animation.copy(Target { index: 0, height: 200 }, Rows { top: 0, bottom: 1 }), Step::Unmeasured);
    assert_eq!(animation.answered(&crate::incoming::Answer::default()), Step::Unmeasured);
    // 一つの窓に収まらないかもしれない絵の読みの失敗も測っていない。
    let Step::Ask(_) = animation.copy(Target { index: 0, height: 200 }, Rows { top: 0, bottom: 200 }) else { panic!("読まない") };
    assert!(matches!(animation.answered(&crate::incoming::Answer::default()), Step::Ask(_)));
    assert_eq!(animation.answered(&crate::incoming::Answer { result: 0x8004_1234, ..crate::incoming::Answer::default() }), Step::Unmeasured);
}

/// 画素の読みの失敗は 0 の行になり、下へ進む写しは読まず、上の行の写しは読み直す (guest/wicstgiff.golden)。
#[test]
fn a_failed_pixel_read_leaves_zeros() {
    let failed = crate::incoming::Answer { result: 0x8004_1234, ..crate::incoming::Answer::default() };
    let two = file((5, 4), &PALETTE, &[comment(), image(5, 4, 0, &[])]);
    let mut fake = Fake::new(&two);
    let mut animation = Animation::new(created(&mut fake));
    let all = Target { index: 0, height: 4 };
    let top = Rows { top: 0, bottom: 1 };
    let step = animation.copy(all, Rows { top: 0, bottom: 4 });
    assert!(matches!(answered(&mut fake, &mut animation, step).1, Step::Ready(_)));
    // 上の行へ戻る写しは、画素の始まりへ移ってから読む。
    let Step::Ask(go) = animation.copy(all, top) else { panic!("読み直さない") };
    assert!(matches!(animation.answered(&fake.answer(&go)), Step::Ask(_)));
    assert_eq!(animation.answered(&failed), Step::Blank);
    assert_eq!(animation.copy(all, Rows { top: 3, bottom: 4 }), Step::Blank);
    assert_eq!(animation.count(), Step::Unmeasured);
    assert!(matches!(animation.copy(all, top), Step::Ask(crate::incoming::Ask::Read { .. })));
}

proptest! {
    /// どの順に数えて選んで写しても、写せれば同じ絵のファイルができる。
    #[test]
    fn any_order_gives_the_same_pictures(ops in proptest::collection::vec((0_u32..5, 0_u32..3), 1..12)) {
        let (data, sizes) = named("three");
        let mut fake = Fake::new(&data);
        let mut animation = Animation::new(created(&mut fake));
        let mut made: [Option<Vec<u8>>; 3] = [None, None, None];
        for (kind, index) in ops {
            let step = match kind {
                0 => animation.count(),
                1 => animation.seek(index),
                _ if index < animation.frames() => {
                    let height = sizes[usize::try_from(index).unwrap()].1;
                    animation.copy(Target { index, height }, Rows { top: 0, bottom: height })
                }
                _ => continue,
            };
            let (_, end) = answered(&mut fake, &mut animation, step);
            if let Step::Ready(file) = end {
                let slot = &mut made[usize::try_from(index).unwrap()];
                if let Some(before) = slot {
                    prop_assert_eq!(before, &file);
                }
                *slot = Some(file);
            }
            prop_assert!(animation.frames() <= 3);
        }
    }

    /// 窓の続きから読めるのは、使い終えた所より後で、窓の中か終わりの位置だけ。
    #[test]
    fn the_window_reaches_only_unread_bytes(from in 0_u64..100, len in 0_usize..100, used in 0_u64..300, at in 0_u64..300) {
        let held = Held { from, window: vec![0; len], position: 0, used };
        let end = from.saturating_add(u64::try_from(len).unwrap());
        prop_assert_eq!(held.reaches(at), used <= at && from <= at && at <= end);
    }

    /// 画素の無いファイルは、読める GIF で、知っている数の絵を持つ。
    #[test]
    fn the_outline_holds_every_known_picture(walked in 0_u32..3) {
        let (data, _) = named("three");
        let mut fake = Fake::new(&data);
        let mut animation = Animation::new(created(&mut fake));
        let step = animation.seek(walked);
        answered(&mut fake, &mut animation, step);
        let outline = animation.outline();
        let mut again = Fake::new(&outline);
        let mut read = Animation::new(created(&mut again));
        let step = read.count();
        answered(&mut again, &mut read, step);
        prop_assert_eq!(read.frames(), animation.frames());
    }
}
