//! 装置を作る・作り直す方法を、窓一つの世界で、頼みに本体の代わりに答えて動かす。

use core::num::NonZeroU32;

use kome::{InstanceId, ProcessId, ThreadId};
use proptest::prelude::*;
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_host::screen::Screen;
use sake_raster::geom::Rect;
use sake_text::Wide;
use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Operation};
use sake_user32_core::window::{Family, Life, NewWindow};

use super::*;
use crate::common::D3D_OK;
use crate::common::lives::{Refused, Remains, pin};
use crate::common::table::{Counting, Object};
use crate::common::Guid;
use crate::d3d8::adapter::tests::TABLES;
use crate::d3d8::chain::{Chained, DEVICELOST};
use crate::d3d8::equipment::Device;
use crate::d3d8::fixed::{Deviced, Parts};
use crate::d3d8::device::Extent;
use crate::d3d8::image::Area;
use crate::d3d8::lock::{Latch, Latching};
use crate::d3d8::query::{Pictured, Shaped, Textured};
use crate::d3d8::resource::{Container, Described, Resource};
use crate::common::Dirty;

/// 装置の作成に要る種類だけの物。
pub(crate) enum Kind {
    Factory,
    Device(Box<Device>),
    Chain(Chain),
    Surface(Shape),
    /// D3DPOOL_DEFAULT の資源。
    Resource,
}

impl Counting<Vec<u8>> for Kind {
    fn part_of(&self) -> Option<u32> {
        None
    }

    fn remains(self, _: u32, _: &mut Table<Self>) -> Result<Remains<Va>, Refused> {
        Ok(Remains::nothing())
    }
}

impl Described for Kind {
    fn identities(&self) -> &'static [Guid] {
        &[]
    }

    fn resource(&self) -> Option<Resource> {
        None
    }

    fn container(&self) -> Container {
        Container::Other
    }

    fn is_factory(&self) -> bool {
        matches!(self, Kind::Factory)
    }
}

impl Shaped for Kind {
    fn textured(&mut self) -> Option<Textured<'_>> {
        None
    }

    fn level_shape(&self, _: usize) -> Option<Shape> {
        None
    }

    fn pictured(&self) -> Pictured {
        Pictured::Other
    }
}

impl Latching for Kind {
    fn latch(&mut self, _: Option<usize>) -> Option<Latch<'_>> {
        None
    }

    fn buried(&mut self, _: Option<usize>) -> Option<&mut Vec<u32>> {
        None
    }

    fn marks(&mut self) -> Option<&mut Vec<Dirty<Area>>> {
        None
    }
}

impl Chained for Kind {
    fn device_chain(&self) -> Option<(&Chain, bool)> {
        self.equipment().map(|device| (&device.chain, device.lost))
    }

    fn swap_chain(&self) -> Option<&Chain> {
        let Kind::Chain(chain) = self else { return None };
        Some(chain)
    }
}

impl Deviced for Kind {
    fn device(&mut self) -> Option<Parts<'_>> {
        None
    }

    fn extent(_: &Table<Self>, _: u32) -> Option<Extent> {
        None
    }
}

impl Framed for Kind {
    fn equipment(&self) -> Option<&Device> {
        let Kind::Device(device) = self else { return None };
        Some(device)
    }

    fn equipment_mut(&mut self) -> Option<&mut Device> {
        let Kind::Device(device) = self else { return None };
        Some(device)
    }

    fn volatile(&self) -> bool {
        matches!(self, Kind::Chain(_) | Kind::Resource)
    }
}

/// IDirect3D8 の番地。
pub(crate) const FACTORY: u32 = 0x10;
/// 装置の窓。
const WINDOW: u32 = 7;
/// 窓のクライアント領域。
const CLIENT: (i32, i32) = (320, 240);
/// 頼みの番地。
const AT: u32 = 0x1000;
/// 出力の番地。
const OUT: u32 = 0x1100;
/// 覆う呼び出しが返す前の様式。
const STYLE: u32 = 0x00CF_0000;

/// 窓の装置の頼みの語。
pub(crate) const WINDOWED: [u32; PRESENT] = [0, 0, 22, 1, 0, 1, 0, 1, 1, 80, 0, 0, 0];
/// 640x480 の全画面の頼みの語。
const FULL: [u32; PRESENT] = [640, 480, 22, 1, 0, 1, 0, 0, 1, 80, 0, 0, 0];

