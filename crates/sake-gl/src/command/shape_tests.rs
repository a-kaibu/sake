//! 決まった入力と性質で確かめる。

use proptest::prelude::*;

use super::layout::Shape;

proptest! {
    #[test]
    fn a_parameter_name_has_the_length_of_its_value(name in prop_oneof![0x1000..0x1010u32, 0x2200..0x2204u32, 0x2500..0x2505u32, 0x2800..0x2806u32, 0x8060..0x8070u32, any::<u32>()]) {
        let texture = match name {
            0x1004 => Shape::Color,
            0x8066 => Shape::Part,
            0x2800..=0x2803 => Shape::One,
            _ => Shape::Unknown,
        };
        let environment = match name {
            0x2201 => Shape::Color,
            0x2200 => Shape::One,
            _ => Shape::Unknown,
        };
        let generated = match name {
            0x2501 | 0x2502 => Shape::Four,
            0x2500 => Shape::One,
            _ => Shape::Unknown,
        };
        prop_assert_eq!([Shape::of_texture(name), Shape::of_env(name), Shape::of_gen(name)], [texture, environment, generated]);
    }
}
