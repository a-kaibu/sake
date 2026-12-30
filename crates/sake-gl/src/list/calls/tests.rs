//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;

use super::*;
use crate::view::testing::Host;

/// GL_COMPILE。
const COMPILE: GlEnum = GlEnum(0x1300);

proptest! {
    /// 取った名前はリストで、作り直しても消せば無くなる。負の数は誤り。
    #[test]
    fn lists_are_made_and_deleted(count in 1i32..16) {
        let mut host = Host::new();
        let first = GlEnum(gen_lists(host.view(), (GlInt(count),)).unwrap().value);
        prop_assert_eq!(is_list(host.view(), (first,)).unwrap().value, 1);
        new_list(host.view(), (first, COMPILE)).unwrap();
        end_list(host.view(), ()).unwrap();
        delete_lists(host.view(), (first, GlInt(count))).unwrap();
        prop_assert_eq!(is_list(host.view(), (first,)).unwrap().value, 0);
        prop_assert_eq!(gen_lists(host.view(), (GlInt(-1),)).unwrap().value, 0);
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
        new_list(host.view(), (GlEnum(u32::MAX), COMPILE)).unwrap();
        end_list(host.view(), ()).unwrap();
        let last = delete_lists(host.view(), (GlEnum(u32::MAX), GlInt(1)));
        prop_assert!(matches!(last, Err(Halt::Refused(_))));
    }
}
