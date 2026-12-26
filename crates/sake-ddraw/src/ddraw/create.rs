//! CreateSurface の規則: 記述から、作る面を決めるか、返すエラーを決める。
//!
//! ここはゲストのメモリにも面の表にも触れない。規則は Windows 実機の出力 (guest/ddcreate.golden・guest/ddformat.golden・
//! guest/ddmips.golden・guest/dddepth.golden と、決まった乱数の組の guest/ddmany.golden) で確かめる。実機は一つの記述に
//! いくつも誤りがあるときに返すエラーが決まっているので、検査の順も規則のうちである。

#[cfg(kani)]
mod proofs;

use sake_ddraw_core::creation::{
    DDPF_STENCILBUFFER, DDPF_YUV_ON_RGB, DDPF_ZBUFFER, DDSCAPS_3DDEVICE, DDSCAPS_FLIP, DDSCAPS_MIPMAP, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_PRIMARYSURFACE, DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE,
    DDSCAPS_VIDEOMEMORY, DDSCAPS_VISIBLE, DDSCAPS_ZBUFFER, DDSCAPS_EXECUTEBUFFER, DDSCAPS2_CUBEMAP, DDSCAPS2_FACES, DDSCAPS2_HINTANTIALIASING, DDSCAPS2_MANAGED, DDSD_CKSRCBLT, DDSD_OTHER_KEYS, DDSD_PIXELFORMAT, DDSD_TEXTURESTAGE,
    DDSD_ZBUFFERBITDEPTH, Given, Refusal, Request, root_caps2, root_kind, video_caps,
};
use sake_num::{Absent, OrAbsent as _};
use sake_raster::surface::plane::{Cell, Format};

use super::api::{DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT, DDERR_NOCOLORKEYHW, E_NOTIMPL, E_OUTOFMEMORY};
use super::desc::{Caps2, FORMAT_LEN, PixelFormat, SurfaceDesc};
use super::faces::DrawVersion;
use super::formats::{DDPF_FOURCC, DDPF_RGB, DISPLAY, Known, VIDEO_ALIGN, known};
use super::query::DescForm;

const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0250;
const DDERR_OUTOFVIDEOMEMORY: u32 = 0x8876_017c;

/// 記述にそのまま残る、意味の無い旗 (実機: GetSurfaceDesc が返す)。
pub(super) const DDSD_KEPT: u32 = 0x20_0000;
/// ビデオメモリのテクスチャの辺の上限。
const LARGEST_TEXTURE: u32 = 16384;

/// 画素を持つ面の大きさと並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Pixels {
    pub(super) width: u32,
    pub(super) height: u32,
    /// 画素のメモリに置く形式。
    pub(super) format: Format,
    /// 行の幅の単位。
    pub(super) align: u32,
}

/// 作る面の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Body {
    /// 画面の大きさの主面。
    Screen,
    /// 大きさと形式を決めた面。
    Pixels(Pixels),
    /// 実行バッファ (DDSCAPS_EXECUTEBUFFER)。バイト数だけを持つ。
    Commands(u32),
}

/// 一回の CreateSurface で作る面の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    /// 一つの面。
    One,
    /// Flip の連鎖の、裏の面の数。
    Chain(u32),
    /// ミップマップとキューブマップの面の組。
    Parts {
        /// ミップマップの段の数 (DDSCAPS_MIPMAP の無いキューブマップなら 1)。
        levels: u32,
        /// キューブマップの面の旗 (キューブマップでなければ 0)。
        faces: u32,
    },
}

/// 作る面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(super) body: Body,
    pub(super) group: Group,
    /// 根の面の性質。
    pub(super) caps: Caps2,
    /// 記述が返す画素の形式。
    pub(super) described: PixelFormat,
    /// 根の面のミップマップの段の数 (DDSCAPS_MIPMAP の面だけ)。
    pub(super) mipmaps: Option<u32>,
    /// 転送元の色のキー。
    pub(super) key: Option<u32>,
    /// テクスチャの段 (DDSD_TEXTURESTAGE)。
    pub(super) stage: Option<u32>,
    /// 記述にそのまま残る旗。
    pub(super) kept: u32,
}

