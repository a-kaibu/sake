//! ページを作って壊すと、ヒープと親の数が元に戻ることを、ヒープの模型で確かめる。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{PropertyPage, Ansi, Wide};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::{Halt, Operation, Step};

use super::{CreatePage, DestroyPage, Pages, Request, SheetPage, Told, forget, release_call};
use crate::sheet::{AT_CALLBACK, AT_FLAGS, AT_TITLE, PSP_USECALLBACK, PSP_USEREFPARENT, PSP_USETITLE, SMALLEST};

const SOURCE: u32 = 0x1000;
const TITLE: u32 = 0x2000_0000;
const COUNT: u32 = 0x3000;
const CALLBACK: u32 = 0x40_1000;

#[derive(Default)]
struct World {
    memory: BTreeMap<u32, u8>,
    pages: BTreeMap<u32, SheetPage>,
    held: Vec<u32>,
    top: u32,
    called: Vec<u32>,
}

impl World {
    fn put(&mut self, at: u32, bytes: &[u8]) {
        for (step, byte) in (0..).zip(bytes) {
            self.memory.insert(at.saturating_add(step), *byte);
        }
    }

    fn view(&mut self) -> Pages<'_> {
        Pages { guest: Guest::sole(&mut self.memory), pages: &mut self.pages }
    }

    fn told(&mut self, request: Request) -> Told {
        match request {
            Request::Allocate(allocate) => {
                let mut blocks = Vec::new();
                for size in allocate.0 {
                    self.top = self.top.saturating_add(0x1_0000);
                    self.put(self.top, &vec![0; sake_num::host_len(size)]);
                    self.held.push(self.top);
                    blocks.push(self.top);
                }
                Told::Blocks(Some(blocks))
            }
            Request::Release(release) => {
                let before = self.held.len();
                self.held.retain(|block| *block != release.block);
                Told::Released(self.held.len() != before)
            }
            Request::Call(invoke) => {
                self.called.push(invoke.target);
                Told::Returned(Returned { value: 1, blocks: Vec::new() })
            }
        }
    }

    fn run<O>(&mut self, args: O::Args) -> Result<u32, Halt>
    where
        O: for<'a> Operation<State<'a> = Pages<'a>, Ask = Request>,
    {
        let mut step = O::start(self.view(), args)?;
        loop {
            let (request, next) = match step {
                Step::Done(answer) => return Ok(answer.value),
                Step::Ask(request, next) => (request, next),
            };
            let told = self.told(request);
            step = O::resume(self.view(), next, told)?;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 作って壊すと、取ったブロックを全て返し、親の数は戻り、呼び返しは旗のとおりに呼ぶ。
    #[test]
    fn destroying_undoes_creating(size in SMALLEST..64, title in "[a-z]{0,8}", titled in any::<bool>(), counted in any::<bool>(), calls in any::<bool>(), count in any::<u32>()) {
        let mut world = World::default();
        let flags = [(titled, PSP_USETITLE), (counted, PSP_USEREFPARENT), (calls, PSP_USECALLBACK)].iter().filter(|(on, _)| *on).fold(0, |made, (_, flag)| made | flag);
        world.put(SOURCE, &vec![0; sake_num::host_len(size)]);
        world.put(SOURCE, &size.to_le_bytes());
        world.put(SOURCE.saturating_add(AT_FLAGS), &flags.to_le_bytes());
        world.put(SOURCE.saturating_add(AT_TITLE), &TITLE.to_le_bytes());
        world.put(SOURCE.saturating_add(AT_CALLBACK), &[CALLBACK, COUNT].map(u32::to_le_bytes).concat());
        world.put(TITLE, &[title.as_bytes(), &[0]].concat());
        world.put(COUNT, &count.to_le_bytes());

        let Ok(page) = world.run::<CreatePage<Ansi>>((Va::new(SOURCE),)) else { return Err(TestCaseError::fail("作れない")) };
        prop_assert_eq!(world.held.len(), if titled { 2 } else { 1 });
        let raised = count.wrapping_add(u32::from(counted));
        prop_assert_eq!(world.view().guest.words::<1>(Va::new(COUNT)), Ok([raised]));
        prop_assert_eq!(world.called.len(), usize::from(calls && size > SMALLEST));

        prop_assert_eq!(world.run::<DestroyPage>((PropertyPage(page),)), Ok(1));
        prop_assert!(world.held.is_empty());
        prop_assert!(world.pages.is_empty());
        prop_assert_eq!(world.view().guest.words::<1>(Va::new(COUNT)), Ok([count]));
    }

    /// シートが閉じるときは、写しの番地で呼び返しを呼んでから、同じブロックを返す。
    #[test]
    fn a_closing_sheet_releases_the_same_blocks(title in "[a-z]{0,8}", encoding in prop_oneof![Just(Encoding::Ansi), Just(Encoding::Wide)]) {
        let mut world = World::default();
        world.put(SOURCE, &vec![0; sake_num::host_len(SMALLEST)]);
        world.put(SOURCE, &[SMALLEST, PSP_USECALLBACK | PSP_USETITLE].map(u32::to_le_bytes).concat());
        world.put(SOURCE.saturating_add(AT_TITLE), &TITLE.to_le_bytes());
        world.put(SOURCE.saturating_add(AT_CALLBACK), &CALLBACK.to_le_bytes());
        let text: Vec<u8> = if encoding == Encoding::Wide { title.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() } else { [title.as_bytes(), &[0]].concat() };
        world.put(TITLE, &text);
        let made = if encoding == Encoding::Wide { world.run::<CreatePage<Wide>>((Va::new(SOURCE),)) } else { world.run::<CreatePage<Ansi>>((Va::new(SOURCE),)) };
        let Ok(page) = made else { return Err(TestCaseError::fail("作れない")) };
        let copy = page.saturating_add(8);
        let call = release_call(world.view(), copy);
        prop_assert_eq!(call.map(|invoke| invoke.map(|invoke| (invoke.target, invoke.args.last().cloned()))), Ok(Some((CALLBACK, Some(Argument::Value(copy))))));
        let Ok(blocks) = forget(world.view(), page) else { return Err(TestCaseError::fail("片付けられない")) };
        let mut blocks = blocks;
        blocks.sort_unstable();
        prop_assert_eq!(&blocks, &world.held);
        prop_assert!(world.pages.is_empty());
    }

    /// 受け取れない大きさは 0 で、何も取らない。
    #[test]
    fn refuses_other_sizes(size in 0..SMALLEST) {
        let mut world = World::default();
        world.put(SOURCE, &[size, 0].map(u32::to_le_bytes).concat());
        prop_assert_eq!(world.run::<CreatePage<Wide>>((Va::new(SOURCE),)), Ok(0));
        prop_assert!(world.held.is_empty());
    }
}
