//! 一色と網かけの筆、絵の筆の性質。

use sake_winapi::portable::HandleOut;
use sake_gdiplus_rules::brush::{Image, Texture};

use super::*;
use crate::brush::calls::solid::*;
use crate::brush::calls::texture::*;

/// 一つの答えを書く関数。
type Ask = fn(State<'_>, (GpBrush, Va)) -> Result<Answer, Halt>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_solid_or_hatch_brush_answers_what_it_was_given(color: u32, other: u32, style in 0_u32..60, fore: u32, back: u32) {
        let mut world = World::new();
        prop_assert_eq!(create_solid_fill(world.state(false), (Color(color), HandleOut::narrow(Va::new(OUT)))), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_hatch_brush(world.state(true), (EnumNumber(style), Color(fore), Color(back), HandleOut::narrow(Va::new(0)))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_solid_fill(world.state(true), (Color(color), HandleOut::narrow(Va::new(OUT)))), Ok(status(OK)));
        let solid = GpBrush(world.told(OUT));
        let asks: [(Ask, u32); 5] = [(get_brush_type, 0), (get_solid_fill_color, color), (get_hatch_style, 0), (get_hatch_foreground_color, 0xff00_0000), (get_hatch_background_color, 0xff00_0000)];
        for (ask, expected) in asks {
            prop_assert_eq!(ask(world.state(true), (solid, Va::new(SECOND))), Ok(status(OK)));
            prop_assert_eq!(world.told(SECOND), expected);
            prop_assert_eq!(ask(world.state(true), (GpBrush(0), Va::new(SECOND))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(ask(world.state(true), (solid, Va::new(0))), Ok(status(Status::InvalidParameter)));
        }
        let made = create_hatch_brush(world.state(true), (EnumNumber(style), Color(fore), Color(back), HandleOut::narrow(Va::new(OUT))));
        if style > 52 {
            prop_assert_eq!(made, Ok(status(Status::InvalidParameter)));
            return Ok(());
        }
        prop_assert_eq!(made, Ok(status(OK)));
        let hatch = GpBrush(world.told(OUT));
        let asks: [(Ask, u32); 5] = [(get_brush_type, 1), (get_solid_fill_color, 1), (get_hatch_style, style), (get_hatch_foreground_color, fore), (get_hatch_background_color, back)];
        for (ask, expected) in asks {
            prop_assert_eq!(ask(world.state(true), (hatch, Va::new(SECOND))), Ok(status(OK)));
            prop_assert_eq!(world.told(SECOND), expected);
        }
        prop_assert_eq!(set_solid_fill_color(world.state(true), (hatch, Color(other))), Ok(status(OK)));
        prop_assert_eq!(get_solid_fill_color(world.state(true), (hatch, Va::new(SECOND))), Ok(status(OK)));
        prop_assert_eq!(world.told(SECOND), other);
        prop_assert_eq!(get_hatch_foreground_color(world.state(true), (hatch, Va::new(SECOND))), Ok(status(OK)));
        prop_assert_eq!(world.told(SECOND), fore);
        prop_assert_eq!(set_solid_fill_color(world.state(true), (GpBrush(0), Color(other))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_texture_brush_turns_and_wraps(wrap in 0_u32..8, x: i16, y: i16, angle: i16, append: bool) {
        let mut world = World::new();
        let held = Texture { image: Image::of(1), wrap: 0, matrix: Matrix::IDENTITY };
        world.brushes.insert(7, Brush::Texture(held.clone()));
        let brush = GpBrush(7);
        prop_assert_eq!(set_texture_wrap_mode(world.state(true), (brush, EnumNumber(wrap))), Ok(status(OK)));
        let kept = if wrap <= 4 { wrap } else { 0 };
        prop_assert_eq!(get_texture_wrap_mode(world.state(true), (brush, Va::new(OUT))), Ok(status(OK)));
        prop_assert_eq!(world.told(OUT), kept);
        let (number, placed) = order(append);
        let (x, y, angle) = (real(x), real(y), real(angle));
        let mut expected = Matrix::IDENTITY;
        prop_assert_eq!(translate_texture_transform(world.state(true), (brush, x, y, number)), Ok(status(OK)));
        expected = expected.translated(x, y, placed);
        prop_assert_eq!(scale_texture_transform(world.state(true), (brush, x, y, number)), Ok(status(OK)));
        expected = expected.scaled(x, y, placed);
        prop_assert_eq!(rotate_texture_transform(world.state(true), (brush, angle, number)), Ok(status(OK)));
        expected = expected.rotated(angle, placed);
        let out = world.matrix(Matrix::IDENTITY);
        prop_assert_eq!(get_texture_transform(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert!(world.matrices.get(&out.0).is_some_and(|found| found.equals(&expected)));
        let given = Matrix::of([x, Real::ZERO, Real::ZERO, y, angle, Real::ONE]);
        let by = world.matrix(given);
        let turned = given.inverted().is_some();
        let answered = status(if turned { OK } else { Status::InvalidParameter });
        prop_assert_eq!(multiply_texture_transform(world.state(true), (brush, by, number)), Ok(answered));
        if turned { expected = expected.multiplied(&given, placed); }
        prop_assert!(matches!(world.brush(brush), Some(Brush::Texture(found)) if found.matrix.equals(&expected)));
        prop_assert_eq!(set_texture_transform(world.state(true), (brush, by)), Ok(answered));
        if turned { expected = given; }
        prop_assert!(matches!(world.brush(brush), Some(Brush::Texture(found)) if found.matrix.equals(&expected)));
        prop_assert_eq!(reset_texture_transform(world.state(true), (brush,)), Ok(status(OK)));
        prop_assert!(matches!(world.brush(brush), Some(Brush::Texture(found)) if found.matrix.equals(&Matrix::IDENTITY)));
    }
}
