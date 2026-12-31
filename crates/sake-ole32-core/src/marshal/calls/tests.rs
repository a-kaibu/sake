use proptest::prelude::*;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{Flags, ValueType};
use sake_winapi::guest::Va;

use super::{CoGetInterfaceAndReleaseStream, CoMarshalInterThreadInterfaceInStream, CoMarshalInterface, CoReleaseMarshalData, CoUnmarshalInterface};
use crate::coinit::leave::CoUninitialize;
use crate::registry::world::{IID, OBJECTS, OUT, World};

/// 一回の呼び出し。オブジェクトは [`OBJECTS`] の番号、流れはそれまでに作った受け渡しの番号。
#[derive(Clone, Copy, Debug)]
enum Turn {
    Marshal { object: usize, streamed: bool, flags: u32 },
    Threads { object: usize, streamed: bool },
    Take { passed: usize, release: bool },
    Discard(usize),
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        (0_usize..4, any::<bool>(), 0_u32..3).prop_map(|(object, streamed, flags)| Turn::Marshal { object, streamed, flags }),
        (0_usize..4, any::<bool>()).prop_map(|(object, streamed)| Turn::Threads { object, streamed }),
        (0_usize..6, any::<bool>()).prop_map(|(passed, release)| Turn::Take { passed, release }),
        (0_usize..6).prop_map(Turn::Discard),
    ]
}

/// 模型の控え: 残りの受け渡しの数と、IUnknown でない口があるか。
#[derive(Clone, Copy, Debug)]
struct Stub {
    object: u32,
    count: u32,
    faced: bool,
}

/// 流れに書いた受け渡し。
#[derive(Clone, Copy, Debug)]
struct Passed {
    stream: Va,
    stub: usize,
    table: bool,
}

/// IUnknown か IStream の IID。
fn iid(streamed: bool) -> [u8; 16] {
    [if streamed { 0xC } else { 0 }, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]
}

/// `object` の受け渡しを一つ数え、控えの番号を返す。
fn count(stubs: &mut Vec<Stub>, object: u32, faced: bool) -> usize {
    let known = stubs.iter().position(|stub| stub.object == object && stub.count > 0);
    let at = known.unwrap_or_else(|| {
        stubs.push(Stub { object, count: 0, faced: false });
        stubs.len().checked_sub(1).unwrap()
    });
    let stub = stubs.get_mut(at).unwrap();
    stub.count = stub.count.checked_add(1).unwrap();
    stub.faced |= faced;
    at
}

/// 控えの数を一つ減らす。
fn uncount(stub: &mut Stub) {
    stub.count = stub.count.saturating_sub(1);
}

proptest! {
    /// 任意の順の受け渡し・取り出し・放しで、控えは IUnknown の参照を一つと、ほかの口の参照を二つ持つ。普通の旗は取り出すたびに、
    /// 放しはいつでも一つ減り、0 になった控えの流れは繋がっていない。最後の CoUninitialize は残りを全て返す。
    #[test]
    fn a_passed_interface_is_held_until_it_is_taken(turns in prop::collection::vec(turn(), 0..16)) {
        let mut world = World::new();
        let (mut stubs, mut passed): (Vec<Stub>, Vec<Passed>) = (Vec::new(), Vec::new());
        for turn in turns {
            match turn {
                Turn::Marshal { object, streamed, flags } => {
                    let object = OBJECTS.get(object).copied().unwrap();
                    world.put(IID, &iid(streamed));
                    let stream = world.sheets.open();
                    let args = (stream, IID, Va::new(object), ValueType(3), Va::new(0), Flags(flags));
                    prop_assert_eq!(world.run::<CoMarshalInterface>(args, World::errand).value, 0);
                    passed.push(Passed { stream, stub: count(&mut stubs, object, streamed), table: flags != 0 });
                }
                Turn::Threads { object, streamed } => {
                    let object = OBJECTS.get(object).copied().unwrap();
                    world.put(IID, &iid(streamed));
                    prop_assert_eq!(world.run::<CoMarshalInterThreadInterfaceInStream>((IID, Va::new(object), WordOut::narrow(OUT)), World::errand).value, 0);
                    let stream = Va::new(world.word(OUT));
                    prop_assert_eq!(world.sheets.position(stream), Some(0));
                    passed.push(Passed { stream, stub: count(&mut stubs, object, streamed), table: false });
                }
                Turn::Take { passed: at, release } => {
                    let Some(&Passed { stream, stub, table }) = passed.get(at) else { continue };
                    world.sheets.rewind(stream);
                    let stub = stubs.get_mut(stub).unwrap();
                    let args = (stream, IID, WordOut::narrow(OUT));
                    let answer = if release {
                        passed.remove(at);
                        world.run::<CoGetInterfaceAndReleaseStream>(args, World::errand)
                    } else {
                        world.run::<CoUnmarshalInterface>(args, World::errand)
                    };
                    prop_assert_eq!(world.sheets.position(stream).is_none(), release);
                    if stub.count == 0 {
                        prop_assert_eq!((answer.value, world.word(OUT)), (0x8004_01FD, 0));
                        continue;
                    }
                    prop_assert_eq!((answer.value, world.word(OUT)), (0, stub.object));
                    world.count(stub.object, -1);
                    if !table {
                        uncount(stub);
                    }
                }
                Turn::Discard(at) => {
                    let Some(&Passed { stream, stub, .. }) = passed.get(at) else { continue };
                    world.sheets.rewind(stream);
                    prop_assert_eq!(world.run::<CoReleaseMarshalData>((stream,), World::errand).value, 0);
                    uncount(stubs.get_mut(stub).unwrap());
                }
            }
            for object in OBJECTS {
                let held = stubs.iter().find(|stub| stub.object == object && stub.count > 0).map_or(0, |stub| if stub.faced { 3 } else { 1 });
                prop_assert_eq!(world.counts.get(&object).copied().unwrap_or(0), held);
            }
        }
        world.run::<CoUninitialize>((), World::errand);
        prop_assert_eq!(world.held(), Vec::new());
    }

    /// 途中で切れた流れは読めず、OBJREF でない流れは控えの指し方として断る。控えには触れない。
    #[test]
    fn a_broken_stream_reaches_no_stub(cut in 0_usize..68, spoiled in 0_usize..8) {
        let mut world = World::new();
        world.put(IID, &iid(false));
        prop_assert_eq!(world.run::<CoMarshalInterThreadInterfaceInStream>((IID, Va::new(OBJECTS[0]), WordOut::narrow(OUT)), World::errand).value, 0);
        let stream = Va::new(world.word(OUT));
        let whole = world.sheets.bytes(stream);
        world.sheets.put(stream, whole.get(..cut).unwrap().to_vec());
        prop_assert_eq!(world.run::<CoUnmarshalInterface>((stream, IID, WordOut::narrow(OUT)), World::errand).value, 0x8003_001E);
        let mut other = whole;
        *other.get_mut(spoiled).unwrap() ^= 0xFF;
        world.sheets.put(stream, other);
        prop_assert_eq!(world.run::<CoReleaseMarshalData>((stream,), World::errand).value, 0x8001_011D);
        prop_assert_eq!(world.held(), vec![(OBJECTS[0], 1)]);
    }
}
