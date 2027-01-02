//! Present の性質。

use proptest::prelude::*;

use super::*;
use crate::d3d9::chain::{Backs, Chain, Flip};
use crate::d3d9::present::Present as Settled;
use crate::d3d9::surface::Shape;
use crate::d3d9::world::{AT, DEVICE, World};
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
    let guest = Guest::sole(&mut world.env);
    show(Presenting { objects: &mut world.objects, windows: &Windows::default(), guest }, CHAIN, request)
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
    fn only_a_plain_fitting_present_replaces_the_window(width in 3u32..6, part in 0u32..2) {
        let hosted = Image::hosted(Shape { format: 22, usage: 1, pool: 0, width: 4, height: 4, depth: 1 }).expect("面");
        let presented = Presented { source: (part == 1).then_some([0, 0, 2, 2]), target: None, surface: Size { width: 4, height: 4 }, client: Size { width, height: 4 } };
        let whole = matches!(picture(&hosted, presented, Covered::All).expect("面"), Some(Picture::Whole(_)));
        prop_assert_eq!(whole, width == 4 && part == 0);
    }

    #[test]
    fn only_a_single_unflipped_back_takes_parts(flip in any::<bool>(), later in any::<bool>()) {
        let mut world = world(if flip { FLIP } else { 1 }, later);
        let request = Request { source: Va::new(1), ..nothing() };
        match show_of(&mut world, request) {
            Ok(Step::Done(answer)) => prop_assert_eq!((flip || later, answer), (true, Answer::new(INVALIDCALL))),
            other => prop_assert!(!(flip || later) && matches!(other, Err(halt) if halt == refused(D3d9Case::UnreadableArgs))),
        }
    }

    #[test]
    fn regions_are_read_whole(rects in proptest::collection::vec(any::<[i32; 4]>(), 0..4), size in 31u32..34) {
        let mut words = vec![size, 1, u32::try_from(rects.len()).expect("数"), 0, 0, 0, 0, 0];
        words.extend(rects.iter().flatten().map(|side| side.cast_unsigned()));
        let mut world = World::with([]);
        world.put(AT, &words);
        let got = region(&mut Guest::sole(&mut world.env), Va::new(AT));
        match got {
            Ok(covered) => prop_assert_eq!((size, covered), (32, Covered::Within(rects))),
            Err(halt) => prop_assert_eq!((size != 32, halt), (true, refused(D3d9Case::PresentRegion))),
        }
    }
}