/// 表・窓・ゲストのメモリと、本体の代わりにした仕事の記録。
pub(crate) struct World {
    pub(crate) objects: Table<Kind>,
    full: BTreeMap<u32, Full>,
    windows: Windows,
    env: BTreeMap<u32, u8>,
    next: u32,
    pub(crate) calls: Vec<ScreenCall>,
    single: u32,
}

impl World {
    pub(crate) fn new() -> World {
        let mut windows = Windows::default();
        let at = Rect { left: 0, top: 0, right: CLIENT.0, bottom: CLIENT.1 };
        let thread = ThreadId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
        let new = NewWindow { atom: 0xC001, thread, proc_addr: 0, style: 0, ex_style: 0x100, instance: 0, window: at, client: at, visible: true, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() };
        windows.open(&mut WindowSurfaces::new(Screen::Xga), Hwnd(WINDOW), new);
        let objects = core::iter::once((FACTORY, Object::new(1, None, Kind::Factory))).collect();
        World { objects, full: BTreeMap::new(), windows, env: (AT..).take(0x200).map(|at| (at, 0)).collect(), next: 0x100, calls: Vec::new(), single: 0 }
    }

    fn lent(&mut self) -> Framing<'_, Kind> {
        let guest = Guest::new(&mut self.env, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
        Framing { objects: &mut self.objects, full: &mut self.full, windows: &self.windows, tables: &TABLES, screen: [1024, 768], guest }
    }

    fn put(&mut self, at: u32, words: &[u32]) {
        for (at, byte) in (at..).zip(words.iter().flat_map(|word| word.to_le_bytes())) {
            self.env.insert(at, byte);
        }
    }

    fn word(&mut self, at: u32) -> u32 {
        let [word] = read_words(&mut self.lent().guest, Va::new(at)).expect("読める番地");
        word
    }

    pub(crate) fn insert(&mut self, refs: u32, owner: Option<u32>, kind: Kind) -> u32 {
        self.next = self.next.saturating_add(1);
        self.objects.insert(self.next, Object::new(refs, owner, kind));
        self.next
    }

    fn answer(&mut self, request: Request) -> Vec<u32> {
        match request {
            Request::Call(call) => {
                self.calls.push(call);
                vec![STYLE]
            }
            Request::Device { factory, creation } => vec![self.insert(1, Some(factory), Kind::Device(Box::new(Device::of(factory, creation))))],
            Request::Surfaces { device, list } => list
                .into_iter()
                .map(|(shape, _)| {
                    let made = self.insert(0, Some(device), Kind::Surface(shape));
                    pin(&mut self.objects, made).expect("今作った面");
                    made
                })
                .collect(),
            Request::Chain { device, chain } => vec![self.insert(1, Some(device), Kind::Chain(chain))],
            Request::SinglePrecision => {
                self.single = self.single.saturating_add(1);
                Vec::new()
            }
            Request::Reclaim(_) => Vec::new(),
        }
    }

    fn run<Op>(&mut self, args: Op::Args) -> Result<Answer, Halt>
    where
        Op: for<'a> Operation<State<'a> = Framing<'a, Kind>, Ask = Request, Next = Next>,
    {
        let mut step = Op::start(self.lent(), args)?;
        loop {
            match step {
                Step::Done(answer) => return Ok(answer),
                Step::Ask(request, next) => {
                    let reply = self.answer(request);
                    step = Op::resume(self.lent(), next, reply)?;
                }
            }
        }
    }

    pub(crate) fn create(&mut self, words: [u32; PRESENT], adapter: u32, flags: u32) -> Result<Answer, Halt> {
        self.put(AT, &words);
        self.put(OUT, &[u32::MAX]);
        self.run::<CreateDevice<Kind>>((ComObject(FACTORY), Index(adapter), ValueType(1), Hwnd(WINDOW), Flags(flags), Va::new(AT), Va::new(OUT)))
    }

    /// 作った装置の番地。
    pub(crate) fn made(&mut self) -> u32 {
        self.word(OUT)
    }

    fn reset(&mut self, device: u32, words: [u32; PRESENT]) -> Result<Answer, Halt> {
        self.put(AT, &words);
        self.run::<Reset<Kind>>((ComObject(device), Va::new(AT)))
    }

