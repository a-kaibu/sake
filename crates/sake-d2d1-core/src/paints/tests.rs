use sake_vector::blend;
use sake_vector::figure::Outline;
use sake_winapi::args::{ComObject, Hbitmap};
use crate::lists::{List, Lists};
use sake_vector::image::Pixel;
use proptest::prelude::*;
use sake_winapi::args::EnumNumber;
use sake_ordered::BTreeMap;
use sake_vector::form::{Format, PREMULTIPLIED};
use sake_vector::paint::Source;
use sake_vector::picture::{Drawing, Extend};

use super::*;
use crate::References;
use crate::canvases::{Place, Target};
use crate::tests::put;

pub(crate) const TARGET: ComObject = ComObject(1);
const LAYER: ComObject = ComObject(2);
pub(crate) const BRUSH: ComObject = ComObject(3);
const FOREIGN: ComObject = ComObject(4);
const FAULTY: ComObject = ComObject(5);
const SHAPE: ComObject = ComObject(6);
const ELSEWHERE: ComObject = ComObject(7);
const OPEN: ComObject = ComObject(8);
const STYLE: ComObject = ComObject(9);
pub(crate) const WRITER: ComObject = ComObject(11);
const RECT: Va = Va::new(0x100);
const NONE: Va = Va::new(0);
const ANSWER: Result<Answer, Halt> = Ok(Answer::new(0));
/// 描けないブラシの覚える誤り。
const FAULT: u32 = 0x8898_2F80;

/// 番地 1 は工場 1 の描画先。物の装置は 4 だけが違う。
pub(crate) struct World {
    pub(crate) target: Target,
    /// ブラシの番地 3 は、描く源のビットマップとしても引ける。
    image: Image,
    /// 増やした参照の番地。
    added: Vec<u32>,
}

impl References for World {
    fn add_ref(&mut self, at: u32) -> Result<u32, Halt> {
        self.added.push(at);
        Ok(1)
    }
}

impl Targets for World {
    fn drawn(&mut self, at: u32) -> Option<&mut Target> {
        (at == TARGET.0).then_some(&mut self.target)
    }
}

impl Lists for World {
    fn list(&mut self, _at: u32) -> Option<&mut List> {
        None
    }

    fn unpin(&mut self, _at: u32) {}
}

impl Painting for World {
    fn colored(&self, brush: u32) -> Result<Pixel, D2d1Case> {
        if brush == BRUSH.0 { Ok(blend::solid([Real::ONE; 4], Real::ONE)) } else { Err(D2d1Case::UnmeasuredList) }
    }

    fn device_of(&self, at: u32) -> Option<u32> {
        (1..=5).contains(&at).then_some(if at == FOREIGN.0 { 11 } else { 10 })
    }

    fn brush_fault(&self, brush: u32) -> Result<Option<u32>, D2d1Case> {
        Ok((brush == FAULTY.0).then_some(FAULT))
    }

    fn figure(&self, at: u32) -> Result<(u32, Option<Figure>), D2d1Case> {
        let figure = Figure::of(Outline::rectangle([Real::ZERO, Real::ZERO, Real::from_int(8), Real::from_int(8)]));
        match at {
            6 => Ok((1, Some(figure))),
            7 => Ok((2, Some(figure))),
            8 => Ok((1, None)),
            _ => Err(D2d1Case::NotObject),
        }
    }

    fn stroke(&self, at: u32) -> Result<(u32, Stroke), D2d1Case> {
        match at {
            9 => Ok((1, Stroke::new([0; 7], Vec::new()))),
            10 => Ok((2, Stroke::new([0; 7], Vec::new()))),
            _ => Err(D2d1Case::NotObject),
        }
    }

    fn inked(&self, brush: u32, _canvas: &Canvas, placed: Vec<Placed>) -> Result<Vec<Step>, D2d1Case> {
        if brush != BRUSH.0 {
            return Err(D2d1Case::NotObject);
        }
        Ok(placed.into_iter().map(|placed| Step::Fill(placed, Box::new(Source::Solid(blend::solid([Real::ONE; 4], Real::ONE))))).collect())
    }

