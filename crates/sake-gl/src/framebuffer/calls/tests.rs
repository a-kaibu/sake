//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};

use super::*;
use crate::view::testing::Host;

/// 名前を書く番地。
const AT: Va = Va::new(0x100);

proptest! {
    /// 作った名前は、結ぶまではどちらでもなく、結べば付けて描ける形になり、消せば無くなる。
    #[test]
    fn calls_make_attach_and_delete(width in 1i32..16, height in 1i32..16) {
        let mut host = Host::new();
        gen_framebuffers(host.view(), (GlInt(1), AT)).unwrap();
        let frame = GlEnum(host.word(AT));
        prop_assert_eq!(is_framebuffer(host.view(), (frame,)).unwrap().value, 0);
        bind_framebuffer(host.view(), (GlEnum(0x8d40), frame)).unwrap();
        prop_assert_eq!(is_framebuffer(host.view(), (frame,)).unwrap().value, 1);
        gen_renderbuffers(host.view(), (GlInt(1), Va::new(0x110))).unwrap();
        let buffer = GlEnum(u32::from(host.bytes(Va::new(0x110), 1)[0]));
        bind_renderbuffer(host.view(), (GlEnum(0x8d41), buffer)).unwrap();
        prop_assert_eq!(is_renderbuffer(host.view(), (buffer,)).unwrap().value, 1);
        renderbuffer_storage(host.view(), (GlEnum(0x8d41), GlEnum(0x8058), GlInt(width), GlInt(height))).unwrap();
        renderbuffer_parameter(host.view(), (GlEnum(0x8d41), GlEnum(0x8d42), AT)).unwrap();
        prop_assert_eq!(host.word(AT), width.cast_unsigned());
        renderbuffer_storage_multisample(host.view(), (GlEnum(0x8d41), GlInt(3), GlEnum(0x8058), GlInt(width), GlInt(height))).unwrap();
        renderbuffer_parameter(host.view(), (GlEnum(0x8d41), GlEnum(0x8cab), AT)).unwrap();
        prop_assert_eq!(host.word(AT), 4);
        renderbuffer_storage(host.view(), (GlEnum(0x8d41), GlEnum(0x8058), GlInt(width), GlInt(height))).unwrap();
        framebuffer_renderbuffer(host.view(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0x8d41), buffer)).unwrap();
        attachment_parameter(host.view(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0x8cd1), AT)).unwrap();
        prop_assert_eq!(host.word(AT), buffer.0);
        prop_assert_eq!(check_status(host.view(), (GlEnum(0x8d40),)).unwrap().value, 0x8cd5);
        texture_2d(host.view(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0x0de1), GlEnum(0), GlInt(0))).unwrap();
        prop_assert_eq!(check_status(host.view(), (GlEnum(0x8d40),)).unwrap().value, 0x8cd7);
        gen_renderbuffers(host.view(), (GlInt(-1), AT)).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
        delete_renderbuffers(host.view(), (GlInt(1), Va::new(0x110))).unwrap();
        prop_assert_eq!(is_renderbuffer(host.view(), (buffer,)).unwrap().value, 0);
        bind_framebuffer(host.view(), (GlEnum(0x8d40), GlEnum(0))).unwrap();
        host.memory.extend(frame.0.to_le_bytes().into_iter().zip(0x120..).map(|(byte, at)| (at, byte)));
        delete_framebuffers(host.view(), (GlInt(1), Va::new(0x120))).unwrap();
        prop_assert_eq!(is_framebuffer(host.view(), (frame,)).unwrap().value, 0);
    }
}

proptest! {
    /// glFramebufferTexture は、無いテクスチャと段の外を GL_INVALID_VALUE にし、名前が 0 なら段を見ずに外す。
    #[test]
    fn whole_textures_need_a_texture(name in 2u32..40, level in any::<i32>()) {
        let mut host = Host::new();
        gen_framebuffers(host.view(), (GlInt(1), AT)).unwrap();
        let frame = GlEnum(host.word(AT));
        bind_framebuffer(host.view(), (GlEnum(0x8d40), frame)).unwrap();
        whole_texture(host.view(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(name), GlInt(level))).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
        whole_texture(host.view(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0), GlInt(level))).unwrap();
        prop_assert_eq!(host.context.ask_error(), None);
        prop_assert_eq!(check_status(host.view(), (GlEnum(0x8d40),)).unwrap().value, 0x8cd7);
    }
}
