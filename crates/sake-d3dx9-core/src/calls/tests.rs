use proptest::prelude::*;
use sake_cpu::Cpu;
use sake_cpu::f80::Exceptions;
use sake_ordered::BTreeMap;
use sake_winapi::args::{DataLength, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::*;

/// 答えと入力を置くメモリの先頭。
const AT: u32 = 0x1000;
/// 一つの引数の置き場の幅。
const ROOM: u32 = 0x100;
const LENGTH: usize = 0x800;

/// 0 の次に並ぶ単精度の値を置いたメモリと、初めの CPU。
struct World {
    env: BTreeMap<u32, u8>,
    cpu: Cpu,
}

impl World {
    fn new() -> World {
        World { env: (AT..).take(LENGTH).map(|at| (at, 0)).collect(), cpu: Cpu::new(0) }
    }

    fn math(&mut self) -> Math<'_> {
        Math { guest: Guest::sole(&mut self.env), cpu: Some(&mut self.cpu) }
    }

    fn put(&mut self, at: u32, words: &[u32]) {
        self.math().guest.write(Va::new(at), &words.iter().flat_map(|word| word.to_le_bytes()).collect::<Vec<u8>>()).expect("書ける番地");
    }

    fn words<const N: usize>(&mut self, at: u32) -> [u32; N] {
        read_words(&mut self.math().guest, Va::new(at)).expect("読める番地")
    }
}

/// `n` 番目の引数の置き場。
fn room(n: u32) -> Va {
    Va::new(AT.saturating_add(ROOM.saturating_mul(n)))
}

/// 単位行列の語。
fn identity() -> [u32; 16] {
    core::array::from_fn(|index| if index % 5 == 0 { 1.0f32.to_bits() } else { 0 })
}

/// 有限で小さい値の語。
fn value() -> impl Strategy<Value = u32> {
    (-64i16..64).prop_map(|whole| (f32::from(whole) / 8.0).to_bits())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn a_product_is_written_over_its_input(words in prop::array::uniform16(value())) {
        let mut world = World::new();
        world.put(room(0).get(), &words);
        world.put(room(1).get(), &identity());
        let answer = matrix_multiply(world.math(), (room(0), room(0), room(1)));
        prop_assert_eq!(answer, Ok(Answer::new(room(0).get())));
        prop_assert_eq!(world.words::<16>(room(0).get()), words);
    }

    #[test]
    fn inputs_that_overlap_the_answer_stop(offset in 1u32..16) {
        let mut world = World::new();
        let inside = Va::new(room(0).get().saturating_add(offset.saturating_mul(4)));
        let overlapped = Err::<Answer, Halt>(refused(D3dx9Case::OverlappedOut));
        prop_assert_eq!(matrix_transpose(world.math(), (room(0), inside)), overlapped);
        prop_assert_eq!(matrix_multiply(world.math(), (room(0), room(1), inside)), overlapped);
    }

    #[test]
    fn arrays_are_transformed_element_by_element(points in prop::array::uniform6(value()), count in 0u32..=2) {
        let mut world = World::new();
        world.put(room(1).get(), &points);
        world.put(room(2).get(), &identity());
        let args = (room(0), DataLength(12), room(1), DataLength(12), room(2), DataLength(count));
        prop_assert_eq!(vec3_transform_normal_array(world.math(), args), Ok(Answer::new(room(0).get())));
        let moved: [u32; 6] = world.words(room(0).get());
        let wanted: [u32; 6] = core::array::from_fn(|index| if u32::try_from(index).is_ok_and(|index| index < count.saturating_mul(3)) { points.get(index).copied().unwrap_or_default() } else { 0 });
        // -0 は単位行列を掛けると +0 になる。
        prop_assert_eq!(moved.map(f32::from_bits), wanted.map(f32::from_bits));
    }
}

