//! CreateSurface の計画 ([`super::plan`]) の検査。面を作ることとゲストの読み書きではなく docs/proofs.tsv の範囲。

use crate::win::ddraw::faces::DrawVersion;
use crate::win::ddraw::proofs::any_draw;
use crate::win::ddraw::{DDSCAPS_LOCALVIDMEM, DDSCAPS_NONLOCALVIDMEM, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY};

/// 試しの記述: 大きさ 16×16 の R5G6B5 の面を、性質 `caps` で頼む。作る面の性質か、エラー。
fn planned(caps: u32) -> Result<u32, u32> {
    use crate::win::ddraw::desc::{Caps2, PixelFormat, SurfaceDesc};
    let format = PixelFormat { size: 32, flags: 0x40, four_cc: 0, bits: 16, masks: crate::win::ddraw::formats::colors(crate::win::pixels::Masks::RGB565, 0) };
    let desc = SurfaceDesc { flags: 0x1007, caps: Caps2 { caps, caps2: 0, caps3: 0, caps4: 0 }, width: 16, height: 16, format, ..SurfaceDesc::default() };
    super::plan(DrawVersion::Seventh, &desc, false).map(|plan| plan.caps.caps)
}

/// 面のメモリの場所: 場所の旗の全ての組で、矛盾する組は DDERR_INVALIDCAPS、ほかは名指した旗を持つ面になり、場所はシステムかビデオの一つに決まる。
#[kani::proof]
#[kani::unwind(36)]
fn ddraw_named_memory() {
    let caps: u32 = kani::any();
    kani::assume(caps & !(DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM) == 0);
    let (system, video) = (caps & DDSCAPS_SYSTEMMEMORY != 0, caps & DDSCAPS_VIDEOMEMORY != 0);
    let (local, nonlocal) = (caps & DDSCAPS_LOCALVIDMEM != 0, caps & DDSCAPS_NONLOCALVIDMEM != 0);
    match planned(caps | DDSCAPS_OFFSCREENPLAIN) {
        Ok(made) => {
            assert!(!(system && video) && !(local && nonlocal) && (video || !(local || nonlocal)));
            assert_eq!(made & caps, caps);
            assert_eq!((made & DDSCAPS_SYSTEMMEMORY != 0, made & DDSCAPS_VIDEOMEMORY != 0), (system, !system));
            assert_eq!(made & (DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM), if system { 0 } else if nonlocal { DDSCAPS_NONLOCALVIDMEM } else { DDSCAPS_LOCALVIDMEM });
        }
        Err(error) => {
            assert_eq!(error, 0x8876_0064);
            assert!(system && video || local && nonlocal || !video && (local || nonlocal));
        }
    }
}

/// 面の種類: オフスクリーンとテクスチャの旗の全ての組で、両方なら DDERR_INVALIDCAPS、ほかは名指した旗だけを種類に持つ面になる。
#[kani::proof]
#[kani::unwind(36)]
fn ddraw_surface_kind() {
    const KINDS: u32 = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_TEXTURE;
    let kind: u32 = kani::any();
    kani::assume(kind & !KINDS == 0);
    match planned(kind) {
        Ok(made) => {
            assert!(kind != KINDS);
            assert_eq!(made & KINDS, kind);
        }
        Err(error) => assert_eq!((kind, error), (KINDS, 0x8876_0064)),
    }
}

/// ミップマップの段: 任意の辺で、数え終わりの段の辺は 1 画素で、その次は 0。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_mipmaps_end_at_one_pixel() {
    let side: u32 = kani::any();
    let levels = super::levels_of(side);
    assert_eq!(levels == 0, side == 0);
    if side > 0 {
        assert_eq!(side >> (levels - 1), 1);
    }
}

/// CreateSurface の計画: 任意の性質・旗・大きさ・段と裏の面の数で、作る面の大きさは 1 から 65535、裏の面と段の数は 1 以上、
/// 場所の旗はシステムメモリか、ビデオメモリと装置の側かの一つの、どちらか一方。形式は指定しない面と R5G6B5 と 16 ビットの深度。
#[kani::proof]
#[kani::unwind(36)]
fn ddraw_surface_plans_are_consistent() {
    use super::{Body, Group, Pixels, plan};
    use crate::win::ddraw::desc::{Caps2, ColorKey, PixelFormat, SurfaceDesc};
    let version = any_draw();
    let (flags, caps, caps2, width, height): (u32, u32, u32, u32, u32) = kani::any();
    let (back_buffers, mipmaps, low, high): (u32, u32, u32, u32) = kani::any();
    let format = match kani::any::<u8>() {
        0 => PixelFormat { size: 32, flags: 0x40, four_cc: 0, bits: 16, masks: crate::win::ddraw::formats::colors(crate::win::pixels::Masks::RGB565, 0) },
        _other => PixelFormat { size: 32, flags: 0x400, four_cc: 0, bits: 16, masks: [0, 0xffff, 0, 0] },
    };
    let desc = SurfaceDesc { flags, caps: Caps2 { caps, caps2, caps3: 0, caps4: 0 }, width, height, back_buffers, mipmaps, src_blt: ColorKey { low, high }, format, ..SurfaceDesc::default() };
    let Ok(made) = plan(version, &desc, kani::any()) else { return };
    let system = made.caps.caps & DDSCAPS_SYSTEMMEMORY != 0;
    let (local, remote) = (made.caps.caps & DDSCAPS_LOCALVIDMEM != 0, made.caps.caps & DDSCAPS_NONLOCALVIDMEM != 0);
    assert!(system != (made.caps.caps & DDSCAPS_VIDEOMEMORY != 0));
    assert!(if system { !local && !remote } else { local != remote });
    if let Body::Pixels(Pixels { width, height, format: _, align }) = made.body {
        assert!((1..=0xffff).contains(&width) && (1..=0xffff).contains(&height) && align.is_power_of_two());
    }
    match made.group {
        Group::One => {}
        Group::Chain(backs) => assert!(backs > 0),
        Group::Parts { levels, faces } => assert!(levels > 0 && faces & !0xfc00 == 0 && (faces == 0 || made.caps.caps2 & 0xfc00 == faces & faces.wrapping_neg())),
    }
}
