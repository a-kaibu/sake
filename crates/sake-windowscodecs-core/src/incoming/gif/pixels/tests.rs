use proptest::prelude::*;

use super::super::super::Answer;
use super::super::super::fake::Fake;
use super::super::tests::{PALETTE, control, file, image};
use super::super::{Found, Walk};
use super::{Blocks, Start, Step};

/// 失敗させた呼び出しの返す HRESULT。
const INJECTED: u32 = 0x8004_1234;

/// 実機の記録の名前のファイル。
fn named(name: &str) -> Vec<u8> {
    let tall = |height| image(100, height, 0, &[]);
    match name {
        "one" => file((5, 4), &PALETTE, &[image(5, 4, 0, &[])]),
        "s60" => file((100, 60), &PALETTE, &[tall(60)]),
        "s200" => file((100, 200), &PALETTE, &[tall(200)]),
        "s600" => file((100, 600), &PALETTE, &[tall(600)]),
        "s600g" => file((100, 600), &PALETTE, &[control(), tall(600), control(), tall(30)]),
        "w100" => file((400, 100), &PALETTE, &[image(400, 100, 0, &[])]),
        other => {
            assert_eq!(other, "l300");
            let mut laced = tall(300);
            laced[9] |= 0x40;
            file((100, 300), &PALETTE, &[laced])
        }
    }
}

/// 流れを `fake` に読ませて、作成の呼び順をたどる。
fn created(fake: &mut Fake<'_>) -> Found {
    let (mut walk, mut ask) = Walk::new();
    loop {
        let answer = fake.answer(&ask);
        match walk.step(&answer) {
            super::super::Step::Ask(next) => ask = next,
            super::super::Step::Found(found) => return found,
            end @ (super::super::Step::Loaded(_) | super::super::Step::Failed(_) | super::super::Step::Ended | super::super::Step::Unmeasured) => panic!("{end:?}"),
        }
    }
}

/// 画素を読み終えるまで答える。
fn pulled(fake: &mut Fake<'_>, mut blocks: Blocks, mut step: Step) -> Step {
    for _ in 0..1000 {
        let Step::Ask(ask) = step else { return step };
        let answer = fake.answer(&ask);
        step = blocks.step(&answer);
    }
    panic!("終わらない");
}

/// 初めの写しは作成の窓から読み始め、二度目は画素の始まりへ移って読み直す。
#[test]
fn the_order_matches_windows() {
    let mut wrong = Vec::new();
    for line in include_str!("windows.txt").lines() {
        let [name, copy, expected]: [&str; 3] = line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let data = named(name);
        let mut fake = Fake::new(&data);
        let found = created(&mut fake);
        let start = found.data();
        let position = fake.position();
        fake.log.clear();
        let (blocks, step) = Blocks::new(Start { data: start, from: found.from, window: found.window.clone(), position });
        let first = pulled(&mut fake, blocks, step);
        if copy != "0" {
            fake.log.clear();
            let (blocks, step) = Blocks::new(Start { data: start, from: start, window: Vec::new(), position: fake.position() });
            assert_eq!(pulled(&mut fake, blocks, step), first, "{name}");
        }
        let trace = fake.trace();
        let Step::Done(gathered) = first else { panic!("{name} {first:?}") };
        let held = data.get(usize::try_from(start).unwrap()..).unwrap();
        assert!(held.starts_with(&gathered), "{name}");
        if trace != expected {
            wrong.push(format!("{name} {copy}\n  実機 {expected}\n  sake {trace}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 失敗した呼び出しと途中で切れた流れは止まる。
#[test]
fn failures_and_cut_files_stop() {
    let (mut blocks, step) = Blocks::new(Start { data: 0, from: 0, window: Vec::new(), position: 1 });
    assert!(matches!(step, Step::Ask(_)));
    assert_eq!(blocks.step(&Answer { result: INJECTED, value: 0, bytes: Vec::new() }), Step::Unmeasured);
    let data = [3, 1, 2];
    let mut fake = Fake::new(&data);
    let (blocks, step) = Blocks::new(Start { data: 0, from: 0, window: Vec::new(), position: 1 });
    assert_eq!(pulled(&mut fake, blocks, step), Step::Unmeasured);
}

proptest! {
    /// どんな小塊の並びでも、読み終えるか止まる。読み終えた中身は流れの始まりと同じ。
    #[test]
    fn any_stream_ends(data in proptest::collection::vec(any::<u8>(), 0..9000), held in 0_usize..100) {
        let held = held.min(data.len());
        let mut fake = Fake::new(&data);
        fake.answer(&super::super::super::Ask::Go { at: u64::try_from(held).unwrap() });
        let window = data.get(..held).unwrap().to_vec();
        let (blocks, step) = Blocks::new(Start { data: 0, from: 0, window, position: u64::try_from(held).unwrap() });
        match pulled(&mut fake, blocks, step) {
            Step::Done(gathered) => prop_assert!(data.starts_with(&gathered)),
            Step::Unmeasured => {}
            end @ Step::Ask(_) => prop_assert!(false, "{end:?}"),
        }
    }
}
