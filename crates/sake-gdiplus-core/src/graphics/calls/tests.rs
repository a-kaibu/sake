//! 描く先の関数の性質: 替えた値が読み返せること、保存と入れ物の往復、拒んだ呼び出しが何も変えないこと、引数の確かめの順。
//! 設定の受け付ける番号は `sake-gdiplus-rules` が確かめる。

use proptest::prelude::*;

use super::*;
use sake_gdiplus_rules::arithmetic::Arithmetic;
use sake_gdiplus_rules::graphics::Target;
use sake_gdiplus_rules::loaded::Resolution;
use sake_gdiplus_rules::matrix::Order;
use sake_vector::real::Real;
use sake_winapi::args::{Coord, DataLength, GpMatrix, Number};
use crate::cases::GdiplusCase;
use crate::testing::{BASE, Mapped, PLACES, fault};

const GRAPHICS: GpGraphics = GpGraphics(4001);
const MATRIX: GpMatrix = GpMatrix(8001);
const OUT: u32 = BASE;
const SECOND: u32 = BASE + 4;
const DST: u32 = BASE + 32;
const SRC: u32 = BASE + 64;

struct World {
    graphics: BTreeMap<u32, Graphics>,
    matrices: BTreeMap<u32, Matrix>,
    states: u32,
    memory: Mapped,
}

impl World {
    fn new(states: u32) -> Self {
        let graphics = BTreeMap::from([(GRAPHICS.0, Graphics::on(Target::Image(1)))]);
        let matrices = BTreeMap::from([(MATRIX.0, Matrix::IDENTITY)]);
        Self { graphics, matrices, states, memory: Mapped::new(&[7; PLACES]) }
    }

    fn state(&mut self) -> State<'_> {
        State { running: true, graphics: &mut self.graphics, matrices: &mut self.matrices, states: &mut self.states, arithmetic: Arithmetic::Nearest, guest: self.memory.guest() }
    }

    fn word(&self, at: u32) -> u32 {
        self.memory.read(at).unwrap_or(0xdead_beef)
    }

    fn held(&self) -> Graphics {
        self.graphics.get(&GRAPHICS.0).cloned().unwrap_or_else(|| Graphics::on(Target::Image(0)))
    }
}

fn status(status: Status) -> Answer {
    Answer::new(status.code())
}

fn unknown() -> Halt {
    Halt::Refused(GdiplusCase::UnknownObject.into())
}

fn matrix() -> impl Strategy<Value = Matrix> {
    prop::array::uniform6(-3_i32..4).prop_map(|values| Matrix::of(values.map(Real::from_int)))
}

