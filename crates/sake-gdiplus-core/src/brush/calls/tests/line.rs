//! 線のグラデーションの筆の性質。

use sake_gdiplus_rules::line::{Line, mode_angle};
use sake_winapi::args::{Bool32, DataLength};

use super::*;
use crate::brush::calls::line::*;
use crate::brush::calls::line_set::*;

/// 作る関数 `made` が作った筆は、規則の `expected` と同じ。
fn check(world: &World, made: Result<Answer, Halt>, expected: Option<Line>) -> Result<(), TestCaseError> {
    if let Some(line) = expected {
        prop_assert_eq!(made, Ok(status(OK)));
        prop_assert_eq!(world.brush(GpBrush(world.told(OUT))), Some(&Brush::Line(line)));
    } else {
        prop_assert_eq!(made, Ok(status(Status::OutOfMemory)));
        prop_assert_eq!(world.told(OUT), 0);
    }
    Ok(())
}

/// 頂の場所と高さで混ぜ方を替える関数。
type Reshape = fn(State<'_>, (GpBrush, Real, Real)) -> Result<Answer, Halt>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_line_brush_is_made_as_the_rules_say(values: [i8; 4], colors: [u32; 2], mode in 0_u32..6, wrap in 0_u32..4, angle: i8, scalable: u32) {
        let mut world = World::new();
        let reals = values.map(|v| real(i16::from(v)));
        let whole = values.map(|v| i32::from(v).cast_unsigned());
        let bits = reals.map(Real::bits);
        let angle = real(i16::from(angle));
        prop_assert!(world.memory.put_words(BASE, &bits).is_some());
        prop_assert!(world.memory.put_words(BASE.wrapping_add(32), &whole).is_some());
        let points = Line::from_points([Point { x: reals[0], y: reals[1] }, Point { x: reals[2], y: reals[3] }], colors, wrap);
        let rect = |angled: Option<(Real, bool)>| angled.and_then(|angled| Line::angled(reals, angled, colors, wrap));
        let [first, last] = colors.map(Color);
        let (wrap_to, mode_to) = (EnumNumber(wrap), EnumNumber(mode));
        for at in [BASE, BASE.wrapping_add(32)] {
            let from = Va::new(at);
            let to = Va::new(at.wrapping_add(8));
            let made = if at == BASE { create_line_brush } else { create_line_brush_i };
            let made = made(world.state(true), (from, to, first, last, wrap_to, Va::new(OUT)));
            check(&world, made, points.clone())?;
            let by_mode = if at == BASE { create_line_brush_from_rect } else { create_line_brush_from_rect_i };
            let made = by_mode(world.state(true), (from, first, last, mode_to, wrap_to, Va::new(OUT)));
            check(&world, made, rect(mode_angle(mode).map(|angle| (angle, true))))?;
            let by_angle = if at == BASE { create_line_brush_from_rect_with_angle } else { create_line_brush_from_rect_with_angle_i };
            let made = by_angle(world.state(true), (from, first, last, angle, Bool32(scalable), wrap_to, Va::new(OUT)));
            check(&world, made, rect(Some((angle, scalable != 0))))?;
        }
        let out = Va::new(OUT);
        let from = Va::new(BASE);
        prop_assert_eq!(create_line_brush(world.state(false), (from, from, first, last, wrap_to, out)), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_line_brush(world.state(true), (Va::new(0), from, first, last, wrap_to, out)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_line_brush(world.state(true), (from, from, first, last, EnumNumber(4), out)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_line_brush_from_rect(world.state(true), (Va::new(0), first, last, mode_to, wrap_to, out)), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_line_brush_keeps_what_it_was_given(colors: [u32; 2], gamma: u32, wrap in 0_u32..7, x: i16, y: i16, angle: i16, append: bool, focus in 0_u32..=4, scale in 0_u32..=4, count in 0_u32..4) {
        let mut world = World::new();
        let Some(mut line) = Line::angled([real(1), real(2), real(3), real(4)], (Real::ZERO, false), [1, 2], 0) else { return Ok(()) };
        world.brushes.insert(7, Brush::Line(line.clone()));
        let brush = GpBrush(7);
        let out = Va::new(OUT);
        prop_assert_eq!(set_line_colors(world.state(true), (brush, Color(colors[0]), Color(colors[1]))), Ok(status(OK)));
        line.colors = colors;
        prop_assert_eq!(set_line_gamma_correction(world.state(true), (brush, Bool32(gamma))), Ok(status(OK)));
        line.gamma = gamma;
        let rewrapped = line.rewrap(wrap);
        prop_assert_eq!(set_line_wrap_mode(world.state(true), (brush, EnumNumber(wrap))), Ok(status(rewrapped.err().unwrap_or(OK))));
        prop_assert_eq!(get_line_colors(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!([world.told(OUT), world.told(OUT.wrapping_add(4))], colors);
        prop_assert_eq!(get_line_gamma_correction(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!(world.told(OUT), gamma);
        prop_assert_eq!(get_line_wrap_mode(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!(world.told(OUT), line.wrap);
        prop_assert_eq!(get_line_rect(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!([0, 4, 8, 12].map(|at| world.told(OUT.wrapping_add(at))), line.rect.map(Real::bits));
        prop_assert_eq!(get_line_rect_i(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!([0, 4, 8, 12].map(|at| world.told(OUT.wrapping_add(at))), line.rect.map(Real::to_int));

        let tenth = |value: u32| Real::from_int(value.cast_signed()) * Real::from_bits(0x3e80_0000);
        let setters: [(bool, Reshape); 2] = [(true, set_line_linear_blend), (false, set_line_sigma_blend)];
        for (linear, set) in setters {
            let (focus, scale) = (tenth(focus), tenth(scale));
            let expected = if linear { Blend::triangle(focus, scale) } else { Blend::sigma(focus, scale) };
            let answered = expected.as_ref().map_or_else(|status| *status, |_| OK);
            prop_assert_eq!(set(world.state(true), (brush, focus, scale)), Ok(status(answered)));
            if let Ok(blend) = expected { line.blend = blend; }
            prop_assert_eq!(get_line_blend_count(world.state(true), (brush, out)), Ok(status(OK)));
            prop_assert_eq!(usize::try_from(world.told(OUT)).ok(), Some(line.blend.count()));
        }
        let pairs = [(colors[0], Real::ZERO), (colors[1], Real::ONE), (0, Real::ONE)];
        prop_assert!(world.memory.put_words(BASE, &pairs.map(|p| p.0)).is_some());
        prop_assert!(world.memory.put_words(BASE.wrapping_add(32), &pairs.map(|p| p.1.bits())).is_some());
        let arguments = (brush, Va::new(BASE), Va::new(BASE.wrapping_add(32)), DataLength(count));
        let taken: Vec<(u32, Real)> = pairs.iter().copied().take(usize::try_from(count).unwrap_or(0)).collect();
        for preset in [false, true] {
            let expected = if count == 0 { Err(Status::InvalidParameter) } else if preset { Blend::of_colors(taken.clone()) } else { Blend::of_factor_words(taken.clone()) };
            let set = if preset { set_line_preset_blend } else { set_line_blend };
            prop_assert_eq!(set(world.state(true), arguments), Ok(status(expected.as_ref().map_or_else(|status| *status, |_| OK))));
            if let Ok(blend) = expected { line.blend = blend; }
            prop_assert_eq!(world.brush(brush), Some(&Brush::Line(line.clone())));
        }
        prop_assert_eq!(set_line_blend(world.state(true), (brush, Va::new(BASE), Va::new(0), DataLength(count))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_line_preset_blend(world.state(true), (brush, Va::new(BASE), Va::new(0), DataLength(count))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_line_preset_blend_count(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!(usize::try_from(world.told(OUT)).ok(), Some(line.blend.colors().map_or(0, <[_]>::len)));
        let room = DataLength(8);
        let places = Va::new(SECOND);
        if let Some(found) = line.blend.colors() {
            prop_assert_eq!(get_line_preset_blend(world.state(true), (brush, out, places, room)), Ok(status(OK)));
            for (index, (color, place)) in (0_u32..).zip(found) {
                prop_assert_eq!((world.told(OUT.wrapping_add(index.wrapping_mul(4))), world.told(SECOND.wrapping_add(index.wrapping_mul(4)))), (*color, place.bits()));
            }
            let len = u32::try_from(found.len()).unwrap_or(0);
            prop_assert_eq!(get_line_preset_blend(world.state(true), (brush, out, places, DataLength(len))), Ok(status(OK)));
            prop_assert_eq!(get_line_preset_blend(world.state(true), (brush, out, places, DataLength(len.saturating_sub(1)))), Ok(status(if len > 1 { Status::InsufficientBuffer } else { Status::InvalidParameter })));
            prop_assert_eq!(get_line_blend(world.state(true), (brush, out, places, DataLength(1))), Ok(status(Status::InsufficientBuffer)));
        } else {
            let expected = if line.blend.count() > 8 { Status::InsufficientBuffer } else { OK };
            prop_assert_eq!(get_line_blend(world.state(true), (brush, out, places, room)), Ok(status(expected)));
            prop_assert_eq!(get_line_preset_blend(world.state(true), (brush, out, places, room)), Ok(status(Status::GenericError)));
        }
        prop_assert_eq!(get_line_blend(world.state(true), (brush, out, places, DataLength(0))), Ok(status(Status::InvalidParameter)));

        let (number, placed) = order(append);
        let (x, y, angle) = (real(x), real(y), real(angle));
        let mut expected = line.matrix;
        prop_assert_eq!(translate_line_transform(world.state(true), (brush, x, y, number)), Ok(status(OK)));
        expected = expected.translated(x, y, placed);
        prop_assert_eq!(scale_line_transform(world.state(true), (brush, x, y, number)), Ok(status(OK)));
        expected = expected.scaled(x, y, placed);
        prop_assert_eq!(rotate_line_transform(world.state(true), (brush, angle, number)), Ok(status(OK)));
        expected = expected.rotated(angle, placed);
        let target = world.matrix(Matrix::IDENTITY);
        prop_assert_eq!(get_line_transform(world.state(true), (brush, target)), Ok(status(OK)));
        prop_assert!(world.matrices.get(&target.0).is_some_and(|found| found.equals(&expected)));
        let given = Matrix::of([x, Real::ZERO, Real::ZERO, y, angle, Real::ONE]);
        let by = world.matrix(given);
        let turned = given.inverted().is_some();
        let answered = status(if turned { OK } else { Status::InvalidParameter });
        prop_assert_eq!(multiply_line_transform(world.state(true), (brush, by, number)), Ok(answered));
        if turned { expected = expected.multiplied(&given, placed); }
        prop_assert!(matches!(world.brush(brush), Some(Brush::Line(found)) if found.matrix.equals(&expected)));
        prop_assert_eq!(set_line_transform(world.state(true), (brush, by)), Ok(answered));
        if turned { expected = given; }
        prop_assert!(matches!(world.brush(brush), Some(Brush::Line(found)) if found.matrix.equals(&expected)));
        prop_assert_eq!(reset_line_transform(world.state(true), (brush,)), Ok(status(OK)));
        prop_assert!(matches!(world.brush(brush), Some(Brush::Line(found)) if found.matrix.equals(&Matrix::IDENTITY)));
    }
}
