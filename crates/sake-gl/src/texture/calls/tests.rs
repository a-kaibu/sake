//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;
use sake_mem::guest::Va;

use super::*;
use crate::view::testing::Host;

/// 名前を書く番地と、印を書く番地。
const AT: Va = Va::new(0x100);
const MARKS: Va = Va::new(0x200);

proptest! {
    /// 渡した名前は、束ねるまではテクスチャでなく、束ねて消せば無くなる。
    #[test]
    fn names_are_handed_out_and_deleted(count in 1i32..16) {
        let mut host = Host::new();
        gen_textures(host.view(), (GlInt(count), AT)).unwrap();
        let name = GlEnum(host.word(AT));
        prop_assert_eq!(is_texture(host.view(), (name,)).unwrap().value, 0);
        prop_assert_eq!(are_textures_resident(host.view(), (GlInt(1), AT, MARKS)).unwrap().value, 0);
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
        let view = host.view();
        let (context, shared) = view.current.unwrap();
        context.run(shared, &crate::command::Command::BindTexture(0x0de1, name.0));
        prop_assert_eq!(is_texture(host.view(), (name,)).unwrap().value, 1);
        prop_assert_eq!(are_textures_resident(host.view(), (GlInt(1), AT, MARKS)).unwrap().value, 0);
        prop_assert_eq!(host.bytes(MARKS, 1), vec![0]);
        delete_textures(host.view(), (GlInt(count), AT)).unwrap();
        prop_assert_eq!(is_texture(host.view(), (name,)).unwrap().value, 0);
        prop_assert_eq!(host.context.ask_error(), None);
    }
}

#[test]
fn a_negative_count_is_refused_and_priorities_need_their_address() {
    let mut host = crate::view::testing::Host::new();
    let at = sake_mem::guest::Va::new(0x100);
    super::prioritize_textures(host.view(), (sake_winapi::args::GlInt(-1), at, at)).unwrap();
    assert_eq!(host.context.ask_error(), Some(crate::error::GlError::InvalidValue));
    assert!(super::prioritize_textures(host.view(), (sake_winapi::args::GlInt(1), at, sake_mem::guest::Va::new(0x10))).is_err());
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(32))]
    /// どの数でも、読める番地なら答える。
    #[test]
    fn priorities_of_any_count_are_answered(count in -2i32..8) {
        let mut host = crate::view::testing::Host::new();
        let at = sake_mem::guest::Va::new(0x100);
        proptest::prop_assert!(super::prioritize_textures(host.view(), (sake_winapi::args::GlInt(count), at, at)).is_ok());
    }
}
