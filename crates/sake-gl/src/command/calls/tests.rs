use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;

use super::{blend_func, clip_plane, multi_tex_coord, vertex_attrib, vertex_attrib_scaled};
use super::{fog, light, light_model, material, tex_env, tex_gen, tex_parameter};
use crate::component::Component;
use crate::error::GlError;
use crate::view::testing::Host;

const COLOR: u32 = 0x0b66;

#[test]
fn a_fog_color_is_scaled_and_a_bad_address_faults() {
    let mut host = Host::new();
    host.place(Va::new(0x100), &[i32::MAX, 0, 0, i32::MAX].map(i32::to_le_bytes).concat());
    fog::<i32>(host.view(), (GlEnum(COLOR), Va::new(0x100))).unwrap();
    let [red, green, ..] = host.context.groups.fog.color;
    assert!(red > 0.99 && green < 0.01);
    assert!(fog::<i32>(host.view(), (GlEnum(COLOR), Va::new(0x10))).is_err());
}

#[test]
fn a_generic_context_refuses_the_newer_values() {
    let mut host = Host::new();
    host.place(Va::new(0x100), &8448.0f32.to_le_bytes());
    tex_env::<f32>(host.view(), (GlEnum(0x2300), GlEnum(0x2200), Va::new(0x100))).unwrap();
    assert_eq!(host.context.ask_error(), None);
    host.place(Va::new(0x100), &260.0f32.to_le_bytes());
    tex_env::<f32>(host.view(), (GlEnum(0x2300), GlEnum(0x2200), Va::new(0x100))).unwrap();
    assert_eq!(host.context.ask_error(), Some(GlError::InvalidEnum));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// どの名前でも、読む分があれば答えは 0 で、知らない名前は読まない番地でも止まらない。
    #[test]
    fn every_name_is_answered(name in any::<u32>(), target in any::<u32>(), values in any::<[f32; 4]>()) {
        let mut host = Host::new();
        host.place(Va::new(0x100), &values.map(f32::to_le_bytes).concat());
        let at = Va::new(0x100);
        for answer in [
            fog::<f32>(host.view(), (GlEnum(name), at)),
            light_model::<f32>(host.view(), (GlEnum(name), at)),
            light::<f32>(host.view(), (GlEnum(target), GlEnum(name), at)),
            material::<f32>(host.view(), (GlEnum(target), GlEnum(name), at)),
            tex_env::<f32>(host.view(), (GlEnum(target), GlEnum(name), at)),
            tex_gen::<f32>(host.view(), (GlEnum(target), GlEnum(name), at)),
            tex_parameter::<f32>(host.view(), (GlEnum(target), GlEnum(name), at)),
        ] {
            prop_assert_eq!(answer.unwrap().value, 0);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 属性は、数のままか、最も大きい整数を 1 にした値になる。
    #[test]
    fn attribute_values_are_read(values in any::<[u8; 4]>(), number in 0u32..8) {
        let mut host = Host::new();
        host.place(Va::new(0x100), &values);
        vertex_attrib::<u8, 4>(host.view(), (GlEnum(number), Va::new(0x100))).unwrap();
        prop_assert_eq!(host.context.groups.current.generic.get(crate::number::index(number)).copied(), Some(values.map(f32::from)));
        vertex_attrib_scaled::<u8, 4>(host.view(), (GlEnum(number), Va::new(0x100))).unwrap();
        prop_assert_eq!(host.context.groups.current.generic.get(crate::number::index(number)).copied(), Some(values.map(Component::color)));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// 合わせ方は渡した語になり、切る面と座標は番地の値を読む。読めない番地は止まる。
    #[test]
    fn plain_state_is_read(source in 0u32..2, split in any::<bool>(), values in any::<[i16; 4]>()) {
        let mut host = Host::new();
        host.context.groups.exact = split;
        blend_func(host.view(), (GlEnum(source), GlEnum(source))).unwrap();
        prop_assert_eq!(host.context.ask_error(), None);
        host.place(Va::new(0x100), &values.map(|value| f64::from(value).to_le_bytes()).concat());
        clip_plane(host.view(), (GlEnum(0x3000), Va::new(0x100))).unwrap();
        prop_assert!(clip_plane(host.view(), (GlEnum(0x3000), Va::new(0x10))).is_err());
        host.place(Va::new(0x200), &values.map(i16::to_le_bytes).concat());
        multi_tex_coord::<i16, 4>(host.view(), (GlEnum(0x84c0), Va::new(0x200))).unwrap();
        prop_assert!(multi_tex_coord::<i16, 4>(host.view(), (GlEnum(0x84c0), Va::new(0x10))).is_err());
    }
}
