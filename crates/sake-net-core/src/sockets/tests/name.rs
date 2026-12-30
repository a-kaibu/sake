//! `getaddrinfo` を、数の名前と呼ぶ側が引く名前で、任意の答えと比べる。

use sake_winapi::portable::{AddrInfoAt, WordOut};
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Operation as _, Step};

use crate::address::calls::tests::{memory, process};
use crate::sockets::done;
use crate::sockets::name::{GetAddrInfo, NameAsk, NameNext, Named, Naming};
use crate::winsock::Machine;
use crate::winsock::outside::Resolver as _;
use crate::winsock::resolve::Found;

const NODE: u32 = 0x1000;
const OUT: u32 = 0x1100;
const HEAP: u32 = 0x2000;
/// ブロックを置く間隔。
const APART: u32 = 0x100;

struct Sim {
    machine: Machine<sake_kernel32_core::handles::NetOwner>,
    memory: BTreeMap<u32, u8>,
    looking: BTreeMap<kome::ThreadId, u64>,
}

fn thread() -> kome::ThreadId {
    kome::ThreadId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1))
}

impl Sim {
    fn new(node: &str) -> Self {
        let mut memory = memory(NODE, 0x200);
        memory.extend(crate::address::calls::tests::memory(HEAP, 0x1000));
        for (at, byte) in (NODE..).zip(node.bytes().chain([0])) {
            memory.insert(at, byte);
        }
        Self { machine: Machine::default(), memory, looking: BTreeMap::new() }
    }

    fn naming(&mut self) -> Naming<'_> {
        Naming { started: 1, machine: &mut self.machine, guest: Guest::new(&mut self.memory, process()), looking: &mut self.looking, thread: thread(), host: b"host" }
    }

    fn word(&self, at: u32) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|i| *self.memory.get(&at.wrapping_add(u32::try_from(i).unwrap())).unwrap()))
    }

    fn start(&mut self) -> Step<NameAsk, NameNext> {
        GetAddrInfo::start(self.naming(), (Va::new(NODE), Va::new(0), AddrInfoAt::narrow(Va::new(0)), WordOut::narrow(Va::new(OUT)))).unwrap()
    }

    fn resume(&mut self, next: NameNext, reply: Named) -> Step<NameAsk, NameNext> {
        GetAddrInfo::resume(self.naming(), next, reply).unwrap()
    }

    /// ブロックを渡して、出力先の並びを番地の列にする。
    fn filled(&mut self, step: Step<NameAsk, NameNext>) -> (Answer, Vec<[u8; 4]>) {
        let Step::Ask(NameAsk::Allocate(sizes), next) = step else { panic!("ブロックを頼まない: {step:?}") };
        let blocks = (0..sizes.len()).map(|i| HEAP.wrapping_add(APART.wrapping_mul(u32::try_from(i).unwrap()))).collect();
        let Step::Done(answer) = self.resume(next, Named::Blocks(Some(blocks))) else { panic!("終わらない") };
        let mut list = Vec::new();
        let mut at = self.word(OUT);
        while at != 0 {
            let address = self.word(at.wrapping_add(24));
            list.push(self.word(address.wrapping_add(4)).to_le_bytes());
            at = self.word(at.wrapping_add(28));
        }
        (answer, list)
    }
}

proptest! {
    /// 数の名前は、その番地一つの答えになる。
    #[test]
    fn a_numeric_name_lists_its_address(address in any::<[u8; 4]>()) {
        let [a, b, c, d] = address;
        let mut sim = Sim::new(&format!("{a}.{b}.{c}.{d}"));
        let step = sim.start();
        let (answer, list) = sim.filled(step);
        prop_assert_eq!(answer, done());
        prop_assert_eq!(list, vec![address]);
    }

    /// 呼ぶ側が引く名前は、答えが来るまで待ち、答えの番地を重ねずに順に並べる。無ければ WSAHOST_NOT_FOUND。
    #[test]
    fn a_name_waits_for_its_answer(found in prop::collection::vec(any::<[u8; 4]>(), 0..4), spins in 0..3_u8) {
        let mut sim = Sim::new("example.test");
        sim.machine.open_network([192, 0, 2, 1]);
        let mut step = sim.start();
        for _ in 0..spins {
            let Step::Ask(NameAsk::Wait, next) = step else { panic!("待たない: {step:?}") };
            step = sim.resume(next, Named::Woken);
        }
        let asked = sim.machine.lookups();
        prop_assert_eq!(asked.len(), 1);
        sim.machine.resolved(asked[0].0, Found { four: found.clone(), ..Found::default() });
        let Step::Ask(NameAsk::Wait, next) = step else { panic!("待たない: {step:?}") };
        let step = sim.resume(next, Named::Woken);
        let mut distinct = Vec::new();
        for address in found {
            if !distinct.contains(&address) {
                distinct.push(address);
            }
        }
        if distinct.is_empty() {
            prop_assert_eq!(step, Step::Done(Answer::fail(WinError::WSA_HOST_NOT_FOUND, WinError::WSA_HOST_NOT_FOUND.number())));
        } else {
            let (answer, list) = sim.filled(step);
            prop_assert_eq!(answer, done());
            prop_assert_eq!(list, distinct);
        }
        prop_assert!(sim.looking.is_empty());
    }
}