/// 1 と 2 の引数。
const ONE: SingleBits = SingleBits(0x3F80_0000);
const TWO: SingleBits = SingleBits(0x4000_0000);

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn every_function_writes_only_its_answer(vector in prop::array::uniform4(value())) {
        // 答えを `room(0)` に置く形で呼んだ、計算の関数の全て。
        let calls: &[fn(Math<'_>) -> Result<Answer, Halt>] = &[
            |math| vec2_normalize(math, (room(0), room(1))),
            |math| vec3_normalize(math, (room(0), room(1))),
            |math| vec4_normalize(math, (room(0), room(1))),
            |math| plane_normalize(math, (room(0), room(1))),
            |math| quaternion_inverse(math, (room(0), room(1))),
            |math| quaternion_normalize(math, (room(0), room(1))),
            |math| matrix_rotation_quaternion(math, (room(0), room(1))),
            |math| matrix_transpose(math, (room(0), room(1))),
            |math| vec2_transform(math, (room(0), room(1), room(2))),
            |math| vec2_transform_coord(math, (room(0), room(1), room(2))),
            |math| vec2_transform_normal(math, (room(0), room(1), room(2))),
            |math| vec3_transform(math, (room(0), room(1), room(2))),
            |math| vec3_transform_coord(math, (room(0), room(1), room(2))),
            |math| vec3_transform_normal(math, (room(0), room(1), room(2))),
            |math| vec4_transform(math, (room(0), room(1), room(2))),
            |math| matrix_multiply(math, (room(0), room(1), room(2))),
            |math| matrix_multiply_transpose(math, (room(0), room(1), room(2))),
            |math| quaternion_multiply(math, (room(0), room(1), room(2))),
            |math| plane_from_point_normal(math, (room(0), room(1), room(2))),
            |math| plane_from_points(math, (room(0), room(1), room(2), room(3))),
            |math| plane_intersect_line(math, (room(0), room(1), room(2), room(3))),
            |math| look_at_left(math, (room(0), room(1), room(2), room(3))),
            |math| look_at_right(math, (room(0), room(1), room(2), room(3))),
            |math| vec2_transform_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| vec2_transform_coord_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| vec2_transform_normal_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| vec3_transform_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| vec3_transform_coord_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| vec3_transform_normal_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| vec4_transform_array(math, (room(0), DataLength(16), room(1), DataLength(16), room(2), DataLength(1))),
            |math| color_contrast(math, (room(0), room(1), ONE)),
            |math| color_saturation(math, (room(0), room(1), ONE)),
            |math| matrix_rotation_axis(math, (room(0), room(1), ONE)),
            |math| quaternion_rotation_axis(math, (room(0), room(1), ONE)),
            |math| matrix_rotation_x(math, (room(0), ONE)),
            |math| matrix_rotation_y(math, (room(0), ONE)),
            |math| matrix_rotation_z(math, (room(0), ONE)),
            |math| matrix_scaling(math, (room(0), ONE, TWO, ONE)),
            |math| matrix_translation(math, (room(0), ONE, TWO, ONE)),
            |math| matrix_yaw_pitch_roll(math, (room(0), ONE, TWO, ONE)),
            |math| quaternion_yaw_pitch_roll(math, (room(0), ONE, TWO, ONE)),
            |math| parallel_left(math, (room(0), ONE, TWO, ONE, TWO)),
            |math| parallel_right(math, (room(0), ONE, TWO, ONE, TWO)),
            |math| perspective_left(math, (room(0), ONE, TWO, ONE, TWO)),
            |math| perspective_right(math, (room(0), ONE, TWO, ONE, TWO)),
            |math| perspective_fov_left(math, (room(0), ONE, TWO, ONE, TWO)),
            |math| perspective_fov_right(math, (room(0), ONE, TWO, ONE, TWO)),
            |math| parallel_off_center_left(math, (room(0), ONE, TWO, ONE, TWO, ONE, TWO)),
            |math| parallel_off_center_right(math, (room(0), ONE, TWO, ONE, TWO, ONE, TWO)),
            |math| perspective_off_center_left(math, (room(0), ONE, TWO, ONE, TWO, ONE, TWO)),
            |math| perspective_off_center_right(math, (room(0), ONE, TWO, ONE, TWO, ONE, TWO)),
            |math| vec3_project(math, (room(0), room(1), Va::new(0), room(2), room(3), room(4))),
            |math| vec3_unproject(math, (room(0), room(1), Va::new(0), room(2), room(3), room(4))),
            |math| matrix_determinant(math, (room(1),)),
            |math| matrix_inverse(math, (room(0), Va::new(0), room(1))),
            |math| matrix_affine2d(math, (room(0), ONE, room(1), TWO, room(2))),
            |math| matrix_transformation2d(math, (room(0), room(1), ONE, room(2), room(3), TWO, room(4))),
];
        for call in calls {
            let mut world = World::new();
            for index in 1..=4 {
                world.put(room(index).get(), &identity());
            }
            world.put(room(1).get(), &vector);
            let before = world.env.clone();
            let answer = call(world.math());
            prop_assert!(matches!(answer, Ok(done) if done == Answer::new(room(0).get()) || done == Answer::new(0)));
            let outside = |env: &BTreeMap<u32, u8>| env.iter().filter(|(at, _)| **at >= room(1).get()).map(|(_, byte)| *byte).collect::<Vec<u8>>();
            prop_assert_eq!(outside(&world.env), outside(&before));
        }
    }
}

