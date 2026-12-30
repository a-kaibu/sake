//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;

use super::*;
use crate::view::testing::Host;

/// GL_FLOAT。
const FLOAT: GlEnum = GlEnum(0x1406);
/// 番地を書く所。
const AT: Va = Va::new(0x100);

/// 名前 `name` の番地。
fn place(host: &mut Host, name: u32) -> u32 {
    get_pointerv(host.view(), (GlEnum(name), AT)).unwrap();
    host.word(AT)
}

proptest! {
    /// 覚えた番地は名前で読め、積んで戻せば前の番地になる。
    #[test]
    fn pointers_are_kept_and_answered(at in 1u32..0x1000, stride in 0i32..64) {
        let mut host = Host::new();
        let given = Va::new(at);
        vertex_pointer(host.view(), (GlInt(2), FLOAT, GlInt(stride), given)).unwrap();
        color_pointer(host.view(), (GlInt(3), FLOAT, GlInt(stride), given)).unwrap();
        tex_coord_pointer(host.view(), (GlInt(2), FLOAT, GlInt(stride), given)).unwrap();
        normal_pointer(host.view(), (FLOAT, GlInt(stride), given)).unwrap();
        index_pointer(host.view(), (FLOAT, GlInt(stride), given)).unwrap();
        edge_flag_pointer(host.view(), (GlInt(stride), given)).unwrap();
        for name in [0x808e, 0x8090, 0x8092, 0x808f, 0x8091, 0x8093] {
            prop_assert_eq!(place(&mut host, name), at);
        }
        client_active_texture(host.view(), (GlEnum(0x84c0),)).unwrap();
        push_client_attrib(host.view(), (GlBits(u32::MAX),)).unwrap();
        enable_client_state(host.view(), (GlEnum(0x8074),)).unwrap();
        disable_client_state(host.view(), (GlEnum(0x8074),)).unwrap();
        interleaved_arrays(host.view(), (GlEnum(0x2a20), GlInt(stride), Va::new(at ^ 0x4000))).unwrap();
        prop_assert_eq!(place(&mut host, 0x808e), at ^ 0x4000);
        pop_client_attrib(host.view(), ()).unwrap();
        prop_assert_eq!(place(&mut host, 0x808e), at);
        prop_assert_eq!(host.context.ask_error(), None);
    }
}
