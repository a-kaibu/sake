use proptest::prelude::*;
use sake_ordered::BTreeMap;

use sake_vector::stroke::{Stroke, Transformed, acceptable};
use sake_winapi::args::{DataLength, EnumNumber, Flags, Span};

use super::*;
use crate::bbrush::{Modes, Sampling};
use crate::stops::{self, Asked, Rejected, described, LegacyAsked, legacy_acceptable};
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

    fn device_factory(&self, at: u32) -> Option<u32> {
        (at == 9).then_some(11)
    }

    fn collection(&self, at: u32) -> bool {
        at == 2
    }

    fn target_dots(&self, at: u32) -> Option<[Real; 2]> {
        (at == 1).then_some([Real::from_int(96); 2])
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

/// 番地 1 は工場、5 は工場 1 の図形、6 は別の工場の図形。
struct Geometries;

impl Factories for Geometries {
    fn is_factory(&self, at: u32) -> bool {
        at == 1
    }

    fn geometry_factory(&self, at: u32) -> Option<u32> {
        match at {
            5 => Some(1),
            6 => Some(9),
            _ => None,
        }
    }
}

impl World {
    fn shaper(&mut self) -> Shaper<'_> {
        Shaper { factories: &Geometries, guest: Guest::sole(&mut self.memory) }
    }
}

const FACTORY: ComObject = ComObject(1);

/// 頼まれた図形。止まるか、すぐ答えたら `None`。
fn shape(step: Built<Building>) -> Option<Shape> {
    match step {
        Ok(Step::Ask(Building { factory: 1, shape }, _)) => Some(shape),
        _ => None,
    }
}

fn answered(step: Built<Building>, failure: u32) -> bool {
    step == Ok(Step::Done(Answer::new(failure)))
}

proptest! {
    #[test]
    fn shapes_keep_their_values(values in any::<[u32; 6]>(), address in any::<u32>()) {
        let mut world = world();
        place(&mut world.memory, 0x100, &values);
        let reals = values.map(Real::from_bits);
        let [a, b, c, d, _, _] = reals;
        prop_assert_eq!(shape(CreateRectangleGeometry::start(world.shaper(), (FACTORY, FROM, OUT))), Some(Shape::Rectangle([a, b, c, d])));
        prop_assert_eq!(shape(CreateRoundedRectangleGeometry::start(world.shaper(), (FACTORY, FROM, OUT))), Some(Shape::Rounded(reals)));
        prop_assert_eq!(shape(CreateEllipseGeometry::start(world.shaper(), (FACTORY, FROM, OUT))), Some(Shape::Ellipse([a, b, c, d])));
        prop_assert!(CreateRectangleGeometry::start(world.shaper(), (TARGET, NULL, OUT)).is_err());
        prop_assert!(CreateRectangleGeometry::start(world.shaper(), (STOPS, FROM, OUT)).is_err());
        let Ok(Step::Ask(_, next)) = CreateEllipseGeometry::start(world.shaper(), (FACTORY, FROM, OUT)) else { return Err(TestCaseError::fail("頼まない")) };
        prop_assert_eq!(CreateEllipseGeometry::resume(world.shaper(), next, address), Ok(Step::Done(Answer::new(0))));
        prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![address]);
    }

    #[test]
    fn groups_and_transforms_are_checked(mode in 0u32..4, second in prop_oneof![Just(5u32), Just(6u32)], matrix in any::<[u32; 6]>()) {
        let mut world = world();
        place(&mut world.memory, 0x100, &[5, second]);
        let group = CreateGeometryGroup::start(world.shaper(), (FACTORY, EnumNumber(mode), FROM, DataLength(2), OUT));
        if mode > 1 {
            prop_assert!(answered(group, 0x8007_0057));
        } else if second == 6 {
            prop_assert!(answered(group, 0x8899_0012));
        } else {
            prop_assert_eq!(shape(group), Some(Shape::Group { mode, sources: vec![5, 5] }));
        }
        place(&mut world.memory, 0x100, &matrix);
        let transformed = CreateTransformedGeometry::start(world.shaper(), (FACTORY, ComObject(second), FROM, OUT));
        if second == 6 {
            prop_assert!(answered(transformed, 0x8899_0012));
            prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0]);
        } else {
            prop_assert_eq!(shape(transformed), Some(Shape::Transformed(5, matrix.map(Real::from_bits))));
        }
        prop_assert!(CreateTransformedGeometry::start(world.shaper(), (FACTORY, TARGET, FROM, OUT)).is_err());
        prop_assert_eq!(shape(CreatePathGeometry::start(world.shaper(), (FACTORY, OUT))), Some(Shape::Path));
        prop_assert!(CreatePathGeometry::start(world.shaper(), (FACTORY, NULL)).is_err());
    }

    #[test]
    fn stroke_styles_are_checked(cap in 0u32..5, style in 0u32..7, transform in 0u32..4, dashes in any::<[u32; 2]>()) {
        let mut world = world();
        let properties = [cap, 0, 0, 0, 0x4120_0000, style, 0];
        place(&mut world.memory, 0x100, &properties);
        place(&mut world.memory, 0x11C, &[transform]);
        place(&mut world.memory, 0x140, &dashes);
        let from = if style == 5 { Va::new(0x140) } else { NULL };
        let count = if style == 5 { 2 } else { 0 };
        let args = (FACTORY, FROM, from, DataLength(count), OUT);
        let custom: Vec<u32> = if style == 5 { dashes.to_vec() } else { Vec::new() };
        let plain = CreateStrokeStyle::start(world.shaper(), args);
        if acceptable(properties, style == 5, count) {
            prop_assert_eq!(shape(plain), Some(Shape::Stroke(Stroke::new(properties, custom.clone()))));
        } else {
            prop_assert!(answered(plain, 0x8007_0057));
        }
        let fixed = CreateStrokeStyle1::start(world.shaper(), args);
        match Transformed::of(transform).filter(|_| acceptable(properties, style == 5, count)) {
            Some(kind) => prop_assert_eq!(shape(fixed), Some(Shape::Stroke(Stroke { transform: kind, ..Stroke::new(properties, custom) }))),
            None => prop_assert!(answered(fixed, 0x8007_0057)),
        }
    }
}

