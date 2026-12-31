//! CreateSurface の規則: 記述から、作る面を決めるか、返すエラーを決める。
//!
//! ここはゲストのメモリにも面の表にも触れない。規則は Windows 実機の出力 (guest/ddcreate.golden・guest/ddformat.golden・
//! guest/ddmips.golden・guest/dddepth.golden と、決まった乱数の組の guest/ddmany.golden) で確かめる。実機は一つの記述に
//! いくつも誤りがあるときに返すエラーが決まっているので、検査の順も規則のうちである。

pub mod formats;
mod shade;
mod zplane;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_raster::geom::Size;
use sake_save::Save;
use sake_raster::surface::plane::{Cell, Format, Plane};
use sake_winapi::step::Halt;

use crate::cases::DdrawCase;
use crate::codes::{DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT, DDERR_NOCOLORKEYHW, E_NOTIMPL, E_OUTOFMEMORY};
use crate::creation::{
    DDPF_YUV_ON_RGB, DDPF_ZBUFFER, DDSCAPS_3DDEVICE, DDSCAPS_EXECUTEBUFFER, DDSCAPS_FLIP, DDSCAPS_MIPMAP, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_PRIMARYSURFACE, DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY,
    DDSCAPS_VISIBLE, DDSCAPS_ZBUFFER, DDSCAPS2_HINTANTIALIASING, DDSCAPS2_MANAGED, DDSD_CKSRCBLT, DDSD_OTHER_KEYS, DDSD_PIXELFORMAT, DDSD_TEXTURESTAGE, Given, Kept, Refusal, Request, cube_faces, root_caps2, root_kind, video_caps,
};
use crate::device7::broken;
use crate::faces::{DescForm, DrawVersion};
use crate::surface::Traits;
use crate::wire::{Caps2, FORMAT_LEN, PixelFormat, SurfaceDesc};
use formats::{DDPF_FOURCC, DDPF_RGB, DISPLAY, Known, VIDEO_ALIGN, known};

use zplane::depth;

const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0250;
const DDERR_OUTOFVIDEOMEMORY: u32 = 0x8876_017c;

/// ビデオメモリのテクスチャの辺の上限。
const LARGEST_TEXTURE: u32 = 16384;

pub use shade::shaded;

/// 画素を持つ面の大きさと並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Pixels {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 画素のメモリに置く形式。
    pub format: Format,
    /// 行の幅の単位。
    pub align: u32,
}

/// 作る面の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Body {
    /// 画面の大きさの主面。
    Screen,
    /// 大きさと形式を決めた面。
    Pixels(Pixels),
    /// 実行バッファ (DDSCAPS_EXECUTEBUFFER)。バイト数だけを持つ。
    Commands(u32),
}

/// 一回の CreateSurface で作る面の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Group {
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// 中身。
    pub body: Body,
    /// 面の並び。
    pub group: Group,
    /// 根の面の性質。
    pub caps: Caps2,
    /// 記述が返す画素の形式。
    pub described: PixelFormat,
    /// 根の面のミップマップの段の数 (DDSCAPS_MIPMAP の面だけ)。
    pub mipmaps: Option<u32>,
    /// 転送元の色のキー。
    pub key: Option<u32>,
    /// テクスチャの段 (DDSD_TEXTURESTAGE)。
    pub stage: Option<u32>,
    /// 記述にそのまま残る旗。
    pub kept: u32,
}

impl Plan {
    /// 面が持つ性質。
    #[must_use]
    pub const fn traits(&self) -> Traits {
        let Plan { body: _, group: _, caps, described, mipmaps, key, stage, kept } = *self;
        Traits { caps, described, mipmaps, key, stage, kept }
    }
}

/// 深度でない面の形式。
///
/// # 契約
/// - 拒む: 深度の形式は DDERR_INVALIDPARAMS、色と YUV を兼ねる形式とビット数の無い DDPF_RGB は DDERR_INVALIDPIXELFORMAT @test(sake::guests dddepth::the_default_host_matches_windows)
/// - 後: 記述が返す形式と、面の種類で作れる場所。形式の指定が無ければどちらにも作れる表示の形式 @test(sake::guests ddformat::the_default_host_matches_windows)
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
pub fn plan(version: DrawVersion, desc: &SurfaceDesc, exclusive: bool) -> Result<Plan, u32> {
    let asked = request(version, desc);
    asked.check().map_err(Refusal::code)?;
    // 実機: 旗は、同じ場所を指す画素の形式の大きさの欄が 0 でないときだけ残る (guest/ddfvf.golden)。
    let kept = Kept { flags: desc.flags, format_size: desc.format.size }.created(asked.long);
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
    let faces = cube_faces(asked.caps2);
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

/// 画面の並び (実機: 1024×768 なら行の幅 4096)。
///
/// # Errors
///
/// 画面の大きさが面にできなければ内部の不変条件の違反。
pub fn screen(Size { width, height }: Size<i32>) -> Result<Plane, Halt> {
    let width = u32::try_from(width).map_err(|_| broken("画面の幅"))?;
    let height = u32::try_from(height).map_err(|_| broken("画面の高さ"))?;
    Plane::surface(Size { width, height }, Format::Rgb32).ok_or(broken("画面の大きさ"))
}

/// 画面の大きさが `size` のときの、根の面の画素の並び。
///
/// # Errors
///
/// 画面の大きさが面にできなければ内部の不変条件の違反、全体のバイト数が 32 ビットに収まらない面は扱わない使い方。
///
/// # 契約
/// - 後: 主面なら画面の並び、実行バッファなら一行のバイト列、ほかは計画の大きさ・形式・行の幅の単位の並び @test(sake::guests ddmany::the_default_host_matches_windows)
pub fn root_plane(size: Size<i32>, plan: &Plan) -> Result<Plane, Halt> {
    let large = || Halt::Refused(DdrawCase::SurfaceTooLarge.into());
    match plan.body {
        Body::Screen => screen(size),
        Body::Commands(bytes) => Plane::aligned(Size { width: bytes, height: 1 }, Format::Raw(Cell::Bits8), 4).ok_or_else(large),
        Body::Pixels(Pixels { width, height, format, align }) => Plane::aligned(Size { width, height }, format, align).ok_or_else(large),
    }
}