#[test]
fn unmasked_exceptions_stop() {
    let mut world = World::new();
    world.cpu.fpu.set_control(0);
    let answer = matrix_scaling(world.math(), (room(0), SingleBits(0), SingleBits(0), SingleBits(0)));
    assert_eq!(answer, Err(refused(D3dx9Case::UnmaskedFloats)));
    assert_eq!(world.cpu.fpu.control() & Exceptions::from_bits(u16::MAX).bits(), 0);
}

#[test]
fn a_determinant_is_pushed_and_nothing_is_written() {
    let mut world = World::new();
    world.put(room(1).get(), &identity());
    assert_eq!(matrix_determinant(world.math(), (room(1),)), Ok(Answer::new(0)));
    assert_eq!(world.words::<1>(room(0).get()), [0]);
}

proptest! {
    /// 仮想関数の番地は、物の指す表から引く。
    #[test]
    fn a_method_is_read_from_the_table(number in 0u32..64, target in any::<u32>()) {
        let mut memory: BTreeMap<u32, u8> = (0x100..).zip(0x200u32.to_le_bytes()).collect();
        memory.extend((0x200u32.saturating_add(number.saturating_mul(4))..).zip(target.to_le_bytes()));
        prop_assert_eq!(method(&mut Guest::sole(&mut memory), 0x100, number), Ok(target));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn an_answer_keeps_the_last_error(value in any::<u32>()) {
        let answered = done::<()>(value);
        prop_assert!(matches!(answered, Ok(Step::Done(answer)) if answer == Answer::new(value)));
    }

    #[test]
    fn a_method_is_called_on_its_object(number in 0u32..16, extra in any::<u32>(), target in any::<u32>()) {
        let mut world = World::new();
        let table = AT.saturating_add(8);
        let slot = table.saturating_add(number.saturating_mul(4));
        world.env.extend((AT..).zip(table.to_le_bytes()));
        world.env.extend((slot..).zip(target.to_le_bytes()));
        let mut state = world.math();
        let asked = call(&mut state, (AT, number), vec![Argument::Value(extra)], ());
        let wanted = Need::Call(Invoke { target, args: vec![Argument::Value(AT), Argument::Value(extra)] });
        prop_assert!(matches!(asked, Ok(Step::Ask(need, ())) if need == wanted));
    }
}