type Get = fn(State<'_>, (GpGraphics, Va)) -> Result<Answer, Halt>;

const GETTERS: [Get; 7] =
    [get_compositing_mode, get_compositing_quality, get_page_scale, get_page_unit, get_smoothing_mode, get_text_contrast, get_text_rendering_hint];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn the_dpi_of_a_graphics_is_told(x in 1_i32..2000, y in 1_i32..2000) {
        let mut world = World::new(0);
        let dots = [Real::from_int(x), Real::from_int(y)];
        let mut held = world.held();
        held.dpi = Resolution::of_dots(dots);
        world.graphics.insert(GRAPHICS.0, held);
        prop_assert_eq!(get_dpi_x(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_dpi_y(world.state(), (GRAPHICS, Va::new(SECOND))), Ok(status(Status::Ok)));
        prop_assert_eq!([world.word(OUT), world.word(SECOND)], dots.map(Real::bits));
        prop_assert_eq!(get_dpi_x(world.state(), (GRAPHICS, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_dpi_y(world.state(), (GpGraphics(0), Va::new(OUT))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_setting_written_is_read_back(value in 0_u32..16, x: i32, y: i32) {
        let mut world = World::new(0);
        prop_assert_eq!(set_compositing_mode(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_compositing_mode(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), value);
        let quality = value.wrapping_add(1);
        prop_assert_eq!(set_compositing_quality(world.state(), (GRAPHICS, EnumNumber(quality))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_compositing_quality(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), quality);

        let mut expected = world.held();
        let rule = expected.set_interpolation(value);
        prop_assert_eq!(set_interpolation_mode(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_interpolation_mode(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.interpolation);
        let rule = expected.set_smoothing(value);
        prop_assert_eq!(set_smoothing_mode(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_smoothing_mode(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.smoothing);
        let rule = expected.set_offset(value);
        prop_assert_eq!(set_pixel_offset_mode(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_pixel_offset_mode(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.offset);
        let rule = expected.set_hint(value);
        prop_assert_eq!(set_text_rendering_hint(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_text_rendering_hint(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.hint);
        let rule = expected.set_contrast(value);
        prop_assert_eq!(set_text_contrast(world.state(), (GRAPHICS, Number(value))), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_text_contrast(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.contrast);
        let rule = expected.set_unit(value);
        prop_assert_eq!(set_page_unit(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_page_unit(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.page.unit.number());
        let scale = Real::from_int(x % 5);
        let rule = expected.set_scale(scale);
        prop_assert_eq!(set_page_scale(world.state(), (GRAPHICS, scale)), Ok(status(rule.err().unwrap_or(Status::Ok))));
        prop_assert_eq!(get_page_scale(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.word(OUT), expected.page.scale.bits());

        prop_assert_eq!(set_rendering_origin(world.state(), (GRAPHICS, Coord(x), Coord(y))), Ok(status(Status::Ok)));
        prop_assert_eq!(get_rendering_origin(world.state(), (GRAPHICS, Va::new(OUT), Va::new(SECOND))), Ok(status(Status::Ok)));
        prop_assert_eq!((world.word(OUT), world.word(SECOND)), (x.cast_unsigned(), y.cast_unsigned()));
        prop_assert_eq!(get_rendering_origin(world.state(), (GRAPHICS, Va::new(OUT), Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_rendering_origin(world.state(), (GRAPHICS, Va::new(0), Va::new(OUT))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(get_rendering_origin(world.state(), (GpGraphics(0), Va::new(OUT), Va::new(SECOND))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn only_the_interpolation_mode_skips_the_null_check(other in 1_u32..4000) {
        let mut world = World::new(0);
        let before = world.held();
        for get in GETTERS {
            prop_assert_eq!(get(world.state(), (GRAPHICS, Va::new(0))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(), (GpGraphics(0), Va::new(OUT))), Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(get(world.state(), (GpGraphics(other), Va::new(OUT))), Err(unknown()));
        }
        prop_assert_eq!(get_interpolation_mode(world.state(), (GRAPHICS, Va::new(0))), Err(fault()));
        prop_assert_eq!(get_interpolation_mode(world.state(), (GpGraphics(0), Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_compositing_mode(world.state(), (GpGraphics(0), EnumNumber(1))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(set_compositing_mode(world.state(), (GpGraphics(other), EnumNumber(1))), Err(unknown()));
        prop_assert_eq!(world.held(), before);
    }

    #[test]
    fn a_restore_brings_back_what_was_saved(states: u32, value in 1_u32.., container: bool) {
        type Open = fn(State<'_>, (GpGraphics, Va)) -> Result<Answer, Halt>;
        type Close = fn(State<'_>, (GpGraphics, Number)) -> Result<Answer, Halt>;
        let (open, close, other): (Open, Close, Close) = if container { (begin_container, end_container, restore_graphics) } else { (save_graphics, restore_graphics, end_container) };
        let mut world = World::new(states);
        prop_assert_eq!(open(world.state(), (GRAPHICS, Va::new(0))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(open(world.state(), (GpGraphics(0), Va::new(OUT))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(world.states, states);
        let before = world.held();
        prop_assert_eq!(open(world.state(), (GRAPHICS, Va::new(1))), Err(fault()));
        prop_assert_eq!(world.held(), before.clone());
        prop_assert_eq!(open(world.state(), (GRAPHICS, Va::new(OUT))), Ok(status(Status::Ok)));
        let id = world.word(OUT);
        prop_assert_eq!(id, states.wrapping_add(2));
        prop_assert_eq!(set_compositing_mode(world.state(), (GRAPHICS, EnumNumber(value))), Ok(status(Status::Ok)));
        prop_assert_eq!(other(world.state(), (GRAPHICS, Number(id))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.held().mode, value);
        prop_assert_eq!(close(world.state(), (GRAPHICS, Number(id))), Ok(status(Status::Ok)));
        prop_assert_eq!(world.held().settings(), before.settings());
        prop_assert_eq!(close(world.state(), (GpGraphics(0), Number(id))), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_mapped_container_is_refused_in_order(unit in 0_u32..8, width in 1_i32..50, integers: bool) {
        type Map = fn(State<'_>, (GpGraphics, Va, Va, EnumNumber, Va)) -> Result<Answer, Halt>;
        let (map, word): (Map, fn(i32) -> u32) = if integers {
            (begin_rect_container_i, |value| value.cast_unsigned())
        } else {
            (begin_rect_container, |value| Real::from_int(value).bits())
        };
        let mut world = World::new(0);
        prop_assert!(world.memory.put_words(DST, &[0, 0, width, width].map(word)).is_some());
        prop_assert!(world.memory.put_words(SRC, &[0, 0, width, width].map(word)).is_some());
        let arguments = (GRAPHICS, Va::new(DST), Va::new(SRC), EnumNumber(unit), Va::new(OUT));
        let stopped = State { running: false, ..world.state() };
        prop_assert_eq!(map(stopped, arguments), Ok(status(Status::NotInitialized)));
        for (dst, src, out) in [(0, SRC, OUT), (DST, 0, OUT), (DST, SRC, 0)] {
            prop_assert_eq!(map(world.state(), (GRAPHICS, Va::new(dst), Va::new(src), EnumNumber(unit), Va::new(out))), Ok(status(Status::InvalidParameter)));
        }
        let before = world.held();
        let found = map(world.state(), arguments);
        if (2..=6).contains(&unit) {
            prop_assert_eq!(found, Ok(status(Status::Ok)));
            let id = world.word(OUT);
            prop_assert_eq!(end_container(world.state(), (GRAPHICS, Number(id))), Ok(status(Status::Ok)));
            prop_assert_eq!(world.held().settings(), before.settings());
        } else {
            prop_assert_eq!(found, Ok(status(Status::InvalidParameter)));
            prop_assert_eq!(world.held(), before.clone());
        }
        prop_assert!(world.memory.put_words(DST, &[0, 0, 0, 0].map(word)).is_some());
        let flat = map(world.state(), (GRAPHICS, Va::new(DST), Va::new(SRC), EnumNumber(2), Va::new(OUT)));
        prop_assert_eq!(flat, Err(Halt::Refused(GdiplusCase::TransformedDrawing.into())));
        prop_assert_eq!(map(world.state(), (GRAPHICS, Va::new(1), Va::new(SRC), EnumNumber(2), Va::new(OUT))), Err(fault()));
        prop_assert_eq!(world.held().settings(), before.settings());
    }

    #[test]
    fn the_world_transform_goes_through_matrices(by in matrix(), x in -3_i32..4, y in -3_i32..4, order in 0_u32..3) {
        let mut world = World::new(0);
        world.matrices.insert(MATRIX.0, by);
        let regular = by.inverted().is_some();
        let expect = |ok: bool| Ok(status(if ok { Status::Ok } else { Status::InvalidParameter }));
        prop_assert_eq!(set_world_transform(world.state(), (GRAPHICS, MATRIX)), expect(regular));
        let held = if regular { by } else { Matrix::IDENTITY };
        prop_assert_eq!(world.held().world, held);
        world.matrices.insert(MATRIX.0, Matrix::IDENTITY);
        prop_assert_eq!(get_world_transform(world.state(), (GRAPHICS, MATRIX)), expect(true));
        prop_assert_eq!(world.matrices.get(&MATRIX.0), Some(&held));
        prop_assert_eq!(get_world_transform(world.state(), (GRAPHICS, GpMatrix(0))), expect(false));
        prop_assert_eq!(set_world_transform(world.state(), (GRAPHICS, GpMatrix(0))), expect(false));
        prop_assert_eq!(multiply_world_transform(world.state(), (GRAPHICS, GpMatrix(0), EnumNumber(order))), expect(true));
        prop_assert_eq!(multiply_world_transform(world.state(), (GpGraphics(0), GpMatrix(0), EnumNumber(order))), expect(false));

        world.matrices.insert(MATRIX.0, by);
        let product = Order::of(order).map(|order| held.multiplied(&by, order)).filter(|product| product.inverted().is_some());
        prop_assert_eq!(multiply_world_transform(world.state(), (GRAPHICS, MATRIX, EnumNumber(order))), expect(product.is_some()));
        let mut held = product.unwrap_or(held);
        prop_assert_eq!(world.held().world, held);

        let (x, y) = (Real::from_int(x), Real::from_int(y));
        let moved = Order::of(order).map(|order| held.translated(x, y, order));
        prop_assert_eq!(translate_world_transform(world.state(), (GRAPHICS, x, y, EnumNumber(order))), expect(moved.is_some()));
        held = moved.unwrap_or(held);
        prop_assert_eq!(world.held().world, held);
        let scaled = Order::of(order).map(|order| held.scaled(x, y, order)).filter(|scaled| scaled.inverted().is_some());
        prop_assert_eq!(scale_world_transform(world.state(), (GRAPHICS, x, y, EnumNumber(order))), expect(scaled.is_some()));
        held = scaled.unwrap_or(held);
        prop_assert_eq!(world.held().world, held);
        let turned = Order::of(order).map(|order| held.rotated(x, order));
        prop_assert_eq!(rotate_world_transform(world.state(), (GRAPHICS, x, EnumNumber(order))), expect(turned.is_some()));
        held = turned.unwrap_or(held);
        prop_assert_eq!(world.held().world, held);
        prop_assert_eq!(reset_world_transform(world.state(), (GRAPHICS,)), expect(true));
        prop_assert_eq!(world.held().world, Matrix::IDENTITY);
    }

    #[test]
    fn flush_and_delete_answer_for_their_target(intention: u32) {
        let mut world = World::new(0);
        prop_assert_eq!(flush(world.state(), (GRAPHICS, EnumNumber(intention))), Ok(status(Status::Ok)));
        prop_assert_eq!(flush(world.state(), (GpGraphics(0), EnumNumber(intention))), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(delete_graphics(world.state(), (GpGraphics(0),)), Ok(status(Status::InvalidParameter)));
        prop_assert_eq!(delete_graphics(world.state(), (GRAPHICS,)), Ok(status(Status::Ok)));
        prop_assert_eq!(delete_graphics(world.state(), (GRAPHICS,)), Err(unknown()));
        prop_assert_eq!(flush(world.state(), (GRAPHICS, EnumNumber(intention))), Err(unknown()));
    }

    #[test]
    fn points_move_between_spaces(x in -50_i32..50, y in -50_i32..50, to in 0_u32..4, from in 0_u32..4) {
        let mut world = World::new(0);
        prop_assert_eq!(translate_world_transform(world.state(), (GRAPHICS, Real::from_int(3), Real::from_int(-2), EnumNumber(0))), Ok(status(Status::Ok)));
        prop_assert!(world.memory.put_words(DST, &[x.cast_unsigned(), y.cast_unsigned()]).is_some());
        let valid = to < 3 && from < 3;
        let args = (GRAPHICS, EnumNumber(to), EnumNumber(from), Va::new(DST), DataLength(1));
        prop_assert_eq!(transform_points_i(world.state(), args), Ok(status(if valid { Status::Ok } else { Status::InvalidParameter })));
        let moved = |space: u32, by: i32| if valid && space == 0 { by } else { 0 };
        let (dx, dy) = (moved(from, 3).wrapping_sub(moved(to, 3)), moved(from, -2).wrapping_sub(moved(to, -2)));
        prop_assert_eq!(world.word(DST).cast_signed(), x.wrapping_add(dx));
        prop_assert_eq!(world.word(DST + 4).cast_signed(), y.wrapping_add(dy));
        let none = (GRAPHICS, EnumNumber(to), EnumNumber(from), Va::new(DST), DataLength(0));
        prop_assert_eq!(transform_points(world.state(), none), Ok(status(Status::InvalidParameter)));
    }

    #[test]
    fn a_reset_page_is_the_first(unit in 2_u32..7, scale in 1_i32..9) {
        let mut world = World::new(0);
        prop_assert_eq!(set_page_unit(world.state(), (GRAPHICS, EnumNumber(unit))), Ok(status(Status::Ok)));
        prop_assert_eq!(set_page_scale(world.state(), (GRAPHICS, Real::from_int(scale))), Ok(status(Status::Ok)));
        prop_assert_eq!(reset_page_transform(world.state(), (GRAPHICS,)), Ok(status(Status::Ok)));
        prop_assert_eq!(world.held().page, Graphics::on(Target::Image(1)).page);
        prop_assert_eq!(reset_page_transform(world.state(), (GpGraphics(0),)), Ok(status(Status::InvalidParameter)));
    }
}
