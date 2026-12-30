use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::*;
use crate::bbrush::{Modes, Sampling};
use crate::tests::{put as place, words as read};

/// 番地 1 は装置 7 の描画先、2 は色の並び、3 は装置 7 のビットマップ、4 は別の装置のビットマップ。
struct Objects;

impl Resources for Objects {
    fn target_device(&self, at: u32) -> Option<u32> {
        (at == 1).then_some(7)
    }

    fn bitmap_device(&self, at: u32) -> Option<u32> {
        match at {
            3 => Some(7),
            4 => Some(8),
            _ => None,
        }
    }

    fn collection(&self, at: u32) -> bool {
        at == 2
    }
}

struct World {
    memory: BTreeMap<u32, u8>,
}

fn world() -> World {
    World { memory: (0x100..0x180).map(|at| (at, 0xEE)).collect() }
}

impl World {
    fn maker(&mut self) -> Maker<'_> {
        Maker { resources: &Objects, guest: Guest::sole(&mut self.memory) }
    }
}

const TARGET: ComObject = ComObject(1);
const STOPS: ComObject = ComObject(2);
const NULL: Va = Va::new(0);
const FROM: Va = Va::new(0x100);
const LOOK: Va = Va::new(0x130);
const OUT: Va = Va::new(0x170);

/// 頼まれた物。止まるか、すぐ答えたら `None`。
fn kept(step: Made) -> Option<Kept> {
    match step {
        Ok(Step::Ask(Keeping { device: 7, kept }, _)) => Some(kept),
        _ => None,
    }
}

proptest! {
    #[test]
    fn brushes_keep_what_they_read(words in any::<[u32; 6]>(), look in any::<[u32; 7]>()) {
        let mut world = world();
        place(&mut world.memory, 0x100, &words);
        place(&mut world.memory, 0x130, &look);
        let reals = words.map(Real::from_bits);
        let [opacity, xx, xy, yx, yy, x, y] = look.map(Real::from_bits);
        let look = Look { opacity, matrix: [xx, xy, yx, yy, x, y] };
        let solid = kept(CreateSolidColorBrush::start(world.maker(), (TARGET, FROM, NULL, OUT)));
        let [r, g, b, a, c, d] = reals;
        prop_assert_eq!(solid, Some(Kept::Solid { look: Look::PLAIN, color: [r, g, b, a] }));
        let linear = kept(CreateLinearGradientBrush::start(world.maker(), (TARGET, FROM, LOOK, STOPS, OUT)));
        prop_assert_eq!(linear, Some(Kept::Linear { look, start: [r, g], end: [b, a], stops: 2 }));
        let radial = kept(CreateRadialGradientBrush::start(world.maker(), (TARGET, FROM, LOOK, STOPS, OUT)));
        prop_assert_eq!(radial, Some(Kept::Radial { look, center: [r, g], offset: [b, a], radius: [c, d], stops: 2 }));
        prop_assert!(CreateRadialGradientBrush::start(world.maker(), (TARGET, FROM, LOOK, ComObject(0), OUT)).is_err());
        prop_assert!(CreateLinearGradientBrush::start(world.maker(), (TARGET, FROM, LOOK, TARGET, OUT)).is_err());
        prop_assert!(CreateSolidColorBrush::start(world.maker(), (STOPS, FROM, NULL, OUT)).is_err());
        prop_assert!(CreateSolidColorBrush::start(world.maker(), (TARGET, NULL, NULL, OUT)).is_err());
    }

    #[test]
    fn bitmap_brushes_are_checked(across in 0u32..5, down in 0u32..5, sampling in 0u32..8, held in prop_oneof![Just(0u32), Just(3u32), Just(4u32)]) {
        let mut world = world();
        place(&mut world.memory, 0x100, &[across, down, sampling]);
        let modes = Modes { across, down, sampling };
        for by in [Sampling::Bitmap, Sampling::Interpolation] {
            let args = (TARGET, ComObject(held), FROM, NULL, OUT);
            let step = if by == Sampling::Bitmap {
                CreateBitmapBrush::start(world.maker(), args)
            } else {
                CreateContextBitmapBrush::start(world.maker(), args)
            };
            let failure = if held == 4 {
                Some(0x8899_0015)
            } else if modes.acceptable(by) {
                None
            } else {
                Some(0x8007_0057)
            };
            if let Some(failure) = failure {
                prop_assert_eq!(step, Ok(Step::Done(Answer::new(failure))));
                prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0]);
            } else {
                prop_assert_eq!(kept(step), Some(Kept::Bitmap(BitmapBrush { look: Look::PLAIN, modes, bitmap: held })));
            }
        }
        prop_assert!(CreateBitmapBrush::start(world.maker(), (TARGET, STOPS, NULL, NULL, OUT)).is_err());
    }

    #[test]
    fn layers_keep_their_size(size in any::<[u32; 2]>(), address in any::<u32>()) {
        let mut world = world();
        place(&mut world.memory, 0x100, &size);
        prop_assert_eq!(kept(CreateLayer::start(world.maker(), (TARGET, FROM, OUT))), Some(Kept::Layer(size.map(Real::from_bits))));
        prop_assert_eq!(kept(CreateLayer::start(world.maker(), (TARGET, NULL, OUT))), Some(Kept::Layer([Real::from_bits(0); 2])));
        prop_assert!(CreateLayer::start(world.maker(), (STOPS, NULL, OUT)).is_err());
        let Ok(Step::Ask(_, next)) = CreateLayer::start(world.maker(), (TARGET, NULL, OUT)) else { return Err(TestCaseError::fail("頼まない")) };
        prop_assert_eq!(CreateLayer::resume(world.maker(), next, address), Ok(Step::Done(Answer::new(0))));
        prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![address]);
    }
}
