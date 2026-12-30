use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_vector::real::Real;

use super::*;
use crate::canvases::Place;
use crate::surface::PREMULTIPLIED;
use sake_vector::form::Format;
use crate::tests::{put, words};

const TARGET: ComObject = ComObject(1);
const BLOCK: ComObject = ComObject(2);

struct World {
    target: Target,
    state: [u32; 12],
    params: u32,
}

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == TARGET.0).then_some(&mut self.target)
    }
}

impl Keeps for World {
    fn block(&mut self, at: u32) -> Option<(&mut [u32; 12], &mut u32)> {
        (at == BLOCK.0).then_some((&mut self.state, &mut self.params))
    }
}

/// 設定 `object` の表は `object + 0x10`、AddRef は `object + 1`、Release は `object + 2`。
fn world(objects: &[u32]) -> (World, BTreeMap<u32, u8>) {
    let format = Format { code: 87, alpha: PREMULTIPLIED };
    let target = Target::new(1, Place::Bitmap(2), ([8, 8], format), [Real::from_int(96); 2]);
    let mut memory: BTreeMap<u32, u8> = (0x100..0x140).chain(0x1000..0x1020).chain(0x2000..0x2020).map(|at| (at, 0)).collect();
    for &object in objects {
        put(&mut memory, object, &[object.wrapping_add(0x10)]);
        put(&mut memory, object.wrapping_add(0x14), &[object.wrapping_add(1), object.wrapping_add(2)]);
    }
    (World { target, state: [0; 12], params: 0 }, memory)
}

/// 操作を終わりまで進めて、呼んだ方法の番地を順に返す。
fn run<P>(world: &mut World, memory: &mut BTreeMap<u32, u8>, args: P::Args) -> Result<Vec<u32>, Halt>
where
    P: for<'a> Operation<Ask = Invoke, State<'a> = Handing<'a>>,
{
    let mut called = Vec::new();
    let mut step = P::start(Handing { keeps: world, guest: Guest::sole(memory) }, args)?;
    loop {
        let Step::Ask(invoke, next) = step else { return Ok(called) };
        called.push(invoke.target);
        step = P::resume(Handing { keeps: world, guest: Guest::sole(memory) }, next, Returned { value: 0, blocks: Vec::new() })?;
    }
}

#[test]
fn settings_are_exchanged() {
    let (mut world, mut memory) = world(&[0x1000, 0x2000]);
    let first = run::<SetTextRenderingParams>(&mut world, &mut memory, (TARGET, Va::new(0x1000)));
    assert_eq!(first, Ok(vec![0x1001, 0x1001]));
    let second = run::<SetTextRenderingParams>(&mut world, &mut memory, (TARGET, Va::new(0x2000)));
    assert_eq!(second, Ok(vec![0x2001, 0x2001, 0x1002, 0x1002]));
    let block = run::<SetBlockParams>(&mut world, &mut memory, (BLOCK, Va::new(0x1000)));
    assert_eq!(block, Ok(vec![0x1001]));
    let cleared = run::<SetBlockParams>(&mut world, &mut memory, (BLOCK, Va::new(0)));
    assert_eq!(cleared, Ok(vec![0x1002]));
    assert!(run::<SetTextRenderingParams>(&mut world, &mut memory, (BLOCK, Va::new(0))).is_err());
    assert!(run::<SetBlockParams>(&mut world, &mut memory, (TARGET, Va::new(0))).is_err());
}

#[test]
fn settings_are_handed_out() {
    let (mut world, mut memory) = world(&[0x1000]);
    world.target.params = 0x1000;
    assert_eq!(run::<GetTextRenderingParams>(&mut world, &mut memory, (TARGET, Va::new(0x100))), Ok(vec![0x1001]));
    assert_eq!(words(&mut memory, 0x100, 1), [0x1000]);
    assert_eq!(run::<GetBlockParams>(&mut world, &mut memory, (BLOCK, Va::new(0x100))), Ok(Vec::new()));
    assert_eq!(words(&mut memory, 0x100, 1), [0]);
    assert!(run::<GetTextRenderingParams>(&mut world, &mut memory, (TARGET, Va::new(0))).is_err());
    assert!(run::<GetBlockParams>(&mut world, &mut memory, (BLOCK, Va::new(0))).is_err());
}

#[test]
fn state_is_saved_and_restored() {
    let (mut world, mut memory) = world(&[0x1000, 0x2000]);
    world.target.params = 0x1000;
    let words = world.target.state.words();
    assert_eq!(run::<SaveDrawingState>(&mut world, &mut memory, (TARGET, BLOCK)), Ok(vec![0x1001]));
    assert_eq!((world.state, world.params), (words, 0x1000));
    world.target.params = 0x2000;
    assert_eq!(run::<RestoreDrawingState>(&mut world, &mut memory, (TARGET, BLOCK)), Ok(vec![0x1001, 0x1001, 0x2002, 0x2002]));
    assert_eq!(world.target.params, 0x1000);
    assert!(run::<SaveDrawingState>(&mut world, &mut memory, (TARGET, TARGET)).is_err());
    assert!(run::<RestoreDrawingState>(&mut world, &mut memory, (BLOCK, BLOCK)).is_err());
}

proptest! {
    /// 任意の順に設定を替えると、描画先の持つ参照は最後の設定の二つだけになる。
    #[test]
    fn settings_stay_balanced(sets in proptest::collection::vec(0..3usize, 0..8)) {
        let objects = [0, 0x1000, 0x2000];
        let (mut world, mut memory) = world(&objects[1..]);
        let mut counts = [0i32; 3];
        for &set in &sets {
            let params = objects.get(set).copied().unwrap_or_default();
            let called = run::<SetTextRenderingParams>(&mut world, &mut memory, (TARGET, Va::new(params))).unwrap();
            for target in called {
                for (count, object) in counts.iter_mut().zip(objects) {
                    let change = i32::from(target == object.wrapping_add(1)).wrapping_sub(i32::from(target == object.wrapping_add(2)));
                    *count = count.wrapping_add(change);
                }
            }
        }
        let held = objects.map(|object| if object != 0 && object == world.target.params { 2 } else { 0 });
        prop_assert_eq!(counts, held);
    }
}