    fn equipped(&self, device: u32) -> &Device {
        self.objects.get(&device).and_then(|object| object.kind.equipment()).expect("装置")
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_window_device_is_opened_furnished_and_written(width in prop_oneof![Just(0u32), 1u32..500], processing in prop_oneof![Just(0x20u32), Just(0x40)], preserve in any::<bool>()) {
        let mut world = World::new();
        let mut words = WINDOWED;
        words[0] = width;
        let flags = processing | if preserve { 2 } else { 0 };
        prop_assert_eq!(world.create(words, 0, flags), Ok(Answer::fail(WinError::ACCESS_DENIED, D3D_OK)));
        let made = world.made();
        prop_assert_eq!(world.single, u32::from(!preserve));
        prop_assert_eq!(world.word(AT.saturating_add(12)), 1);
        let device = world.equipped(made);
        prop_assert_eq!((device.factory, device.creation, device.chain.window), (FACTORY, [0, 1, WINDOW, flags], WINDOW));
        prop_assert_eq!((device.chain.backs.first(), device.auto_depth), (Some(&device.target), device.depth));
        let shaped = matches!(world.objects.get(&device.target).map(|object| &object.kind), Some(Kind::Surface(shape)) if (shape.width, shape.height) == (if width == 0 { 320 } else { width }, 240));
        prop_assert!(shaped);
        prop_assert!(world.calls.is_empty());
    }

    #[test]
    fn refusals_write_null(adapter in 1u32..4) {
        let mut world = World::new();
        prop_assert_eq!(world.create(WINDOWED, adapter, 0x40), Ok(Answer::new(INVALIDCALL)));
        prop_assert_eq!(world.made(), 0);
        prop_assert_eq!(world.create(WINDOWED, 0, 0x240), Err(Halt::Refused(D3d8Case::DeviceBehavior.into())));
    }

    #[test]
    fn a_full_screen_device_switches_the_screen_and_back(flags in prop_oneof![Just(0x20u32), Just(0x40)]) {
        let mut world = World::new();
        prop_assert_eq!(world.create(FULL, 0, flags), Ok(Answer::fail(WinError::SUCCESS, D3D_OK)));
        let made = world.made();
        prop_assert_eq!(&world.calls, &[ScreenCall::Mode { width: 640, height: 480 }, ScreenCall::Cover { window: WINDOW }]);
        prop_assert_eq!(world.full.get(&made).map(|full| (full.window, full.style, full.ex_style, full.home)), Some((WINDOW, STYLE, 0x100, [1024, 768])));
        world.calls.clear();
        prop_assert_eq!(world.reset(made, WINDOWED), Ok(Answer::new(D3D_OK)));
        prop_assert_eq!(&world.calls, &[ScreenCall::Uncover { window: WINDOW, style: STYLE, ex_style: 0x100 }, ScreenCall::Mode { width: 1024, height: 768 }]);
        prop_assert!(world.full.is_empty());
    }

    #[test]
    fn a_reset_with_held_resources_loses_the_device(refs in 1u32..4) {
        let mut world = World::new();
        world.create(WINDOWED, 0, 0x40).expect("装置");
        let device = world.made();
        let held = world.insert(refs, Some(device), Kind::Resource);
        let before = world.equipped(device).chain.backs.clone();
        prop_assert_eq!(world.reset(device, WINDOWED), Ok(Answer::new(DEVICELOST)));
        prop_assert!(world.equipped(device).lost);
        world.objects.remove(&held);
        prop_assert_eq!(world.reset(device, WINDOWED), Ok(Answer::new(D3D_OK)));
        let after = world.equipped(device);
        prop_assert!(!after.lost && after.chain.backs != before);
        prop_assert!(before.iter().all(|surface| !world.objects.contains_key(surface)));
    }

    #[test]
    fn an_additional_chain_is_linked(count in 1u32..=3) {
        let mut world = World::new();
        world.create(WINDOWED, 0, 0x40).expect("装置");
        let device = world.made();
        let mut words = WINDOWED;
        (words[3], words[8]) = (count, 0);
        world.put(AT, &words);
        let done = world.run::<CreateSwapChain<Kind>>((ComObject(device), Va::new(AT), Va::new(OUT)));
        prop_assert_eq!(done, Ok(Answer::new(D3D_OK)));
        let made = world.made();
        let backs = world.objects.get(&made).and_then(|object| object.kind.swap_chain()).map(|chain| chain.backs.len());
        prop_assert_eq!(backs, usize::try_from(count).ok());
    }
}
