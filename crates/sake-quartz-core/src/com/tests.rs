use kome::Duration;
use proptest::prelude::*;
use sake_ole32_core::shared::SharedObjects;
use sake_ordered::BTreeMap;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation as _, Step};

use super::{E_NOINTERFACE, IID_IUNKNOWN, Lifecycle, QueryInterface, Release};
use crate::cases::QuartzCase;
use crate::controls::tests::World;
use crate::graph::{Face, Graph};
use crate::playback::Playback;
use crate::songs::Songs;

const THIS: ComObject = ComObject(0x100);
const IID: u32 = 0x1000;
const OUT: u32 = 0x2000;

/// グラフを一つ持ち、照会の IID を読める所に置いた模型。
fn prepared(song: bool, iid: [u8; 16]) -> World {
    let mut songs = Songs::default();
    let song = song.then(|| (songs.insert(b"MThd").unwrap(), Playback::new(Duration::from_nanos(100))));
    let mut graphs = SharedObjects::default();
    graphs.insert(Face::Builder, THIS.0, Graph { song, ..Graph::default() });
    let mut memory = BTreeMap::new();
    for (at, byte) in (IID..).zip(iid).chain((OUT..).zip([0xCC; 4])) {
        memory.insert(at, byte);
    }
    World { memory, graphs, songs, notices: BTreeMap::new(), services: BTreeMap::new() }
}

fn query(world: &mut World) -> Result<Step<Lifecycle, super::Making>, Halt> {
    QueryInterface::start(world.view(), (THIS, Va::new(IID), Va::new(OUT)))
}

proptest! {
    #[test]
    fn queries_answer_the_measured_interfaces(iid: [u8; 16]) {
        let mut world = prepared(false, iid);
        match super::wanted(iid) {
            Err(case) => prop_assert_eq!(query(&mut world), Err(Halt::Refused(case.into()))),
            Ok(_) => prop_assert!(query(&mut world).is_ok()),
        }
        let mut unknown = prepared(false, IID_IUNKNOWN);
        let Ok(Step::Ask(Lifecycle::New(Face::Unknown), making)) = query(&mut unknown) else { panic!("面を作る") };
        let done = QueryInterface::resume(unknown.view(), making, 0x300).unwrap();
        prop_assert!(matches!(done, Step::Done(answer) if answer.value == 0));
        prop_assert_eq!(unknown.word(), 0x300);
        let again = query(&mut unknown).unwrap();
        prop_assert!(matches!(again, Step::Done(answer) if answer.value == 0));
        let mut dispatch = prepared(false, sake_num::guid(0x0002_0400_0000_0000_C000_0000_0000_0046));
        prop_assert!(matches!(query(&mut dispatch).unwrap(), Step::Done(answer) if answer.value == E_NOINTERFACE));
        prop_assert_eq!(dispatch.word(), 0);
        let null = QueryInterface::start(dispatch.view(), (THIS, Va::new(0), Va::new(OUT)));
        prop_assert_eq!(null, Err(Halt::Refused(QuartzCase::NullInterfaceOut.into())));
    }

    #[test]
    fn the_last_release_forgets_the_graph(song: bool) {
        let mut world = prepared(song, IID_IUNKNOWN);
        world.graphs.add_ref(THIS.0, Halt::Exhausted(kome::Resource::Objects)).unwrap();
        let first = Release::start(world.view(), (THIS,)).unwrap();
        prop_assert!(matches!(first, Step::Done(answer) if answer.value == 1 && answer.error.is_none()));
        let mut step = Release::start(world.view(), (THIS,)).unwrap();
        let mut asked = Vec::new();
        while let Step::Ask(ask, left) = step {
            asked.push(ask);
            step = Release::resume(world.view(), left, 0).unwrap();
        }
        prop_assert!(matches!(step, Step::Done(answer) if answer.value == 0 && answer.error.is_some()));
        prop_assert_eq!(asked, vec![Lifecycle::FreeObject(THIS.0)]);
        prop_assert!(world.songs.files.is_empty());
        prop_assert!(Release::start(world.view(), (THIS,)).is_err());
    }
}
