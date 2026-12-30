//! Present の性質。

use proptest::prelude::*;

use super::*;
use crate::d3d9::chain::{Backs, Chain, Flip};
use crate::d3d9::present::Present as Settled;
use crate::d3d9::surface::Shape;
use crate::d3d9::world::{DEVICE, World};
use crate::d3d9::calling::device_mut;

const CHAIN: u32 = 41;
const BACK: u32 = 42;
const SECOND: u32 = 43;

fn settled(swap: u32) -> Settled {
    Settled::from_words([4, 4, 22, 2, 0, 0, swap, 7, 1, 0, 0, 0, 0, 0]).expect("測った設定")
}

fn back(marker: u32) -> Kind {
    let shape = Shape { format: 22, usage: 1, pool: 0, width: 4, height: 4, depth: 1 };
    Kind::Surface(Surface::Back { device: DEVICE, chain: Some(CHAIN), image: Image::new(shape, Pixels::Guest(Va::new(marker))) })
}

fn marker(pixels: &Pixels) -> u32 {
    match pixels {
        Pixels::Guest(at) => at.get(),
        Pixels::Host(_) | Pixels::Depth(_) => 0,
    }
}

fn world(swap: u32, later: bool) -> World {
    let flip = later.then(|| Flip { later: vec![SECOND], front: Pixels::Guest(Va::new(300)) });
    let chain = Chain { device: DEVICE, settled: settled(swap), backs: Backs { first: BACK, flip } };
    let mut world = World::with([(CHAIN, Kind::SwapChain(chain)), (BACK, back(100)), (SECOND, back(200))]);
    device_mut(&mut world.objects, DEVICE).expect("装置").chain = CHAIN;
    world
}

fn markers(world: &World) -> (u32, u32, u32) {
    let of = |at| marker(&image(&world.objects, at).expect("面").pixels);
    let front = chain(&world.objects, CHAIN).expect("チェーン").backs.flip.as_ref().map_or(0, |flip| marker(&flip.front));
    (of(BACK), of(SECOND), front)
}

fn nothing() -> Request {
    Request { source: Va::new(0), target: Va::new(0), over: Hwnd(0), region: Va::new(0) }
}

fn show_of(world: &mut World, request: Request) -> Result<Step<Face, u32>, Halt> {
    show(Presenting { objects: &mut world.objects, windows: &Windows::default() }, CHAIN, request)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_scene_shows_nothing(scene in any::<bool>()) {
        let mut world = world(1, false);
        device_mut(&mut world.objects, DEVICE).expect("装置").state.scene = scene;
        let chosen = FromDevice::chosen(&world.objects, (ComObject(DEVICE), Va::new(0), Va::new(0), Hwnd(0), Va::new(0))).expect("装置");
        let right = match chosen {
            Chosen::Answer(value) => scene && value == INVALIDCALL,
            Chosen::Show(this, _) => !scene && this == CHAIN,
        };
        prop_assert!(right);
    }

    #[test]
    fn only_the_waiting_flag_is_taken(flags in 0u32..4) {
        let world = world(1, false);
        let args = (ComObject(CHAIN), Va::new(0), Va::new(0), Hwnd(0), Va::new(0), Flags(flags));
        prop_assert_eq!(FromChain::chosen(&world.objects, args).is_ok(), flags <= DO_NOT_WAIT);
    }

    #[test]
    fn the_pixels_rotate_one_step(later in any::<bool>()) {
        let mut world = world(1, later);
        prop_assert!(matches!(finish(&mut world.objects, CHAIN), Ok(Step::Done(answer)) if answer == Answer::fail(WinError::SUCCESS, D3D_OK)));
        prop_assert_eq!(markers(&world), if later { (200, 300, 100) } else { (100, 200, 0) });
    }

    #[test]
    fn only_a_fitting_back_buffer_is_shown(width in 3u32..6, part in 0u32..2) {
        let hosted = Image::hosted(Shape { format: 22, usage: 1, pool: 0, width: 4, height: 4, depth: 1 }).expect("面");
        prop_assert_eq!(shown(&hosted, (width, 4)).is_ok(), width == 4);
        let mut world = world(if part == 0 { 1 } else { FLIP }, false);
        let request = Request { source: Va::new(part), ..nothing() };
        let case = if part == 0 { D3d9Case::WindowMissing } else { D3d9Case::PresentPart };
        prop_assert!(matches!(show_of(&mut world, request), Err(halt) if halt == refused(case)));
    }
}
