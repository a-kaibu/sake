use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::step::Answer;

use super::*;
use crate::paints::tests::{BRUSH, TARGET, WRITER, World, painter, world};
use crate::tests::put;

/// 面 0x200 (表 0x300) と、並び 0x400 (グリフ一つ、番号は 0x500)。
fn memory(memory: &mut BTreeMap<u32, u8>) {
    memory.extend((0x200..0x600).map(|at| (at, 0)));
    put(memory, 0x200, &[0x300]);
    put(memory, 0x300, &(0..8).map(|slot: u32| 0x1000_u32.wrapping_add(slot)).collect::<Vec<_>>());
    put(memory, 0x400, &[0x200, 0x4180_0000, 1, 0x500, 0, 0, 0, 0]);
    put(memory, 0x500, &[7]);
}

fn returned(value: u32, blocks: &[&[u32]]) -> Returned {
    let blocks = blocks.iter().map(|words| words.iter().flat_map(|word| word.to_le_bytes()).collect()).collect();
    Returned { value, blocks }
}

fn slot(step: &Step<Glyphing, Waiting>) -> u32 {
    let Step::Ask(Glyphing::Call(invoke), _) = step else { return u32::MAX };
    invoke.target.wrapping_sub(0x1000)
}

fn waiting(step: Step<Glyphing, Waiting>) -> Waiting {
    let Step::Ask(_, next) = step else { panic!("{step:?}") };
    next
}

/// 頼んだ呼び出しの戻りを `value` と `blocks` にして、次の一手を出す。
fn answer(world: &mut World, space: &mut BTreeMap<u32, u8>, step: Step<Glyphing, Waiting>, (value, blocks): (u32, &[&[u32]])) -> Step<Glyphing, Waiting> {
    DrawGlyphRun::resume(painter(world, space), waiting(step), returned(value, blocks)).unwrap()
}

#[test]
fn a_run_is_read_and_drawn() {
    let (mut world, mut space) = world(true);
    memory(&mut space);
    let args = (TARGET, Real::ZERO, Real::ZERO, Va::new(0x400), BRUSH, EnumNumber(0));
    let mut step = DrawGlyphRun::start(painter(&mut world, &mut space), args).unwrap();
    // 模した形、ファイル、鍵、読む物、手元のファイルを読む物、道筋、返す三つ、面の番号の順。
    let returns: [(u32, &[&[u32]]); 9] = [
        (0, &[]),
        (0, &[&[1], &[0x200]]),
        (0, &[&[9], &[2]]),
        (0, &[&[0x200]]),
        (0, &[&[0], &[0x200]]),
        (0, &[&[0x0061_005C, 0]]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
    ];
    let mut slots = vec![slot(&step)];
    for found in returns {
        step = answer(&mut world, &mut space, step, found);
        slots.push(slot(&step));
    }
    assert_eq!(slots, [6, 4, 3, 4, 0, 5, 2, 2, 2, 5]);
    let drawn = answer(&mut world, &mut space, step, (3, &[]));
    let Step::Ask(Glyphing::Draw { ref run, ref name, index }, _) = drawn else { panic!("no draw") };
    assert_eq!((run.glyphs.as_slice(), name.as_slice(), index), ([7].as_slice(), [u16::from(b'a')].as_slice(), 3));
    let done = answer(&mut world, &mut space, drawn, (0, &[]));
    assert_eq!(done, Step::Done(Answer::new(0)));
}

#[test]
fn a_renderer_needs_no_effect() {
    let (mut world, mut space) = world(true);
    memory(&mut space);
    let args = |effect| (WRITER, Va::new(0), Real::ZERO, Real::ZERO, EnumNumber(0), Va::new(0x400), Va::new(0), ComObject(effect));
    assert_eq!(slot(&RendererGlyphRun::start(painter(&mut world, &mut space), args(0)).unwrap()), 6);
    assert!(RendererGlyphRun::start(painter(&mut world, &mut space), args(1)).is_err());
}

proptest! {
    #[test]
    fn an_empty_or_unstarted_run_asks_nothing(begun in any::<bool>(), count in 0_u32..2) {
        let (mut world, mut space) = world(begun);
        memory(&mut space);
        put(&mut space, 0x408, &[count]);
        let args = (TARGET, Real::ZERO, Real::ZERO, Va::new(0x400), BRUSH, EnumNumber(0));
        let step = DrawGlyphRun::start(painter(&mut world, &mut space), args).unwrap();
        prop_assert_eq!(matches!(step, Step::Done(_)), !begun || count == 0);
    }
}