    fn pictured(&self, bitmap: u32) -> Result<(&Image, [Real; 2]), D2d1Case> {
        if bitmap != BRUSH.0 {
            return Err(D2d1Case::NotObject);
        }
        Ok((&self.image, [Real::ONE; 2]))
    }

    fn layer(&self, at: u32) -> Result<(), D2d1Case> {
        if at == LAYER.0 { Ok(()) } else { Err(D2d1Case::NotObject) }
    }

    fn renderer(&self, at: u32) -> Result<Renderer, D2d1Case> {
        if at == WRITER.0 { Ok(Renderer { target: TARGET.0, brush: BRUSH.0 }) } else { Err(D2d1Case::NotObject) }
    }

    fn flat(&self, brush: u32) -> Result<[Real; 2], D2d1Case> {
        if brush == BRUSH.0 { Ok([Real::ONE; 2]) } else { Err(D2d1Case::UnmeasuredLayer) }
    }
}

/// 描き始めたなら `begun`。
pub(crate) fn world(begun: bool) -> (World, BTreeMap<u32, u8>) {
    let format = Format { code: 87, alpha: PREMULTIPLIED };
    let mut target = Target::new(1, Place::Bitmap(2), ([64, 64], format), [Real::from_int(96); 2]);
    if begun {
        target.scene.begin(target.state.tags);
    }
    let mut memory: BTreeMap<u32, u8> = (0x100..0x118).map(|at| (at, 0)).collect();
    // 左上 (0, 0)、右下 (8, 8)、角の半径 (2, 2)。楕円では中心と半径。
    put(&mut memory, 0x100, &[0, 0, 0x4100_0000, 0x4100_0000, 0x4000_0000, 0x4000_0000]);
    (World { target, image: Image::new([8, 8], format).unwrap(), added: Vec::new() }, memory)
}

pub(crate) fn painter<'a>(world: &'a mut World, memory: &'a mut BTreeMap<u32, u8>) -> Painter<'a> {
    Painter { painting: world, guest: Guest::sole(memory) }
}

fn fault(world: &World) -> Option<u32> {
    world.target.scene.fault().map(|fault| fault.code)
}

fn real(value: u8) -> Real {
    Real::from_int(i32::from(value))
}

