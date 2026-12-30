use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Answer, Step};

use super::*;
use crate::made::{Kept, Maker, Resources};
use crate::tests::{put as place, words as stored};

/// 描画先 1 が装置 9 の模型。
struct OneTarget;

impl Resources for OneTarget {
    fn target_device(&self, at: u32) -> Option<u32> {
        (at == 1).then_some(9)
    }

    fn bitmap_device(&self, _at: u32) -> Option<u32> {
        None
    }

    fn device_factory(&self, _at: u32) -> Option<u32> {
        None
    }

    fn collection(&self, _at: u32) -> bool {
        false
    }

    fn target_dots(&self, at: u32) -> Option<[Real; 2]> {
        (at == 1).then_some([DPI; 2])
    }
}

fn maker(memory: &mut BTreeMap<u32, u8>) -> Maker<'_> {
    Maker { resources: &OneTarget, guest: Guest::sole(memory) }
}

/// 源 0x100 (表は 0x200)、出力先 0x400、源の画素 0x500 のメモリ。
fn memory() -> BTreeMap<u32, u8> {
    let mut memory: BTreeMap<u32, u8> = (0..0x800).map(|at| (at, 0)).collect();
    for object in [0x100, 0x110, 0x120] {
        place(&mut memory, object, &[0x200]);
    }
    let table: Vec<u32> = (0..12).map(|slot: u32| 0x1000_u32.wrapping_add(slot)).collect();
    place(&mut memory, 0x200, &table);
    memory
}

fn answered(value: u32, blocks: &[&[u32]]) -> Sourced {
    let blocks = blocks.iter().map(|words| words.iter().flat_map(|word| word.to_le_bytes()).collect()).collect();
    Sourced::Returned(Returned { value, blocks })
}

/// 呼んだ表の番号。
fn slot(step: &Step<Sourcing, Waiting>) -> u32 {
    let Step::Ask(Sourcing::Call(invoke), _) = step else { return u32::MAX };
    invoke.target.wrapping_sub(0x1000)
}

/// 頼みの続き。
fn next(step: Step<Sourcing, Waiting>) -> Waiting {
    let Step::Ask(_, next) = step else { panic!("{step:?}") };
    next
}

/// 形式の答えから大きさを聞くまで進め、`bitmap` を IWICBitmap の答えにする。
fn probed(memory: &mut BTreeMap<u32, u8>, bitmap: u32) -> Waiting {
    let start = CreateBitmapFromWicBitmap::start(maker(memory), (ComObject(1), ComObject(0x100), Va::new(0), Va::new(0x400))).unwrap();
    assert_eq!(slot(&start), 4);
    let guid: Vec<u32> = Source::PremultipliedBgra.guid().as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let mut step = CreateBitmapFromWicBitmap::resume(maker(memory), next(start), answered(0, &[&guid])).unwrap();
    let mut slots = Vec::new();
    loop {
        slots.push(slot(&step));
        let waiting = next(step);
        if matches!(waiting, Waiting::Sized { .. }) {
            assert_eq!(slots, [1, 1, 0, 0, 2, 2, 0, 0, 3]);
            return waiting;
        }
        let answer = if matches!(waiting, Waiting::Probed { at: 6, .. }) { bitmap } else { 0 };
        let status = if answer == 0 { 0x8000_4002 } else { 0 };
        step = CreateBitmapFromWicBitmap::resume(maker(memory), waiting, answered(status, &[&[0; 4], &[answer]])).unwrap();
    }
}

/// 幅 2 高さ 1 と答えた後の頼み。
fn measured(memory: &mut BTreeMap<u32, u8>, bitmap: u32) -> Step<Sourcing, Waiting> {
    let sized = probed(memory, bitmap);
    CreateBitmapFromWicBitmap::resume(maker(memory), sized, answered(0, &[&[2], &[1]])).unwrap()
}