/// 深度の面の形式。
///
/// # 契約
/// - 拒む: DDSURFACEDESC2 の版で、深度の形式でないかマスクの無い形式、前の版で 8 ビットに満たないか深さの分からない記述は DDERR_INVALIDPARAMS。15 ビットと、前の版で 8・16・24・32 のほかの深さは DDERR_INVALIDPIXELFORMAT @test(sake::guests dddepth::the_default_host_matches_windows)
/// - 後: 記述が返す形式と、作れる場所。DDSCAPS_OFFSCREENPLAIN の面はどこにも作れない @test(sake::guests dddepth::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
fn depth(asked_for: &Request, desc: &SurfaceDesc) -> Result<Offer, u32> {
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

/// 深度でない面の形式。
///
/// # 契約
/// - 拒む: 深度の形式は DDERR_INVALIDPARAMS、色と YUV を兼ねる形式とビット数の無い DDPF_RGB は DDERR_INVALIDPIXELFORMAT @test(sake::guests dddepth::the_default_host_matches_windows)
/// - 後: 記述が返す形式と、面の種類で作れる場所。形式の指定が無ければどちらにも作れる表示の形式 @test(sake::guests ddformat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
fn color(asked_for: &Request, desc: &SurfaceDesc) -> Result<Offer, u32> {
    let Some(asked) = given_format(asked_for, desc) else { return Ok(Offer { described: DISPLAY, format: Format::Rgb32, system: true, video: Some(VIDEO_ALIGN) }) };
    if asked.flags & DDPF_ZBUFFER != 0 {
        return Err(DDERR_INVALIDPARAMS);
    }
    if asked.flags == DDPF_YUV_ON_RGB || asked.flags & DDPF_RGB != 0 && asked.bits == 0 {
        return Err(DDERR_INVALIDPIXELFORMAT);
    }
    let described = PixelFormat { four_cc: if asked.flags & DDPF_FOURCC != 0 { asked.four_cc } else { 0 }, ..*asked };
    let Some(Known { format, offers, .. }) = known(asked) else { return Ok(Offer { described, format: Format::Rgb32, system: false, video: None }) };
    let (plain, texture, target) = (asked_for.caps(DDSCAPS_OFFSCREENPLAIN), asked_for.caps(DDSCAPS_TEXTURE), asked_for.caps(DDSCAPS_3DDEVICE));
    // 種類の無いシステムメモリの面は、表示と同じ形式だけを受ける。
    let system = if texture { offers.texture } else if plain { offers.plain } else { asked.flags == DDPF_RGB && format == Format::Rgb32 };
    let video = if target {
        offers.target.then_some(VIDEO_ALIGN)
    } else if texture {
        offers.video_texture.then_some(VIDEO_ALIGN)
    } else if plain {
        offers.video_plain
    } else {
        offers.video_plain.or(offers.video_texture.then_some(VIDEO_ALIGN))
    };
    Ok(Offer { described, format, system, video })
}

/// 記述の指定した画素の形式。
const fn given_format<'a>(asked: &Request, desc: &'a SurfaceDesc) -> Option<&'a PixelFormat> {
    if asked.has(DDSD_PIXELFORMAT) { Some(&desc.format) } else { None }
}

/// 検査の読む値。
const fn request(version: DrawVersion, desc: &SurfaceDesc) -> Request {
    let Caps2 { caps, caps2, caps3, caps4 } = desc.caps;
    let format = if desc.flags & DDSD_PIXELFORMAT != 0 { Some(Given { flags: desc.format.flags, bits: desc.format.bits, four_cc: desc.format.four_cc }) } else { None };
    Request {
        first: matches!(version, DrawVersion::First),
        long: matches!(version.surface().form(), DescForm::Second),
        seventh: matches!(version, DrawVersion::Seventh),
        flags: desc.flags,
        caps,
        caps2,
        caps3,
        caps4,
        width: desc.width,
        height: desc.height,
        mipmaps: desc.mipmaps,
        back_buffers: desc.back_buffers,
        format,
    }
}