proptest! {
    #[test]
    fn clearing_and_filling_queue_steps(begun in any::<bool>(), brush in prop::sample::select(vec![BRUSH, ComObject(1), ComObject(2)])) {
        type Fill = fn(Painter<'_>, (ComObject, Va, ComObject)) -> Result<Answer, Halt>;
        let fills: [Fill; 3] = [fill_rectangle, fill_rounded_rectangle, fill_ellipse];
        for filled in fills {
            let (mut world, mut memory) = world(begun);
            let answer = filled(painter(&mut world, &mut memory), (TARGET, RECT, brush));
            prop_assert_eq!(answer.is_ok(), !begun || brush == BRUSH);
            prop_assert_eq!(world.target.queue.pending(), begun && brush == BRUSH);
            prop_assert_eq!(fault(&world).is_some(), !begun);
            prop_assert!(filled(painter(&mut world, &mut memory), (TARGET, NONE, brush)).is_err());
        }
        let (mut world, mut memory) = world(begun);
        prop_assert_eq!(clear(painter(&mut world, &mut memory), (TARGET, NONE)), ANSWER);
        prop_assert_eq!(world.target.queue.pending(), begun);
        prop_assert!(clear(painter(&mut world, &mut memory), (ComObject(2), RECT)).is_err());
        prop_assert!(canvas_of(&mut world, TARGET.0).is_ok());
        prop_assert!(canvas_of(&mut world, 2).is_err());
        prop_assert!(queued(&mut world, 2, []).is_err());
        prop_assert_eq!(queued(&mut world, TARGET.0, []), Ok(()));
    }

    #[test]
    fn drawing_outside_a_frame_or_with_foreign_things_is_recorded(begun in any::<bool>(), used in prop::sample::select(vec![BRUSH, FOREIGN, FAULTY])) {
        let (mut world, _) = world(begun);
        prop_assert_eq!(ready(&mut world, TARGET.0, Some(used.0)), Ok(begun && used == BRUSH));
        let expected = match used {
            _ if !begun => Some(WRONG_STATE),
            FOREIGN => Some(WRONG_DOMAIN),
            FAULTY => Some(FAULT),
            _ => None,
        };
        prop_assert_eq!(fault(&world), expected);
        prop_assert_eq!(ready(&mut world, 2, None), Err(D2d1Case::NotObject));
        prop_assert_eq!(ready(&mut world, TARGET.0, Some(12)), Err(D2d1Case::NotObject));
    }

    #[test]
    fn foreign_and_open_shapes_are_recorded(shape in prop::sample::select(vec![SHAPE, ELSEWHERE, OPEN]), mask in 0u32..2) {
        let expected = match shape {
            SHAPE => None,
            ELSEWHERE => Some(WRONG_FACTORY),
            _ => Some(WRONG_STATE),
        };
        let (mut held, _) = world(true);
        prop_assert_eq!(drawable_shape(&mut held, Shaped { target: TARGET.0, geometry: shape.0 }).map(|figure| figure.is_some()), Ok(shape == SHAPE));
        prop_assert_eq!(fault(&held), expected);
        let unknown = drawable_shape(&mut held, Shaped { target: TARGET.0, geometry: 2 });
        prop_assert!(unknown.is_err());

        let (mut filled, mut memory) = world(true);
        prop_assert_eq!(fill_geometry(painter(&mut filled, &mut memory), (TARGET, shape, BRUSH, Hbitmap(mask))), ANSWER);
        prop_assert_eq!(filled.target.queue.pending(), mask == 0 && shape == SHAPE);
        prop_assert_eq!(fault(&filled), if mask == 0 { expected } else { Some(INCOMPATIBLE_BRUSHES) });

        let (mut outlined, mut memory) = world(true);
        prop_assert_eq!(draw_geometry(painter(&mut outlined, &mut memory), (TARGET, shape, BRUSH, Real::ONE, ComObject(0))), ANSWER);
        prop_assert_eq!(outlined.target.queue.pending(), shape == SHAPE);
        prop_assert_eq!(fault(&outlined), expected);
    }

    #[test]
    fn outlines_queue_steps(width in 1u8..4, style in prop::sample::select(vec![0u32, STYLE.0, 10]), begun in any::<bool>()) {
        type Edge = fn(Painter<'_>, (ComObject, Va, ComObject, Real, ComObject)) -> Result<Answer, Halt>;
        let drawn = begun && style != 10;
        let edges: [Edge; 3] = [draw_rectangle, draw_rounded_rectangle, draw_ellipse];
        for edged in edges {
            let (mut world, mut memory) = world(begun);
            prop_assert_eq!(edged(painter(&mut world, &mut memory), (TARGET, RECT, BRUSH, real(width), ComObject(style))), ANSWER);
            prop_assert_eq!(world.target.queue.pending(), drawn);
            prop_assert_eq!(fault(&world).is_some(), !drawn);
            prop_assert!(edged(painter(&mut world, &mut memory), (TARGET, NONE, BRUSH, real(width), ComObject(style))).is_err());
        }
        let (mut world, mut memory) = world(begun);
        let line = (TARGET, Real::ZERO, Real::ZERO, real(8), real(8), BRUSH, real(width), ComObject(style));
        prop_assert_eq!(draw_line(painter(&mut world, &mut memory), line), ANSWER);
        prop_assert_eq!(world.target.queue.pending(), drawn);
    }

    #[test]
    fn bitmaps_and_images_queue_steps(begun in any::<bool>(), sampling in 0u32..7, composite in 0u32..2) {
        let shown = (TARGET, BRUSH, NONE, Real::ONE, EnumNumber(sampling), NONE);
        let drawn = begun && sampling <= 1;
        let (mut held, mut memory) = world(begun);
        prop_assert_eq!(draw_bitmap(painter(&mut held, &mut memory), shown), ANSWER);
        prop_assert_eq!(held.target.queue.pending(), drawn);
        prop_assert_eq!(fault(&held).is_some(), !drawn);

        let (mut held, mut memory) = world(begun);
        let asked = (TARGET, BRUSH, RECT, Real::ONE, EnumNumber(sampling), RECT, NONE);
        // 置く所と元の所が同じ大きさなので、多点の線形 (3) と知らない番号だけを断る。
        prop_assert_eq!(draw_interpolated_bitmap(painter(&mut held, &mut memory), asked).is_ok(), sampling <= 2 || sampling == 4 || sampling == 5);
        let viewed = (TARGET, BRUSH, RECT, Real::ONE, EnumNumber(0), RECT, RECT);
        prop_assert!(draw_interpolated_bitmap(painter(&mut held, &mut memory), viewed).is_err());

        let (mut held, mut memory) = world(begun);
        let image = (TARGET, BRUSH, NONE, NONE, EnumNumber(0), EnumNumber(composite));
        prop_assert_eq!(draw_image(painter(&mut held, &mut memory), image), ANSWER);
        prop_assert_eq!(held.target.queue.pending(), begun);

        let (mut held, mut memory) = world(begun);
        if begun {
            prop_assert!(held.target.scene.push_layer(1, held.target.state.tags));
        }
        prop_assert_eq!(pop_layer(painter(&mut held, &mut memory), (TARGET,)), ANSWER);
        prop_assert_eq!(held.target.scene.depth(), 0);
        prop_assert_eq!(held.target.queue.pending(), begun);

        let canvas = canvas_of(&mut held, TARGET.0).unwrap();
        let drawing = Drawing { image: held.image.clone(), scale: [Real::ONE; 2], opacity: Real::ONE, linear: false, opaque: false, extend: [Extend::Clamp; 2] };
        prop_assert!(spread(&canvas, drawing, None, None).unwrap().is_some());
    }

    #[test]
    fn layers_are_pushed_and_held(begun in any::<bool>(), layer in prop::sample::select(vec![0u32, LAYER.0]), brush in prop::sample::select(vec![0u32, BRUSH.0, 1]), options in 0u32..3) {
        let (mut world, mut memory) = world(begun);
        let identity = 0x3F80_0000;
        let words = [0, 0, 0x4100_0000, 0x4100_0000, 0, 0, identity, 0, 0, identity, 0, 0, identity, brush, options];
        memory.extend((0x200..0x23C).map(|at| (at, 0)));
        put(&mut memory, 0x200, &words);
        let answer = push_layer(painter(&mut world, &mut memory), (TARGET, Va::new(0x200), ComObject(layer)));
        let pushed = begun && options <= 1 && brush != 1;
        prop_assert_eq!(answer.is_ok(), !begun || options > 1 || brush != 1);
        prop_assert_eq!(world.target.scene.depth() == 1, pushed);
        let held = if pushed && layer == LAYER.0 { vec![layer; 2] } else { Vec::new() };
        prop_assert_eq!(&world.added, &held);
        prop_assert_eq!(&world.target.held, &held);
        let unknown = push_layer(painter(&mut world, &mut memory), (TARGET, Va::new(0x200), ComObject(6)));
        prop_assert!(unknown.is_err());
    }

    #[test]
    fn rules_are_filled(thickness in 1u8..4, measuring in 0u32..3, direction in 0u32..2) {
        let (mut world, mut memory) = world(true);
        let thick = real(thickness).bits();
        memory.extend((0x300..0x320).map(|at| (at, 0)));
        let at = Va::new(0x300);
        put(&mut memory, 0x300, &[real(8).bits(), thick, 0, 0, direction, 0, 0, measuring]);
        let line = (WRITER, NONE, Real::ZERO, real(4), at, ComObject(0));
        prop_assert_eq!(draw_underline(painter(&mut world, &mut memory), line).is_ok(), direction == 0);
        prop_assert_eq!(world.target.queue.pending(), direction == 0);
        put(&mut memory, 0x300, &[real(8).bits(), thick, 0, direction, 0, 0, measuring]);
        prop_assert_eq!(draw_strikethrough(painter(&mut world, &mut memory), line).is_ok(), direction == 0);
        let effect = (WRITER, NONE, Real::ZERO, real(4), at, ComObject(1));
        prop_assert!(draw_underline(painter(&mut world, &mut memory), effect).is_err());
        let missing = (WRITER, NONE, Real::ZERO, real(4), NONE, ComObject(0));
        prop_assert!(draw_strikethrough(painter(&mut world, &mut memory), missing).is_err());
    }
}
