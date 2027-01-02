//! 名前の分け方と、入れ物の覚え。

use kome::ThreadId;
use proptest::prelude::*;
use sake_kernel32_core::handles::NetOwner;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation, Step};
use sake_winapi::word::Word;

use super::host::{GetHostByName, Naming, naming};
use super::{Blocks, DatabaseNext, Databases, Slot};
use crate::address::calls::tests::{memory, process};
use crate::netdb::Record;
use crate::sockets::name::{NameAsk, Named};
use crate::winsock::Machine;
use crate::winsock::outside::Resolver as _;
use crate::winsock::resolve::Found;

const HOST: &[u8] = b"SAKE";
const NAME: u32 = 0x1000;

/// 名前 `name` を置いた、外との通信を引き受けた機械。
struct World {
    machine: Machine<NetOwner>,
    blocks: Blocks,
    looking: BTreeMap<ThreadId, u64>,
    memory: BTreeMap<u32, u8>,
}

impl World {
    fn new(name: &str) -> Self {
        let mut machine = Machine::<NetOwner>::default();
        machine.open_network([192, 168, 0, 2]);
        let mut memory = memory(NAME, 64);
        Guest::new(&mut memory, process()).write(Va::new(NAME), &[name.as_bytes(), &[0]].concat()).unwrap();
        World { machine, blocks: Blocks::default(), looking: BTreeMap::default(), memory }
    }

    fn lend(&mut self) -> Databases<'_> {
        let Self { machine, blocks, looking, memory } = self;
        Databases { started: 1, machine, blocks, looking, thread: thread(1), host: HOST, width: Word::Narrow, guest: Guest::new(memory, process()) }
    }
}

fn thread(slot: u32) -> ThreadId {
    ThreadId::saved(slot, core::num::NonZeroU32::MIN, kome::InstanceId::new(1))
}

proptest! {
    /// この機械の名前は大文字と小文字によらず、十進の四つの部品はその番地、空の部分のある名前は誰も答えない。
    #[test]
    fn names_are_sorted_by_their_shape(octets in any::<[u8; 4]>(), label in "[a-z][a-z-]{0,10}", upper in any::<bool>()) {
        let spelled = |text: &str| if upper { text.to_ascii_uppercase().into_bytes() } else { text.to_ascii_lowercase().into_bytes() };
        for own in ["sake", "localhost", "localhost."] {
            prop_assert_eq!(naming(&spelled(own), HOST), Naming::Own);
        }
        prop_assert_eq!(naming(b"", HOST), Naming::Own);
        let [a, b, c, d] = octets;
        prop_assert_eq!(naming(format!("{a}.{b}.{c}.{d}").as_bytes(), HOST), Naming::Literal(octets));
        prop_assert_eq!(naming(format!("{a}.{b}.{c}.0{d}").as_bytes(), HOST), Naming::Nobody);
        prop_assert_eq!(naming(format!("{a}.{b}.{c}.{d} ").as_bytes(), HOST), Naming::Nobody);
        prop_assert_eq!(naming(format!("{label}.invalid").as_bytes(), HOST), Naming::Elsewhere);
        prop_assert_eq!(naming(format!("{label}..invalid").as_bytes(), HOST), Naming::Nobody);
        prop_assert_eq!(naming(format!("{label} x").as_bytes(), HOST), Naming::Nobody);
    }

    /// 終わったスレッドの入れ物は、そのスレッドの分だけを一度返す。
    #[test]
    fn an_ended_thread_leaves_only_its_blocks(places in proptest::collection::vec(any::<u32>(), 3)) {
        let mut blocks = Blocks::default();
        let (gone, kept) = (thread(1), thread(2));
        for (slot, &place) in [Slot::Host, Slot::Service, Slot::Protocol].into_iter().zip(&places) {
            blocks.0.insert((gone, slot), place);
            blocks.0.insert((kept, slot), place);
        }
        prop_assert_eq!(blocks.left(gone), places);
        prop_assert!(blocks.left(gone).is_empty());
        prop_assert_eq!(blocks.left(kept).len(), 3);
    }

    /// 引いた名前の正式な名前が違えば、問うた名前が別名になる。番地の無い答えは、AAAA の有無で番号が違う。
    #[test]
    fn a_looked_up_name_keeps_the_asked_name_as_alias(asked in "[a-z]{1,8}\\.invalid", real in "[a-z]{1,8}\\.test", four in any::<[u8; 4]>(), six in any::<bool>()) {
        let mut world = World::new(&asked);
        let step = GetHostByName::start(world.lend(), (Va::new(NAME),)).unwrap();
        let Step::Ask(NameAsk::Wait, next) = step else { panic!("{step:?}") };
        let [(lookup, wanted)] = world.machine.lookups().try_into().unwrap();
        prop_assert_eq!(&wanted, asked.as_bytes());
        let canonical = Some(format!("{real}.").into_bytes());
        world.machine.resolved(lookup, Found { four: vec![four], six, canonical });
        let step = GetHostByName::resume(world.lend(), next, Named::Woken).unwrap();
        let expected = Record::Host { name: real.into_bytes(), aliases: vec![asked.into_bytes()], family: 2, addresses: vec![four.to_vec()] };
        prop_assert_eq!(step, Step::Ask(NameAsk::Allocate(vec![4096]), DatabaseNext::Fill { record: expected, slot: Slot::Host }));
    }

    /// 番地の無い名前は、AAAA があれば WSANO_DATA、無ければ WSAHOST_NOT_FOUND。
    #[test]
    fn a_name_without_addresses_fails(six in any::<bool>()) {
        let mut world = World::new("a.invalid");
        let step = GetHostByName::start(world.lend(), (Va::new(NAME),)).unwrap();
        let Step::Ask(NameAsk::Wait, next) = step else { panic!("{step:?}") };
        let [(lookup, _)] = world.machine.lookups().try_into().unwrap();
        world.machine.resolved(lookup, Found { four: Vec::new(), six, canonical: None });
        let step = GetHostByName::resume(world.lend(), next, Named::Woken).unwrap();
        let error = if six { WinError::WSA_NO_DATA } else { WinError::WSA_HOST_NOT_FOUND };
        prop_assert_eq!(step, Step::Done(Answer::fail(error, 0)));
    }
}