/// 形式と、作れる場所。
#[derive(Clone, Copy)]
struct Offer {
    /// 記述が返す形式。
    described: PixelFormat,
    format: Format,
    system: bool,
    /// ビデオメモリに作れるなら、行の幅の単位。
    video: Option<u32>,
}

/// 記述 `desc` で、`version` の DirectDraw が作る面。`exclusive` は排他の協調レベルか。
///
/// # 契約
/// - 拒む: 実機の作らない記述なら、実機と同じ順で見つけたエラー @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddformat::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests dddepth::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
/// - 後: 作る面。大きさは 1 から 65535、裏の面と段の数は 1 以上、場所の旗はシステムメモリか、ビデオメモリと装置の側かの一つ @kani(ddraw_surface_plans_are_consistent)
///
/// 篩型で絞らない: 記述はどの値でも (拒むものは名前で拒む)
pub(super) fn plan(version: DrawVersion, desc: &SurfaceDesc, exclusive: bool) -> Result<Plan, u32> {
    let asked = request(version, desc);
    asked.check().map_err(Refusal::code)?;
    // 実機: 旗は、同じ場所を指す画素の形式の大きさの欄が 0 でないときだけ残る (guest/ddfvf.golden)。
    let kept = if asked.long && desc.format.size != 0 { desc.flags & DDSD_KEPT } else { 0 };
    let key = asked.has(DDSD_CKSRCBLT).then_some(desc.src_blt.low);
    let stage = (asked.long && asked.has(DDSD_TEXTURESTAGE)).then_some(desc.texture_stage);
    // 根の面は、キューブマップの面のうち一番下の旗の面。
    let caps2 = root_caps2(asked.caps2);
    let with = |caps: u32| Caps2 { caps, caps2, ..desc.caps };
    let group = if asked.caps(DDSCAPS_FLIP) { Group::Chain(desc.back_buffers) } else { Group::One };
    let kind = root_kind(asked.caps);
    if asked.caps(DDSCAPS_PRIMARYSURFACE) {
        asked.screen(exclusive).map_err(Refusal::code)?;
        let place = if asked.caps(DDSCAPS_SYSTEMMEMORY) { DDSCAPS_SYSTEMMEMORY } else { video_caps(asked.caps) };
        return Ok(Plan { body: Body::Screen, group, caps: with(kind | place | DDSCAPS_VISIBLE), described: DISPLAY, mipmaps: None, key, stage, kept });
    }
    asked.sizes().map_err(Refusal::code)?;
    let offer = if asked.caps(DDSCAPS_ZBUFFER) { depth(&asked, desc)? } else { color(&asked, desc)? };
    // 転送元のキーは一つの値だけで、範囲は指定できない。
    if asked.has(DDSD_OTHER_KEYS) || asked.has(DDSD_CKSRCBLT) && desc.src_blt.low != desc.src_blt.high {
        return Err(DDERR_NOCOLORKEYHW);
    }
    if asked.caps(DDSCAPS_EXECUTEBUFFER) {
        if asked.caps(DDSCAPS_VIDEOMEMORY) {
            return Err(if offer.video.is_some() { E_OUTOFMEMORY } else { DDERR_INVALIDPIXELFORMAT });
        }
        if key.is_some() {
            return Err(DDERR_INVALIDSURFACETYPE);
        }
        let bytes = desc.width.next_multiple_of(4);
        return Ok(Plan { body: Body::Commands(bytes), group: Group::One, caps: with(kind | DDSCAPS_SYSTEMMEMORY), described: PixelFormat { size: FORMAT_LEN, ..PixelFormat::default() }, mipmaps: None, key, stage, kept });
    }
    let video = place(&asked, &offer)?;
    if key.is_some() && asked.caps(DDSCAPS_ZBUFFER) {
        return Err(DDERR_INVALIDSURFACETYPE);
    }
    if asked.caps2(DDSCAPS2_HINTANTIALIASING) && video.is_some() {
        return Err(DDERR_OUTOFVIDEOMEMORY);
    }
    // 種類の無いシステムメモリの面だけ、行の幅は 4 の倍数。
    let typed = asked.caps(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_TEXTURE | DDSCAPS_ZBUFFER);
    let system_align = if typed { 8 } else { 4 };
    // ビデオメモリの DXT のテクスチャは、まとまりの行を詰めて並べる。
    let packed = asked.caps(DDSCAPS_TEXTURE) && matches!(offer.format, Format::Raw(Cell::Block8 | Cell::Block16));
    let align = match video {
        Some(_) if packed => 8,
        Some(align) => align,
        None => system_align,
    };
    let place = if video.is_some() { video_caps(asked.caps) } else { DDSCAPS_SYSTEMMEMORY };
    // 実機: システムメモリの FourCC の面の記述は、ビット数が 0。
    let coded = offer.described.flags & DDPF_FOURCC != 0;
    let described = PixelFormat { bits: if coded && (video.is_none() || asked.caps(DDSCAPS_ZBUFFER)) { 0 } else { offer.described.bits }, ..offer.described };
    let mipmaps = asked.caps(DDSCAPS_MIPMAP).then(|| asked.levels());
    let faces = if asked.caps2(DDSCAPS2_CUBEMAP) { asked.caps2 & DDSCAPS2_FACES } else { 0 };
    let group = match group {
        Group::One if faces != 0 || mipmaps.is_some_and(|levels| levels > 1) => Group::Parts { levels: mipmaps.absent(Absent::Omitted, 1), faces },
        Group::One | Group::Chain(_) | Group::Parts { .. } => group,
    };
    let body = Body::Pixels(Pixels { width: desc.width, height: desc.height, format: offer.format, align });
    Ok(Plan { body, group, caps: Caps2 { caps2, ..with(kind | place) }, described, mipmaps, key, stage, kept })
}