proptest! {
    #[test]
    fn stop_collections_are_checked(count in 0u32..3, gamma in 0u32..3, extend in 0u32..4, stop in any::<[u32; 5]>()) {
        let mut world = world();
        place(&mut world.memory, 0x100, &stop);
        place(&mut world.memory, 0x114, &stop);
        let args = (TARGET, FROM, DataLength(count), EnumNumber(gamma), EnumNumber(extend), OUT);
        let step = CreateStopCollection::start(world.maker(), args);
        if legacy_acceptable(LegacyAsked { count, gamma, extend }) {
            let made = stops::Made::Legacy { linear: gamma == 1 };
            prop_assert_eq!(kept(step), Some(Kept::Stops { stops: (0..count).map(|_| stop).collect(), made, extend }));
        } else {
            prop_assert_eq!(step, Ok(Step::Done(Answer::new(0x8007_0057))));
            prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0]);
        }
        let pre = EnumNumber(gamma);
        let asked = Asked { count, pre: gamma, post: gamma, precision: extend, extend, mode: gamma };
        let step = CreateContextStopCollection::start(world.maker(), (TARGET, FROM, DataLength(count), pre, pre, EnumNumber(extend), EnumNumber(extend), pre, OUT));
        match described(asked) {
            Ok(held) => prop_assert_eq!(kept(step), Some(Kept::Stops { stops: (0..count).map(|_| stop).collect(), made: stops::Made::Context(held), extend })),
            Err(Rejected::Argument) => prop_assert_eq!(step, Ok(Step::Done(Answer::new(0x8007_0057)))),
            Err(Rejected::Precision) => prop_assert_eq!(step, Ok(Step::Done(Answer::new(0x8899_000A)))),
        }
    }

    #[test]
    fn contexts_belong_to_the_device(options in 0u32..6) {
        let mut world = world();
        let step = CreateDeviceContext::start(world.maker(), (ComObject(9), Flags(options), OUT));
        if options < 4 {
            let asked = match step { Ok(Step::Ask(asked, _)) => Some(asked), _ => None };
            prop_assert_eq!(asked, Some(Keeping { device: 9, kept: Kept::Context { factory: 11 } }));
        } else {
            prop_assert!(step.is_err());
        }
        prop_assert!(CreateDeviceContext::start(world.maker(), (TARGET, Flags(0), OUT)).is_err());
    }

    #[test]
    fn bitmaps_are_checked_and_copied(width in 1u32..4, height in 1u32..4, copied in any::<bool>(), alpha in 0u32..6) {
        let mut world = world();
        // B8G8R8A8_UNORM と透けの扱いと、点の数 0。
        place(&mut world.memory, 0x100, &[87, alpha, 0, 0]);
        let from = if copied { Va::new(0x130) } else { NULL };
        let asked = |pitch| (TARGET, Span(width), Span(height), from, DataLength(pitch), FROM, OUT);
        match CreateBitmap::start(world.maker(), asked(16)) {
            Ok(Step::Ask(Keeping { device, kept: Kept::Pixels { image, dots } }, next)) => {
                prop_assert_eq!(device, 7);
                prop_assert_eq!(image.pixels(), [width, height]);
                prop_assert_eq!(dots, [Real::from_int(96); 2]);
                let done = CreateBitmap::resume(world.maker(), next, 0x55);
                prop_assert_eq!(done, Ok(Step::Done(Answer::new(S_OK))));
                prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0x55]);
            }
            Ok(Step::Done(answer)) => {
                prop_assert_ne!(answer.value, S_OK);
                prop_assert_eq!(read(&mut world.memory, 0x170, 1), vec![0]);
            }
            Ok(Step::Ask(..)) => prop_assert!(false),
            Err(_) => {}
        }
        if copied {
            let empty = CreateBitmap::start(world.maker(), asked(0));
            prop_assert!(!matches!(empty, Ok(Step::Ask(..))));
        }
        let missing = (ComObject(2), Span(width), Span(height), NULL, DataLength(0), FROM, OUT);
        let missing = CreateBitmap::start(world.maker(), missing);
        prop_assert!(missing.is_err());
    }
}
