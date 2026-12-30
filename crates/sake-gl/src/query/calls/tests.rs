//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::step::Halt;

use super::*;
use crate::view::testing::Host;

/// 値を書く番地と、書けない番地の手前。
const AT: Va = Va::new(0x100);
const EDGE: Va = Va::new(0x4f8);

proptest! {
    /// 誤りは一度だけ返り、入れていない機能は 0。
    #[test]
    fn errors_and_capabilities(cap in 0u32..16) {
        let mut host = Host::new();
        prop_assert_eq!(is_enabled(host.view(), (GlEnum(cap),)).unwrap().value, 0);
        prop_assert_eq!(get_error(host.view(), ()).unwrap().value, GlError::InvalidEnum.code());
        prop_assert_eq!(get_error(host.view(), ()).unwrap().value, 0);
        prop_assert_eq!(is_enabled(host.view(), (GlEnum(0x0be2),)).unwrap().value, 0);
        prop_assert_eq!(get_error(host.view(), ()).unwrap().value, 0);
    }

    /// 値は頼んだ型で並び、書けない所の手前の値は残る。
    #[test]
    fn values_are_written_in_the_asked_type(light in 0u32..8) {
        let mut host = Host::new();
        let light = GlEnum(light | 0x4000);
        get_light::<f32>(host.view(), (light, GlEnum(0x1200), AT)).unwrap();
        prop_assert_eq!(host.word(Va::new(0x10c)), 1.0f32.to_bits());
        get_material::<i32>(host.view(), (GlEnum(0x0404), GlEnum(0x1601), AT)).unwrap();
        prop_assert_eq!(host.word(AT), 0);
        get_clip_plane(host.view(), (GlEnum(0x3000), AT)).unwrap();
        prop_assert_eq!(host.bytes(AT, 32), vec![0; 32]);
        get_tex_env::<i32>(host.view(), (GlEnum(0x2300), GlEnum(0x2200), AT)).unwrap();
        prop_assert_eq!(host.word(AT), 0x2100);
        get_tex_gen::<u8>(host.view(), (GlEnum(0x2000), GlEnum(0x2500), AT)).unwrap();
        prop_assert_eq!(host.bytes(AT, 1), vec![1]);
        get_tex_parameter::<i32>(host.view(), (GlEnum(0x0de1), GlEnum(0x2801), AT)).unwrap();
        prop_assert_eq!(host.word(AT), 0x2702);
        get_tex_level::<i32>(host.view(), (GlEnum(0x0de1), GlInt(0), GlEnum(0x1000), AT)).unwrap();
        prop_assert_eq!(host.word(AT), 0);
        let faulted = get_light::<f64>(host.view(), (light, GlEnum(0x1200), EDGE));
        prop_assert!(matches!(faulted, Err(Halt::Fault(_))));
        prop_assert_eq!(host.bytes(EDGE, 8), 0.0f64.to_le_bytes().to_vec());
    }
}
