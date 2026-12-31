//! 道のグラデーションの筆の性質。

use sake_gdiplus_rules::path_gradient::{CLAMP, Fresh, PathGradient};
use sake_winapi::args::{Bool32, DataLength, GpPath};

use super::*;
use crate::brush::calls::gradient::*;
use crate::brush::calls::gradient_get::*;
use crate::brush::calls::gradient_set::*;

/// 三角形の頂点。
fn corners(values: [i8; 6]) -> [Point; 3] {
    let v = values.map(|v| real(i16::from(v)));
    [Point { x: v[0], y: v[1] }, Point { x: v[2], y: v[3] }, Point { x: v[4], y: v[5] }]
}

/// 頂の場所と高さで混ぜ方を替える関数。
type Reshape = fn(State<'_>, (GpBrush, Real, Real)) -> Result<Answer, Halt>;

/// 二つまでの値を書く関数。
type Ask = fn(State<'_>, (GpBrush, Va)) -> Result<Answer, Halt>;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_gradient_is_made_around_points_or_a_path(values: [i8; 6], wrap in 0_u32..6) {
        let mut world = World::new();
        let points = corners(values);
        let bits: Vec<u32> = points.iter().flat_map(|p| [p.x.bits(), p.y.bits()]).collect();
        let whole = values.map(|v| i32::from(v).cast_unsigned());
        prop_assert!(world.memory.put_words(BASE, &bits).is_some());
        prop_assert!(world.memory.put_words(BASE.wrapping_add(32), &whole).is_some());
        let around = |color: u32, wrap: u32| PathGradient::around(&points, Fresh { color, wrap }).map(|brush| brush.outlined(points.to_vec()));
        let made = |world: &World, answered: Result<Answer, Halt>, expected: Option<PathGradient>| {
            let wanted = if expected.is_some() { OK } else { Status::OutOfMemory };
            let found = world.brush(GpBrush(world.told(OUT))).cloned();
            answered == Ok(status(wanted)) && found == expected.map(Brush::PathGradient)
        };
        let (count, mode, out) = (DataLength(3), EnumNumber(wrap), Va::new(OUT));
        let answered = create_path_gradient(world.state(true), (Va::new(BASE), count, mode, out));
        prop_assert!(made(&world, answered, around(0xff00_0000, wrap)));
        let answered = create_path_gradient_i(world.state(true), (Va::new(BASE.wrapping_add(32)), count, mode, out));
        prop_assert!(made(&world, answered, around(0xff00_0000, wrap)));
        prop_assert_eq!(create_path_gradient(world.state(false), (Va::new(BASE), count, mode, out)), Ok(status(Status::NotInitialized)));
        prop_assert_eq!(create_path_gradient(world.state(true), (Va::new(0), count, mode, out)), Ok(status(Status::OutOfMemory)));
        prop_assert_eq!(create_path_gradient(world.state(true), (Va::new(BASE), DataLength(u32::MAX), mode, out)), Ok(status(Status::OutOfMemory)));
        prop_assert_eq!(create_path_gradient_i(world.state(true), (Va::new(0), count, mode, out)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(create_path_gradient_from_path(world.state(true), (GpPath(0), out)), Ok(status(Status::OutOfMemory)));
        prop_assert_eq!(world.told(OUT), 0);
        let mut path = Path::default();
        prop_assert_eq!(path.add_polygon(&points), OK);
        world.paths.insert(5, path.clone());
        let answered = create_path_gradient_from_path(world.state(true), (GpPath(5), out));
        let expected = PathGradient::around(&path.points(), Fresh { color: 0xffff_ffff, wrap: CLAMP });
        prop_assert!(made(&world, answered, expected));
    }

    #[test]
    fn a_gradient_tells_what_it_was_given(values: [i8; 6], color: u32, gamma: u32, wrap in 0_u32..8, x: i16, y: i16, angle: i16, append: bool, focus in 0_u32..=4, scale in 0_u32..=4, count in 0_u32..4) {
        let mut world = World::new();
        let points = corners(values);
        let Some(mut part) = PathGradient::around(&points, Fresh { color: 1, wrap: 0 }) else { return Ok(()) };
        world.brushes.insert(7, Brush::PathGradient(part.clone()));
        let brush = GpBrush(7);
        let out = Va::new(OUT);
        prop_assert_eq!(set_path_gradient_center_color(world.state(true), (brush, Color(color))), Ok(status(OK)));
        part.color = color;
        prop_assert_eq!(set_path_gradient_gamma_correction(world.state(true), (brush, Bool32(gamma))), Ok(status(OK)));
        part.gamma = gamma;
        prop_assert_eq!(set_path_gradient_wrap_mode(world.state(true), (brush, EnumNumber(wrap))), Ok(status(OK)));
        part.rewrap(wrap);
        let (x, y, angle) = (real(x), real(y), real(angle));
        prop_assert_eq!(set_path_gradient_focus_scales(world.state(true), (brush, x, y)), Ok(status(OK)));
        part.focus = [x, y];
        prop_assert!(world.memory.put_words(BASE, &[x.bits(), y.bits()]).is_some());
        prop_assert_eq!(set_path_gradient_center_point(world.state(true), (brush, Va::new(BASE))), Ok(status(OK)));
        part.center = Point { x, y };
        prop_assert_eq!(world.brush(brush), Some(&Brush::PathGradient(part.clone())));
        prop_assert_eq!(set_path_gradient_center_point_i(world.state(true), (brush, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert!(world.memory.put_words(BASE, &[color, gamma]).is_some());
        prop_assert_eq!(set_path_gradient_center_point_i(world.state(true), (brush, Va::new(BASE))), Ok(status(OK)));
        part.center = Point { x: Real::from_int(color.cast_signed()), y: Real::from_int(gamma.cast_signed()) };
        let asks: [(Ask, [u32; 2]); 7] = [(get_path_gradient_center_color, [color, 0]), (get_path_gradient_gamma_correction, [gamma, 0]), (get_path_gradient_wrap_mode, [part.wrap, 0]), (get_path_gradient_center_point, [part.center.x.bits(), part.center.y.bits()]), (get_path_gradient_center_point_i, [part.center.x.to_int(), part.center.y.to_int()]), (get_path_gradient_point_count, [3, 0]), (get_path_gradient_surround_color_count, [3, 0])];
        for (ask, expected) in asks {
            prop_assert!(world.memory.put_words(OUT, &[0, 0]).is_some());
            prop_assert_eq!(ask(world.state(true), (brush, out)), Ok(status(OK)));
            prop_assert_eq!([world.told(OUT), world.told(OUT.wrapping_add(4))], expected);
        }
        prop_assert_eq!(get_path_gradient_rect(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!([0, 4, 8, 12].map(|at| world.told(OUT.wrapping_add(at))), part.rect.map(Real::bits));
        prop_assert_eq!(get_path_gradient_rect_i(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!([0, 4, 8, 12].map(|at| world.told(OUT.wrapping_add(at))), part.rect.map(Real::to_int));
        prop_assert_eq!(get_path_gradient_focus_scales(world.state(true), (brush, out, Va::new(SECOND))), Ok(status(OK)));
        prop_assert_eq!([world.told(OUT), world.told(SECOND)], [x.bits(), y.bits()]);
        prop_assert_eq!(get_path_gradient_path(world.state(true), (brush, GpPath(0))), Ok(status(Status::NotImplemented)));

        let given_colors = [color, gamma, 5];
        prop_assert!(world.memory.put_words(BASE, &given_colors).is_some());
        prop_assert!(world.memory.put_words(SECOND, &[count]).is_some());
        let answered = set_path_gradient_surround_colors_with_count(world.state(true), (brush, Va::new(BASE), Va::new(SECOND)));
        let taken = usize::try_from(count).unwrap_or(0);
        if taken > 0 && taken <= 3 {
            prop_assert_eq!(answered, Ok(status(OK)));
            part.surround_with(&given_colors[..taken]);
        } else {
            prop_assert_eq!(answered, Ok(status(Status::InvalidParameter)));
        }
        prop_assert_eq!(world.brush(brush), Some(&Brush::PathGradient(part.clone())));
        prop_assert!(world.memory.put_words(SECOND, &[3]).is_some());
        prop_assert_eq!(get_path_gradient_surround_colors_with_count(world.state(true), (brush, out, Va::new(SECOND))), Ok(status(OK)));
        prop_assert_eq!([world.told(OUT), world.told(OUT.wrapping_add(4)), world.told(OUT.wrapping_add(8))].to_vec(), part.surround.clone());
        prop_assert_eq!(world.told(SECOND), part.told_colors());

        let quarter = |value: u32| Real::from_int(value.cast_signed()) * Real::from_bits(0x3e80_0000);
        let setters: [(bool, Reshape); 2] = [(true, set_path_gradient_linear_blend), (false, set_path_gradient_sigma_blend)];
        for (linear, set) in setters {
            let (focus, scale) = (quarter(focus), quarter(scale));
            let expected = if linear { Blend::triangle(focus, scale) } else { Blend::sigma(focus, scale) };
            let answered = expected.as_ref().map_or_else(|status| *status, |_| OK);
            prop_assert_eq!(set(world.state(true), (brush, focus, scale)), Ok(status(answered)));
            if let Ok(blend) = expected { part.blend = blend.through_mirror(); }
        }
        let pairs = [(color, Real::ZERO), (gamma, Real::ONE), (0, Real::ONE)];
        prop_assert!(world.memory.put_words(BASE, &pairs.map(|p| p.0)).is_some());
        prop_assert!(world.memory.put_words(BASE.wrapping_add(32), &pairs.map(|p| p.1.bits())).is_some());
        let arguments = (brush, Va::new(BASE), Va::new(BASE.wrapping_add(32)), DataLength(count));
        let taken: Vec<(u32, Real)> = pairs.iter().copied().take(usize::try_from(count).unwrap_or(0)).collect();
        for preset in [false, true] {
            let expected = if count == 0 { Err(Status::InvalidParameter) } else if preset { Blend::of_colors(taken.clone()) } else { Blend::of_factor_words(taken.clone()) };
            let set = if preset { set_path_gradient_preset_blend } else { set_path_gradient_blend };
            prop_assert_eq!(set(world.state(true), arguments), Ok(status(expected.as_ref().map_or_else(|status| *status, |_| OK))));
            if let Ok(blend) = expected { part.blend = blend.through_mirror(); }
            prop_assert_eq!(world.brush(brush), Some(&Brush::PathGradient(part.clone())));
        }
        prop_assert_eq!(set_path_gradient_blend(world.state(true), (brush, Va::new(BASE), Va::new(0), DataLength(count))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_path_gradient_blend_count(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!(usize::try_from(world.told(OUT)).ok(), Some(part.blend.count()));
        prop_assert_eq!(get_path_gradient_preset_blend_count(world.state(true), (brush, out)), Ok(status(OK)));
        prop_assert_eq!(usize::try_from(world.told(OUT)).ok(), Some(part.blend.colors().map_or(0, <[_]>::len)));
        let places = Va::new(SECOND);
        prop_assert_eq!(get_path_gradient_preset_blend(world.state(true), (brush, out, places, DataLength(u32::MAX))), Ok(status(Status::OutOfMemory)));
        if let Some(found) = part.blend.colors() {
            let room = u32::try_from(found.len()).unwrap_or(0);
            prop_assert_eq!(get_path_gradient_preset_blend(world.state(true), (brush, out, places, DataLength(room))), Ok(status(OK)));
            for (index, (color, place)) in (0_u32..).zip(found) {
                prop_assert_eq!((world.told(OUT.wrapping_add(index.wrapping_mul(4))), world.told(SECOND.wrapping_add(index.wrapping_mul(4)))), (*color, place.bits()));
            }
        } else if part.blend.count() <= 8 {
            prop_assert_eq!(get_path_gradient_blend(world.state(true), (brush, out, places, DataLength(8))), Ok(status(OK)));
        }

        let (number, placed) = order(append);
        let mut expected = part.matrix;
        prop_assert_eq!(translate_path_gradient_transform(world.state(true), (brush, x, y, number)), Ok(status(OK)));
        expected = expected.translated(x, y, placed);
        prop_assert_eq!(scale_path_gradient_transform(world.state(true), (brush, x, y, number)), Ok(status(OK)));
        expected = expected.scaled(x, y, placed);
        prop_assert_eq!(rotate_path_gradient_transform(world.state(true), (brush, angle, number)), Ok(status(OK)));
        expected = expected.rotated(angle, placed);
        let target = world.matrix(Matrix::IDENTITY);
        prop_assert_eq!(get_path_gradient_transform(world.state(true), (brush, target)), Ok(status(OK)));
        prop_assert!(world.matrices.get(&target.0).is_some_and(|found| found.equals(&expected)));
        let given = Matrix::of([x, Real::ZERO, Real::ZERO, y, angle, Real::ONE]);
        let by = world.matrix(given);
        let turned = given.inverted().is_some();
        let answered = status(if turned { OK } else { Status::InvalidParameter });
        prop_assert_eq!(multiply_path_gradient_transform(world.state(true), (brush, by, number)), Ok(answered));
        if turned { expected = expected.multiplied(&given, placed); }
        prop_assert!(matches!(world.brush(brush), Some(Brush::PathGradient(found)) if found.matrix.equals(&expected)));
        prop_assert_eq!(set_path_gradient_transform(world.state(true), (brush, by)), Ok(answered));
        if turned { expected = given; }
        prop_assert!(matches!(world.brush(brush), Some(Brush::PathGradient(found)) if found.matrix.equals(&expected)));
        prop_assert_eq!(reset_path_gradient_transform(world.state(true), (brush,)), Ok(status(OK)));
        prop_assert!(matches!(world.brush(brush), Some(Brush::PathGradient(found)) if found.matrix.equals(&Matrix::IDENTITY)));
    }
}
