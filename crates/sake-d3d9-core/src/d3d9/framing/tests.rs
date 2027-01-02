//! 装置とスワップチェーンを作る方法の性質。

use proptest::prelude::*;
use sake_user32_core::windows::Windows;
use sake_user32_core::window::{Family, Life, NewWindow};
use sake_gdi32_core::windowed::WindowSurfaces;
use sake_host::screen::Screen;
use sake_raster::geom::Rect;
use sake_text::Wide;
use sake_winapi::args::Flags;

use super::making::{CreateChain, CreateDevice, DeviceArgs, Waiting};
use super::*;
use crate::d3d9::present::FLIP;
use crate::d3d9::adapter::tests::TABLES;
use crate::d3d9::object::Kind;
use crate::d3d9::world::{AT, DEVICE, World};

pub(super) const FACTORY: u32 = 40;
pub(super) const WINDOW: u32 = 0x50;
/// 出力先の番地。
pub(super) const OUT: u32 = AT + 0x80;

pub(super) struct Scene {
    pub(super) world: World,
    pub(super) windows: Windows,
    pub(super) made: bool,
    /// 次に渡す区画の番地。
    next: u32,
    /// 頼まれた順。
    pub(super) asked: Vec<&'static str>,
}

pub(super) fn scene() -> Scene {
    let world = World::with([(FACTORY, Kind::Factory)]);
    Scene { world, windows: shown_window(), made: false, next: 0x100, asked: Vec::new() }
}

/// 640×480 のクライアント領域の見えるウィンドウ一つ。
fn shown_window() -> Windows {
    let mut windows = Windows::default();
    let at = Rect { left: 0, top: 0, right: 640, bottom: 480 };
    let new = NewWindow { atom: 0xC001, thread: kome::ThreadId::saved(1, core::num::NonZeroU32::MIN, kome::InstanceId::new(1)), proc_addr: 0, style: 0, ex_style: 0, instance: 0, window: at, client: at, visible: true, text: Wide::default(), life: Life::Alive, family: Family::Top, children: Vec::new() };
    windows.open(&mut WindowSurfaces::new(Screen::Xga), Hwnd(WINDOW), new);
    windows
}

impl Scene {
    /// 頼まれた区画に、続く番地を渡す。
    fn answer(&mut self, request: &Request) -> Vec<u32> {
        let (name, made): (_, Vec<u32>) = match request {
            Request::Objects(kinds) => ("objects", (self.next..).take(kinds.len()).collect()),
            Request::SinglePrecision => ("precision", Vec::new()),
            Request::Reclaim(_) => ("reclaim", Vec::new()),
        };
        self.asked.push(name);
        self.next = self.next.saturating_add(u32::try_from(made.len()).expect("区画の数"));
        made
    }

    pub(super) fn lent(&mut self) -> Framing<'_> {
        Framing { calling: self.world.lent(), tables: &TABLES, windows: &self.windows, device_made: &mut self.made }
    }
}

/// 頼みに全て答えて、最後の答えを返す。
pub(super) fn run<N>(scene: &mut Scene, mut step: Step<Request, N>, resume: impl Fn(Framing<'_>, N, Vec<u32>) -> Result<Step<Request, N>, Halt>) -> Result<Answer, Halt> {
    loop {
        match step {
            Step::Done(answer) => return Ok(answer),
            Step::Ask(request, next) => {
                let made = scene.answer(&request);
                step = resume(scene.lent(), next, made)?;
            }
        }
    }
}

fn words() -> [u32; 14] {
    [0, 0, 0, 0, 0, 0, 1, WINDOW, 1, 1, 77, 0, 0, 0]
}

fn device_args(behavior: u32) -> DeviceArgs {
    (ComObject(FACTORY), Index(0), ValueType(1), Hwnd(WINDOW), Flags(behavior), Va::new(AT), Va::new(OUT))
}

fn create(scene: &mut Scene, behavior: u32) -> Result<Answer, Halt> {
    let step: Step<Request, Waiting> = CreateDevice::start(scene.lent(), device_args(behavior))?;
    run(scene, step, CreateDevice::resume)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn the_window_fills_the_empty_fields(width in 0u32..3) {
        let scene = scene();
        let asked = Present::from_words([width, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0]).expect("測った設定");
        let (window, settled) = settle(&scene.windows, &TABLES, asked, WINDOW).expect("窓がある");
        prop_assert_eq!(window, WINDOW);
        prop_assert_eq!((settled.width, settled.height, settled.count), (if width == 0 { 640 } else { width }, 480, 1));
        prop_assert!(matches!(settle(&scene.windows, &TABLES, asked, 1), Err(halt) if halt == refused(D3d9Case::WindowMissing)));
    }

    #[test]
    fn a_device_is_made_with_its_parts(made in any::<bool>()) {
        let mut scene = scene();
        scene.made = made;
        scene.world.put(AT, &words());
        let answer = create(&mut scene, 0x40).expect("作れる");
        prop_assert_eq!(&scene.asked, &["objects", "precision"]);
        let error = if made { sake_winapi::error::WinError::ACCESS_DENIED } else { sake_winapi::error::WinError::SUCCESS };
        prop_assert_eq!(answer, Answer::fail(error, D3D_OK));
        prop_assert!(scene.made);
        let at = scene.world.word(OUT);
        let found = device(&scene.world.objects, at).expect("装置");
        prop_assert!(found.depth.is_some());
        prop_assert_eq!(scene.world.refs(at), Some(1));
        prop_assert_eq!(scene.world.refs(FACTORY), Some(2));
        prop_assert_eq!(scene.world.words::<2>(AT), [640, 480]);
    }

    #[test]
    fn an_additional_chain_is_checked_before_it_is_made(swap in 0u32..3) {
        let mut scene = scene();
        scene.world.put(AT, &words());
        create(&mut scene, 0x40).expect("作れる");
        let at = scene.world.word(OUT);
        let mut asked = words();
        asked[6] = swap;
        scene.world.put(AT, &asked);
        scene.world.put(OUT, &[9]);
        let step = CreateChain::start(scene.lent(), (ComObject(at), Va::new(AT), Va::new(OUT))).expect("装置");
        let answer = run(&mut scene, step, CreateChain::resume);
        if swap == 0 {
            prop_assert_eq!(answer, Ok(Answer::new(INVALIDCALL)));
            prop_assert_eq!(scene.world.word(OUT), 0);
        } else if swap == FLIP {
            prop_assert_eq!(answer, Ok(Answer::new(D3D_OK)));
        }
        if swap != 0 {
            let chain = scene.world.word(OUT);
            prop_assert_eq!(scene.world.refs(chain), Some(1));
        }
        prop_assert!(DEVICE != at);
    }
}