/// 作ったビットマップの番地を書いて終わる。
fn kept(memory: &mut BTreeMap<u32, u8>, waiting: Waiting, then: Sourced) -> Vec<u32> {
    let step = CreateBitmapFromWicBitmap::resume(maker(memory), waiting, then).unwrap();
    let Step::Ask(Sourcing::Keep(keeping), waiting) = step else { panic!("{step:?}") };
    assert_eq!(keeping.device, 9);
    assert!(matches!(keeping.kept, Kept::Pixels { options: None, .. }));
    let done = CreateBitmapFromWicBitmap::resume(maker(memory), waiting, Sourced::Kept(0x77)).unwrap();
    assert_eq!(done, Step::Done(Answer::new(0)));
    stored(memory, 0x400, 1)
}

#[test]
fn a_locked_source_becomes_a_bitmap() {
    let mut memory = memory();
    let lock = measured(&mut memory, 0x110);
    assert_eq!(slot(&lock), 8);
    let data = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(lock), answered(0, &[&[0; 4], &[0x120]])).unwrap();
    assert_eq!(slot(&data), 5);
    let stride = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(data), answered(0, &[&[8], &[0x500]])).unwrap();
    assert_eq!(slot(&stride), 4);
    let release = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(stride), answered(0, &[&[8]])).unwrap();
    assert_eq!(slot(&release), 2);
    let unlock = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(release), answered(0, &[])).unwrap();
    assert_eq!(slot(&unlock), 2);
    assert_eq!(kept(&mut memory, next(unlock), answered(0, &[])), [0x77]);
}

#[test]
fn a_copied_source_frees_its_block() {
    let mut memory = memory();
    let asked = measured(&mut memory, 0);
    let Step::Ask(Sourcing::Allocate(8), allocating) = asked else { panic!("{asked:?}") };
    let copy = CreateBitmapFromWicBitmap::resume(maker(&mut memory), allocating, Sourced::Block(Some(0x600))).unwrap();
    assert_eq!(slot(&copy), 7);
    let Step::Ask(Sourcing::Call(invoke), copying) = copy else { panic!("no call") };
    assert_eq!(invoke.args.last(), Some(&Argument::Value(0x600)));
    let free = CreateBitmapFromWicBitmap::resume(maker(&mut memory), copying, answered(0, &[])).unwrap();
    let Step::Ask(Sourcing::Free(0x600), freed) = free else { panic!("{free:?}") };
    assert_eq!(kept(&mut memory, freed, Sourced::Freed), [0x77]);
}

#[test]
fn context_options_are_checked_first() {
    let mut memory = memory();
    place(&mut memory, 0x300, &[0, 0, 0, 0, 2, 0]);
    let args = (ComObject(1), ComObject(0x100), Va::new(0x300), Va::new(0x400));
    place(&mut memory, 0x400, &[5]);
    assert_eq!(CreateContextBitmapFromWicBitmap::start(maker(&mut memory), args).unwrap(), Step::Done(Answer::new(0x8007_0057)));
    assert_eq!(stored(&mut memory, 0x400, 1), [0]);
    place(&mut memory, 0x300, &[0, 0, 0, 0, 1, 0]);
    let start = CreateContextBitmapFromWicBitmap::start(maker(&mut memory), args).unwrap();
    assert_eq!(slot(&start), 4);
    let failed = CreateContextBitmapFromWicBitmap::resume(maker(&mut memory), next(start), answered(0x8000_4005, &[])).unwrap();
    assert_eq!(failed, Step::Done(Answer::new(0x8000_4005)));
}

proptest! {
    #[test]
    fn a_failed_copy_is_answered_and_the_block_freed(code in 0x8000_0000_u32..) {
        let mut memory = memory();
        let asked = measured(&mut memory, 0);
        let copy = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(asked), Sourced::Block(Some(0x600))).unwrap();
        let free = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(copy), answered(code, &[])).unwrap();
        let done = CreateBitmapFromWicBitmap::resume(maker(&mut memory), next(free), Sourced::Freed).unwrap();
        prop_assert_eq!(done, Step::Done(Answer::new(code)));
    }
}
