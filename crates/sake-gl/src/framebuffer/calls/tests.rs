//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_geom::Size;
use sake_mem::guest::Va;
use sake_ordered::BTreeMap;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::guest::Guest;

use std::num::NonZeroU32;

use super::*;
use crate::format::Number;

/// 名前を書く番地。
const AT: Va = Va::new(0x100);

/// 一つの文脈と、256 バイトのゲストのメモリ。
struct Host {
    context: Context,
    shared: Shared,
    memory: BTreeMap<u32, u8>,
}

impl Host {
    fn new() -> Host {
        let context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        Host { context, shared: Shared::default(), memory: (0x100..0x200).map(|at| (at, 0)).collect() }
    }

    fn fbo(&mut self) -> Fbo<'_> {
        Fbo { current: Some((&mut self.context, &mut self.shared)), guest: Guest::new(&mut self.memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1))) }
    }

    /// 番地 `at` のバイト。
    fn byte(&self, at: u32) -> u8 {
        self.memory.get(&at).copied().unwrap()
    }

    /// 番地 `AT` の語。
    fn word(&self) -> u32 {
        u32::from_le_bytes([0x100, 0x101, 0x102, 0x103].map(|at| self.byte(at)))
    }
}

proptest! {
    /// 作った名前は、結ぶまではどちらでもなく、結べば付けて描ける形になり、消せば無くなる。
    #[test]
    fn calls_make_attach_and_delete(width in 1i32..16, height in 1i32..16) {
        let mut host = Host::new();
        gen_framebuffers(host.fbo(), (GlInt(1), AT)).unwrap();
        let frame = GlEnum(host.word());
        prop_assert_eq!(is_framebuffer(host.fbo(), (frame,)).unwrap().value, 0);
        bind_framebuffer(host.fbo(), (GlEnum(0x8d40), frame)).unwrap();
        prop_assert_eq!(is_framebuffer(host.fbo(), (frame,)).unwrap().value, 1);
        gen_renderbuffers(host.fbo(), (GlInt(1), Va::new(0x110))).unwrap();
        let buffer = GlEnum(u32::from(host.byte(0x110)));
        bind_renderbuffer(host.fbo(), (GlEnum(0x8d41), buffer)).unwrap();
        prop_assert_eq!(is_renderbuffer(host.fbo(), (buffer,)).unwrap().value, 1);
        renderbuffer_storage(host.fbo(), (GlEnum(0x8d41), GlEnum(0x8058), GlInt(width), GlInt(height))).unwrap();
        renderbuffer_parameter(host.fbo(), (GlEnum(0x8d41), GlEnum(0x8d42), AT)).unwrap();
        prop_assert_eq!(host.word(), width.cast_unsigned());
        framebuffer_renderbuffer(host.fbo(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0x8d41), buffer)).unwrap();
        attachment_parameter(host.fbo(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0x8cd1), AT)).unwrap();
        prop_assert_eq!(host.word(), buffer.0);
        prop_assert_eq!(check_status(host.fbo(), (GlEnum(0x8d40),)).unwrap().value, 0x8cd5);
        texture_2d(host.fbo(), (GlEnum(0x8d40), GlEnum(0x8ce0), GlEnum(0x0de1), GlEnum(0), GlInt(0))).unwrap();
        prop_assert_eq!(check_status(host.fbo(), (GlEnum(0x8d40),)).unwrap().value, 0x8cd7);
        gen_renderbuffers(host.fbo(), (GlInt(-1), AT)).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
        delete_renderbuffers(host.fbo(), (GlInt(1), Va::new(0x110))).unwrap();
        prop_assert_eq!(is_renderbuffer(host.fbo(), (buffer,)).unwrap().value, 0);
        bind_framebuffer(host.fbo(), (GlEnum(0x8d40), GlEnum(0))).unwrap();
        host.memory.extend(frame.0.to_le_bytes().into_iter().zip(0x120..).map(|(byte, at)| (at, byte)));
        delete_framebuffers(host.fbo(), (GlInt(1), Va::new(0x120))).unwrap();
        prop_assert_eq!(is_framebuffer(host.fbo(), (frame,)).unwrap().value, 0);
    }
}