/// 作る場所。ビデオメモリなら行の幅の単位。
///
/// # 契約
/// - 拒む: 指定した場所に作れない形式は、システムメモリなら DDERR_INVALIDPIXELFORMAT、ビデオメモリなら E_NOTIMPL。大きすぎるビデオメモリのテクスチャと、どちらにも作れない形式は DDERR_INVALIDPIXELFORMAT @test(sake::guests ddformat::the_default_host_matches_windows)
/// - 後: 指定した場所。指定が無ければビデオメモリ、そこに作れなければシステムメモリ @test(sake::guests ddformat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
fn place(asked_for: &Request, offer: &Offer) -> Result<Option<u32>, u32> {
    let named = asked_for.caps(DDSCAPS_VIDEOMEMORY);
    let system = asked_for.caps(DDSCAPS_SYSTEMMEMORY) || asked_for.caps2(DDSCAPS2_MANAGED) || asked_for.caps2(DDSCAPS2_HINTANTIALIASING) && !named;
    let large = asked_for.width.max(asked_for.height) > LARGEST_TEXTURE;
    if named && !system && asked_for.caps(DDSCAPS_TEXTURE) && large {
        return Err(DDERR_INVALIDPIXELFORMAT);
    }
    // 実機: 深度の面は、dwCaps3 の下の 8 ビット (標本の数) を指定するとビデオメモリに作れない。
    let video = if asked_for.caps(DDSCAPS_ZBUFFER) && asked_for.caps3 & 0xff != 0 { None } else { offer.video };
    match video {
        Some(align) if !system => Ok(Some(align)),
        None if named && !system => Err(E_NOTIMPL),
        Some(_) | None if offer.system => Ok(None),
        Some(_) | None => Err(DDERR_INVALIDPIXELFORMAT),
    }
}
