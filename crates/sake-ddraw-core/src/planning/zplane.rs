//! 深度バッファの面を作る。

use sake_raster::surface::plane::{Cell, Format};

use super::formats::VIDEO_ALIGN;
use super::{Offer, given_format};
use crate::codes::{DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT};
use crate::creation::{DDPF_STENCILBUFFER, DDPF_ZBUFFER, DDSCAPS_OFFSCREENPLAIN, DDSD_ZBUFFERBITDEPTH, Request};
use crate::wire::{FORMAT_LEN, PixelFormat, SurfaceDesc};

/// 深度の面の形式。
///
/// # 契約
/// - 拒む: DDSURFACEDESC2 の版で、深度の形式でないかマスクの無い形式、前の版で 8 ビットに満たないか深さの分からない記述は DDERR_INVALIDPARAMS。15 ビットと、前の版で 8・16・24・32 のほかの深さは DDERR_INVALIDPIXELFORMAT @test(sake::guests dddepth::the_default_host_matches_windows)
/// - 後: 記述が返す形式と、作れる場所。DDSCAPS_OFFSCREENPLAIN の面はどこにも作れない @test(sake::guests dddepth::the_default_host_matches_windows)
pub(super) fn depth(asked_for: &Request, desc: &SurfaceDesc) -> Result<Offer, u32> {
    let offer = if asked_for.long {
        let Some(asked) = given_format(asked_for, desc) else { return Err(DDERR_INVALIDPARAMS) };
        let PixelFormat { size: _, flags, four_cc: _, bits, masks: [stencil_bits, depth, stencil, _] } = *asked;
        // 実機: 深度の形式は FourCC を読まない。
        let described = PixelFormat { four_cc: 0, ..*asked };
        if flags & DDPF_ZBUFFER == 0 || depth == 0 || flags & DDPF_STENCILBUFFER != 0 && stencil_bits == 0 {
            return Err(DDERR_INVALIDPARAMS);
        }
        if bits == 15 {
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
        // ビデオメモリの 24 ビットの深度は 1 画素に 4 バイト。
        let Some(cell) = (match bits {
            16 => Some(Cell::Bits16),
            24 | 32 => Some(Cell::Bits32),
            _ => None,
        }) else {
            return Ok(Offer { described, format: Format::Raw(Cell::Bits8), system: false, video: None });
        };
        let video = matches!(
            (flags, bits, stencil_bits, depth, stencil),
            (DDPF_ZBUFFER, 16, 0, 0xffff, 0) | (DDPF_ZBUFFER, 24, 0, 0xff_ffff, 0) | (DDPF_ZBUFFER, 32, 0, 0xff_ffff | 0xffff_ff00, 0) | (0x4400, 32, 8, 0xff_ffff, 0xff00_0000) | (0x4400, 32, 8, 0xffff_ff00, 0xff)
        );
        Offer { described, format: Format::Raw(cell), system: bits != 24, video: video.then_some(VIDEO_ALIGN) }
    } else {
        // 実機: 深さのほかの欄は指定したままで、深度のマスクだけを深さから決め直す。
        let given = given_format(asked_for, desc).copied();
        let asked = match given {
            Some(format) if format.flags & (DDPF_ZBUFFER | DDPF_STENCILBUFFER) == DDPF_ZBUFFER => format,
            None if asked_for.has(DDSD_ZBUFFERBITDEPTH) => PixelFormat { size: FORMAT_LEN, flags: DDPF_ZBUFFER, four_cc: 0, bits: desc.mipmaps, masks: [0; 4] },
            Some(_) | None => return Err(DDERR_INVALIDPARAMS),
        };
        let bits = asked.bits;
        if bits < 8 {
            return Err(DDERR_INVALIDPARAMS);
        }
        let (cell, mask, system, video) = match bits {
            8 => (Cell::Bits8, 0xff, false, false),
            16 => (Cell::Bits16, 0xffff, true, true),
            24 => (Cell::Bits24, 0xff_ffff, false, true),
            32 => (Cell::Bits32, 0xffff_ffff, true, false),
            _ => return Err(DDERR_INVALIDPIXELFORMAT),
        };
        let [red, _, blue, alpha] = asked.masks;
        let described = PixelFormat { four_cc: 0, masks: [red, mask, blue, alpha], ..asked };
        let video = video && asked.flags == DDPF_ZBUFFER;
        Offer { described, format: Format::Raw(cell), system, video: video.then_some(VIDEO_ALIGN) }
    };
    let plain = asked_for.caps(DDSCAPS_OFFSCREENPLAIN);
    Ok(Offer { system: offer.system && !plain, video: offer.video.filter(|_| !plain), ..offer })
}
