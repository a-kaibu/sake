//! CreateSurface の規則: 記述から、作る面を決めるか、返すエラーを決める。
//!
//! ここはゲストのメモリにも面の表にも触れない。規則は Windows 実機の出力 (guest/ddcreate.golden・guest/ddformat.golden・
//! guest/ddmips.golden・guest/dddepth.golden と、決まった乱数の組の guest/ddmany.golden) で確かめる。実機は一つの記述に
//! いくつも誤りがあるときに返すエラーが決まっているので、検査の順も規則のうちである。

use super::api::{
    DDERR_INVALIDCAPS, DDERR_INVALIDPARAMS, DDERR_INVALIDPIXELFORMAT, DDERR_NOCOLORKEYHW, DDERR_NOEXCLUSIVEMODE, DDSD_BACKBUFFERCOUNT, DDSD_HEIGHT, DDSD_PIXELFORMAT, DDSD_WIDTH, E_NOTIMPL,
};
use super::blit::{Cell, Format};
use super::desc::{Caps2, FORMAT_LEN, PixelFormat, SurfaceDesc};
use super::faces::DrawVersion;
use super::query::DescForm;
use super::{
    DDSCAPS_3DDEVICE, DDSCAPS_BACKBUFFER, DDSCAPS_COMPLEX, DDSCAPS_FLIP, DDSCAPS_FRONTBUFFER, DDSCAPS_LOCALVIDMEM, DDSCAPS_NONLOCALVIDMEM, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_PRIMARYSURFACE,
    DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, DDSCAPS_VISIBLE, DDSCAPS_ZBUFFER,
};

const DDSCAPS_ALPHA: u32 = 0x2;
const DDSCAPS_OVERLAY: u32 = 0x80;
const DDSCAPS_WRITEONLY: u32 = 0x1_0000;
const DDSCAPS_OWNDC: u32 = 0x4_0000;
pub(super) const DDSCAPS_MIPMAP: u32 = 0x40_0000;
pub(super) const DDSCAPS_EXECUTEBUFFER: u32 = 0x80_0000;
const DDSCAPS_OPTIMIZED: u32 = 0x400_0000;

pub(super) const DDSCAPS2_CUBEMAP: u32 = 0x200;
/// キューブマップの六つの面の旗。
pub(super) const DDSCAPS2_FACES: u32 = 0xfc00;
/// D3DTEXTUREMANAGE と DDSCAPS2_D3DTEXTUREMANAGE の、置き場所を任せるテクスチャ。
const DDSCAPS2_MANAGED: u32 = 0x2_0010;
const DDSCAPS2_HINTANTIALIASING: u32 = 0x40;
pub(super) const DDSCAPS2_MIPMAPSUBLEVEL: u32 = 0x1_0000;
const DDSCAPS2_STEREO: u32 = 0x4_0000;
const DDSCAPS2_VOLUME: u32 = 0x8_0000;
const DDSCAPS2_NOTUSERLOCKABLE: u32 = 0x800_0000;

pub(super) const DDSD_ZBUFFERBITDEPTH: u32 = 0x40;
const DDSD_ALPHABITDEPTH: u32 = 0x80;
const DDSD_LPSURFACE: u32 = 0x800;
pub(super) const DDSD_CKSRCBLT: u32 = 0x1_0000;
pub(super) const DDSD_MIPMAPCOUNT: u32 = 0x2_0000;
pub(super) const DDSD_TEXTURESTAGE: u32 = 0x10_0000;
/// 転送元のキーのほかの、三つの色のキー。
const DDSD_OTHER_KEYS: u32 = 0xe000;

const DDPF_FOURCC: u32 = 0x4;
const DDPF_RGB: u32 = 0x40;
const DDPF_ALPHA: u32 = 0x2;
const DDPF_YUV_ON_RGB: u32 = 0x240;
const DDPF_ZBUFFER: u32 = 0x400;
const DDPF_STENCILBUFFER: u32 = 0x4000;

const DDERR_INVALIDSURFACETYPE: u32 = 0x8876_0250;
const DDERR_NOOVERLAYHW: u32 = 0x8876_0104;
const DDERR_OUTOFVIDEOMEMORY: u32 = 0x8876_017c;
const DDERR_DDSCAPSCOMPLEXREQUIRED: u32 = 0x8876_021e;
const E_OUTOFMEMORY: u32 = 0x8007_000e;

/// 作れる性質の最初の語 (DDSCAPS_WRITEONLY は実行バッファだけ)。IDirectDraw だけが [`DDSCAPS_BACKBUFFER`]・[`DDSCAPS_FRONTBUFFER`] も受ける。
const KNOWN_CAPS: u32 = 0x7cfe_7edb;
/// 作れる DDSCAPS2 の二つ目の語。
const KNOWN_CAPS2: u32 = 0xffdb_fffc;
/// 作れる DDSCAPS2 の三つ目の語。
pub(super) const KNOWN_CAPS3: u32 = 0x1fff;
/// テクスチャだけが受ける DDSCAPS2 の二つ目の語の旗。
const TEXTURE_CAPS2: u32 = 0x2_009c;
/// 場所の旗。
const PLACES: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM;
/// 大きさの旗。
const SIZED: u32 = DDSD_WIDTH | DDSD_HEIGHT;
/// 記述にそのまま残る、意味の無い旗 (実機: GetSurfaceDesc が返す)。
pub(super) const DDSD_KEPT: u32 = 0x20_0000;
/// ビデオメモリの行の幅の単位。
const VIDEO_ALIGN: u32 = 128;
/// ビデオメモリのテクスチャの辺の上限。
const LARGEST_TEXTURE: u32 = 16384;

/// 画素の形式を作れる場所と種類。
#[derive(Clone, Copy)]
struct Offers {
    /// システムメモリの DDSCAPS_OFFSCREENPLAIN。
    plain: bool,
    /// システムメモリの DDSCAPS_TEXTURE。
    texture: bool,
    /// ビデオメモリの DDSCAPS_OFFSCREENPLAIN の行の幅の単位。
    video_plain: Option<u32>,
    /// ビデオメモリの DDSCAPS_TEXTURE。
    video_texture: bool,
    /// ビデオメモリの DDSCAPS_3DDEVICE。
    target: bool,
}

/// 画素の形式一つ。
#[derive(Clone, Copy)]
struct Known {
    /// DDPF_* の旗。
    flags: u32,
    four_cc: u32,
    bits: u32,
    masks: [u32; 4],
    /// 画素のメモリに置く形式。
    format: Format,
    offers: Offers,
}

const NOWHERE: Offers = Offers { plain: false, texture: false, video_plain: None, video_texture: false, target: false };
/// システムメモリのテクスチャだけ。
const TEXTURE: Offers = Offers { texture: true, ..NOWHERE };
/// システムメモリのどの種類でも。
const SYSTEM: Offers = Offers { plain: true, ..TEXTURE };
/// どちらの場所のテクスチャでも。
const TEXTURES: Offers = Offers { video_texture: true, ..TEXTURE };
/// 描画先のほかはどれでも。
const MOST: Offers = Offers { video_plain: Some(VIDEO_ALIGN), video_texture: true, ..SYSTEM };
/// どれでも。
const ALL: Offers = Offers { target: true, ..MOST };

/// RGB (色表・明るさ・傾きを含む) の形式の行。
///
/// # 契約
/// - 後: FourCC の無い、渡した値の行
///
/// 篩型で絞らない: 語はどの値でも (置くだけ)
#[flux_rs::spec(fn(u32, u32, [u32; 4], Format, Offers) -> Known)]
const fn plain(flags: u32, bits: u32, masks: [u32; 4], format: Format, offers: Offers) -> Known {
    Known { flags, four_cc: 0, bits, masks, format, offers }
}

/// FourCC の形式の行。
///
/// # 契約
/// - 後: ビット数とマスクが 0 の、渡した FourCC の行
///
/// 篩型で絞らない: 語はどの値でも (置くだけ)
#[flux_rs::spec(fn(&[u8; 4], Cell, Offers) -> Known)]
const fn four(name: &[u8; 4], cell: Cell, offers: Offers) -> Known {
    Known { flags: DDPF_FOURCC, four_cc: u32::from_le_bytes(*name), bits: 0, masks: [0; 4], format: Format::Raw(cell), offers }
}

/// 作れる画素の形式の全て (実機: guest/ddformat.golden)。
const KNOWN: [Known; 34] = [
    plain(0x40, 16, [0xf800, 0x7e0, 0x1f, 0], Format::Rgb565, ALL),
    plain(0x40, 16, [0x7c00, 0x3e0, 0x1f, 0], Format::Rgb555, ALL),
    plain(0x41, 16, [0x7c00, 0x3e0, 0x1f, 0x8000], Format::Argb1555, MOST),
    plain(0x41, 16, [0xf00, 0xf0, 0xf, 0xf000], Format::Argb4444, MOST),
    plain(0x40, 16, [0xf00, 0xf0, 0xf, 0], Format::Raw(Cell::Bits16), TEXTURE),
    plain(0x40, 24, [0xff_0000, 0xff00, 0xff, 0], Format::Rgb24, SYSTEM),
    plain(0x40, 24, [0xff, 0xff00, 0xff_0000, 0], Format::Raw(Cell::Bits24), SYSTEM),
    plain(0x40, 32, [0xff_0000, 0xff00, 0xff, 0], Format::Rgb32, ALL),
    plain(0x40, 32, [0xff, 0xff00, 0xff_0000, 0], Format::Raw(Cell::Bits32), SYSTEM),
    plain(0x41, 32, [0xff_0000, 0xff00, 0xff, 0xff00_0000], Format::Argb32, ALL),
    plain(0x41, 32, [0xff, 0xff00, 0xff_0000, 0xff00_0000], Format::Raw(Cell::Bits32), SYSTEM),
    plain(0x8041, 32, [0xff_0000, 0xff00, 0xff, 0xff00_0000], Format::Raw(Cell::Bits32), Offers { plain: true, ..NOWHERE }),
    plain(0x40, 8, [0xe0, 0x1c, 0x3, 0], Format::Raw(Cell::Bits8), TEXTURE),
    plain(0x41, 16, [0xe0, 0x1c, 0x3, 0xff00], Format::Raw(Cell::Bits16), TEXTURE),
    plain(0x60, 8, [0; 4], Format::Indexed8, Offers { video_plain: Some(VIDEO_ALIGN), ..SYSTEM }),
    plain(0x61, 16, [0, 0, 0, 0xff00], Format::Raw(Cell::Bits16), Offers { video_plain: Some(256), ..TEXTURE }),
    plain(0x48, 4, [0; 4], Format::Raw(Cell::Bits4), SYSTEM),
    plain(0x1040, 2, [0; 4], Format::Raw(Cell::Bits2), SYSTEM),
    plain(0x840, 1, [0; 4], Format::Raw(Cell::Bits1), SYSTEM),
    plain(0x2, 8, [0; 4], Format::Raw(Cell::Bits8), Offers { target: true, ..TEXTURES }),
    plain(0x2_0000, 8, [0xff, 0, 0, 0], Format::Raw(Cell::Bits8), Offers { target: true, ..TEXTURES }),
    plain(0x2_0001, 16, [0xff, 0, 0, 0xff00], Format::Raw(Cell::Bits16), TEXTURES),
    plain(0x2_0001, 8, [0xf, 0, 0, 0xf0], Format::Raw(Cell::Bits8), TEXTURE),
    plain(0x8_0000, 16, [0xff, 0xff00, 0, 0], Format::Raw(Cell::Bits16), TEXTURES),
    plain(0xc_0000, 16, [0x1f, 0x3e0, 0xfc00, 0], Format::Raw(Cell::Bits16), TEXTURE),
    plain(0xc_0000, 32, [0xff, 0xff00, 0xff_0000, 0], Format::Raw(Cell::Bits32), TEXTURES),
    four(b"DXT1", Cell::Block8, TEXTURES),
    four(b"DXT2", Cell::Block16, TEXTURES),
    four(b"DXT3", Cell::Block16, TEXTURES),
    four(b"DXT4", Cell::Block16, TEXTURES),
    four(b"DXT5", Cell::Block16, TEXTURES),
    four(b"YUY2", Cell::Pair, Offers { video_plain: Some(256), ..TEXTURE }),
    four(b"UYVY", Cell::Pair, Offers { video_plain: Some(256), ..TEXTURE }),
    // 縦が半分の色の面を後ろに持つ形式は、ビデオメモリにだけある。
    four(b"YV12", Cell::Planar, Offers { video_plain: Some(512), ..NOWHERE }),
];
/// NV12 の行 (YV12 と行の幅の単位だけが違う)。
const NV12: Known = four(b"NV12", Cell::Planar, Offers { video_plain: Some(256), ..NOWHERE });

/// 形式を指定しない面の形式 (表示の形式)。
pub(super) const DISPLAY: PixelFormat = PixelFormat { size: FORMAT_LEN, flags: DDPF_RGB, four_cc: 0, bits: 32, masks: [0xff_0000, 0xff00, 0xff, 0] };

/// 記述の求める画素の形式。
///
/// 実機: DDPF_FOURCC ならビット数とマスクを、ほかなら FourCC を読まない。DDPF_RGB だけか DDPF_ALPHA だけの形式の α のマスクも読まない。
///
/// # 契約
/// - 拒む: どの行とも違えば `None`
/// - 後: 同じ形式の行 @test(sake::guests ddformat::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&PixelFormat) -> Option<Known>)]
fn known(asked: &PixelFormat) -> Option<Known> {
    let PixelFormat { size: _, flags, four_cc, bits, masks: [red, green, blue, alpha] } = *asked;
    let coded = flags & DDPF_FOURCC != 0;
    let alpha = if flags & !DDPF_RGB == 0 || flags == DDPF_ALPHA { 0 } else { alpha };
    let key = if coded { (flags, four_cc, 0, [red, green, blue, alpha]) } else { (flags, 0, bits, [red, green, blue, alpha]) };
    KNOWN.into_iter().chain([NV12]).find(|row| (row.flags, row.four_cc, row.bits, row.masks) == key)
}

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

/// 記述の旗と性質だけの見え方。
struct Asked<'a> {
    desc: &'a SurfaceDesc,
    version: DrawVersion,
    caps: u32,
    caps2: u32,
    flags: u32,
}

impl Asked<'_> {
    /// 性質の最初の語に `bits` のどれかがあるか。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    const fn caps(&self, bits: u32) -> bool {
        self.caps & bits != 0
    }

    /// 性質の二つ目の語に `bits` のどれかがあるか。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    const fn caps2(&self, bits: u32) -> bool {
        self.caps2 & bits != 0
    }

    /// 記述の旗に `bits` のどれかがあるか。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self, u32) -> bool)]
    const fn has(&self, bits: u32) -> bool {
        self.flags & bits != 0
    }

    /// 指定した画素の形式。
    ///
    /// # 契約
    /// - 後: DDSD_PIXELFORMAT があれば形式の欄
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Option<&PixelFormat>)]
    const fn format(&self) -> Option<&PixelFormat> {
        if self.has(DDSD_PIXELFORMAT) { Some(&self.desc.format) } else { None }
    }

    /// 作れない性質の旗と、性質どうしの初めの矛盾。
    ///
    /// # 契約
    /// - 拒む: 知らない旗、場所の矛盾、テクスチャでない面のテクスチャの旗は DDERR_INVALIDCAPS、ビデオメモリの DDSCAPS_OWNDC は E_NOTIMPL、画素の番地の指定は場所に応じて DDERR_INVALIDPARAMS か DDERR_INVALIDCAPS @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 知っている旗だけを、テクスチャの旗ならテクスチャに持つ
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Result<(), u32>)]
    fn known_caps(&self) -> Result<(), u32> {
        let links = DDSCAPS_BACKBUFFER | DDSCAPS_FRONTBUFFER;
        let first = matches!(self.version, DrawVersion::First);
        let write = if self.caps(DDSCAPS_EXECUTEBUFFER) { DDSCAPS_WRITEONLY } else { 0 };
        let known = KNOWN_CAPS | write | if first { links } else { 0 };
        if self.caps & !known & !DDSCAPS_VISIBLE != 0 || self.caps(DDSCAPS_BACKBUFFER) && self.caps(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_PRIMARYSURFACE) {
            return Err(DDERR_INVALIDCAPS);
        }
        if self.caps(DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM) && !self.caps(DDSCAPS_VIDEOMEMORY) {
            return Err(DDERR_INVALIDCAPS);
        }
        if self.caps(DDSCAPS_OWNDC) && !self.caps(DDSCAPS_SYSTEMMEMORY) {
            return Err(E_NOTIMPL);
        }
        if self.has(DDSD_LPSURFACE) {
            return Err(if self.caps(DDSCAPS_SYSTEMMEMORY) { DDERR_INVALIDPARAMS } else { DDERR_INVALIDCAPS });
        }
        let Caps2 { caps: _, caps2: _, caps3, caps4 } = self.desc.caps;
        let refused = self.caps2 & !KNOWN_CAPS2 & !DDSCAPS2_STEREO != 0
            || caps3 & !KNOWN_CAPS3 != 0
            || caps4 != 0
            || self.caps2(DDSCAPS2_MANAGED) && self.caps(DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY);
        if refused { Err(DDERR_INVALIDCAPS) } else { Ok(()) }
    }

    /// 裏の面とミップマップの数の指定。
    ///
    /// # 契約
    /// - 拒む: 性質と合わない数の指定は、組によって DDERR_INVALIDPARAMS か DDERR_INVALIDCAPS。2 の冪でない大きさのミップマップと、段の数の外の数は DDERR_INVALIDPARAMS @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 数の指定が、それを読む性質の面にだけある
    ///
    /// 篩型で絞らない: 旗と数はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Result<(), u32>)]
    fn counts(&self) -> Result<(), u32> {
        let (backs, levels) = (self.has(DDSD_BACKBUFFERCOUNT), self.has(DDSD_MIPMAPCOUNT));
        let (complex, flip, mipmap) = (self.caps(DDSCAPS_COMPLEX), self.caps(DDSCAPS_FLIP), self.caps(DDSCAPS_MIPMAP));
        if backs && levels && complex && flip {
            return Err(DDERR_INVALIDPARAMS);
        }
        if self.caps(DDSCAPS_VISIBLE) {
            return Err(DDERR_INVALIDCAPS);
        }
        let cube_kind = self.caps(DDSCAPS_PRIMARYSURFACE) || if self.caps2(DDSCAPS2_FACES) { self.caps(DDSCAPS_OFFSCREENPLAIN) } else { self.caps(DDSCAPS_TEXTURE) };
        if self.caps2(DDSCAPS2_CUBEMAP) && complex && !mipmap && !flip && cube_kind {
            return Err(DDERR_INVALIDPARAMS);
        }
        if backs && !flip {
            return Err(if complex && mipmap && (levels || !self.caps(DDSCAPS_PRIMARYSURFACE)) { DDERR_INVALIDPARAMS } else { DDERR_INVALIDCAPS });
        }
        if levels && complex && mipmap && self.desc.mipmaps == 0 && !self.has(SIZED) {
            return Err(DDERR_INVALIDPARAMS);
        }
        if levels && !(mipmap && complex && self.caps(DDSCAPS_TEXTURE)) {
            return Err(DDERR_INVALIDCAPS);
        }
        if levels && self.loose_faces() {
            return Err(DDERR_INVALIDCAPS);
        }
        let sized = self.flags & SIZED == SIZED;
        if mipmap && (complex || self.caps(DDSCAPS_TEXTURE)) && sized && !self.caps2(DDSCAPS2_VOLUME) {
            let SurfaceDesc { width, height, mipmaps, .. } = *self.desc;
            let square = |side: u32| side.count_ones() <= 1;
            let fits = (1..=levels_of(width.max(height))).contains(&mipmaps) || self.caps(DDSCAPS_EXECUTEBUFFER);
            if !square(width) || !square(height) || levels && !fits {
                return Err(DDERR_INVALIDPARAMS);
            }
        }
        Ok(())
    }

    /// 面の種類と、種類に合わない性質。
    ///
    /// # 契約
    /// - 拒む: 二つの種類、種類と合わないミップマップ・連鎖・場所は DDERR_INVALIDCAPS、オーバーレイは DDERR_NOOVERLAYHW @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 種類の旗は多くても一つで、ミップマップと連鎖と複合の旗は、それを持てる種類にだけある
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Result<(), u32>)]
    fn kinds(&self) -> Result<(), u32> {
        const BUFFER: u32 = DDSCAPS_EXECUTEBUFFER | DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY | DDSCAPS_WRITEONLY | DDSCAPS_OWNDC | DDSCAPS_COMPLEX | DDSCAPS_MIPMAP | DDSCAPS_FLIP;
        const KINDS: u32 = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_TEXTURE | DDSCAPS_PRIMARYSURFACE | DDSCAPS_EXECUTEBUFFER | DDSCAPS_OVERLAY;
        const LINKED: u32 = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_TEXTURE | DDSCAPS_PRIMARYSURFACE;
        let (complex, flip, mipmap) = (self.caps(DDSCAPS_COMPLEX), self.caps(DDSCAPS_FLIP), self.caps(DDSCAPS_MIPMAP));
        let both = |one: u32, other: u32| self.caps(one) && self.caps(other);
        let early = !self.caps(DDSCAPS_TEXTURE) && self.caps2(TEXTURE_CAPS2)
            || self.loose_faces()
            || self.caps2(DDSCAPS2_STEREO)
            || both(DDSCAPS_LOCALVIDMEM, DDSCAPS_NONLOCALVIDMEM)
            || self.caps(DDSCAPS_EXECUTEBUFFER) && self.caps & !BUFFER != 0
            || mipmap && (!self.caps(DDSCAPS_TEXTURE) || self.caps(DDSCAPS_ZBUFFER))
            || both(DDSCAPS_SYSTEMMEMORY, DDSCAPS_VIDEOMEMORY);
        if early {
            return Err(DDERR_INVALIDCAPS);
        }
        let kind = self.caps & KINDS;
        let backed = complex && self.has(DDSD_BACKBUFFERCOUNT) && self.desc.back_buffers != 0;
        if kind == DDSCAPS_OVERLAY && (!complex || flip && backed) {
            return Err(DDERR_NOOVERLAYHW);
        }
        if kind.count_ones() > 1 || both(DDSCAPS_PRIMARYSURFACE, DDSCAPS_ZBUFFER) || self.caps(DDSCAPS_OPTIMIZED) && !self.caps(DDSCAPS_TEXTURE) {
            return Err(DDERR_INVALIDCAPS);
        }
        if both(DDSCAPS_ALPHA, DDSCAPS_PRIMARYSURFACE) && !mipmap {
            return Err(DDERR_INVALIDPARAMS);
        }
        let cube = self.caps2(DDSCAPS2_CUBEMAP) && self.caps(DDSCAPS_TEXTURE);
        let linked = backed && self.caps(LINKED);
        if complex && !mipmap && !flip && !cube || flip && !linked { Err(DDERR_INVALIDCAPS) } else { Ok(()) }
    }

    /// 種類の合った面の、残る旗と形式の組。
    ///
    /// # 契約
    /// - 拒む: α だけの面、α の深さの指定、深度の面の連鎖、立体と一緒のキューブマップは DDERR_INVALIDPARAMS、立体は E_NOTIMPL、作れない形式は DDERR_INVALIDPIXELFORMAT @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 残る旗は大きさと種類だけで決められる
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> Result<(), u32>)]
    fn leftovers(&self) -> Result<(), u32> {
        let cube = self.caps2(DDSCAPS2_CUBEMAP);
        if self.caps(DDSCAPS_ALPHA) || self.has(DDSD_ALPHABITDEPTH) || self.caps(DDSCAPS_FLIP) && self.caps(DDSCAPS_ZBUFFER) || cube && (self.caps2(DDSCAPS2_VOLUME) || self.desc.caps.caps3 & 0xff != 0) {
            return Err(DDERR_INVALIDPARAMS);
        }
        if self.caps2(DDSCAPS2_VOLUME) {
            return Err(E_NOTIMPL);
        }
        if let Some(format) = self.format() && !cube {
            let depth_flag = self.has(DDSD_ZBUFFERBITDEPTH);
            let commands = self.caps(DDSCAPS_EXECUTEBUFFER) && self.caps(DDSCAPS_VIDEOMEMORY) && !self.caps2(DDSCAPS2_NOTUSERLOCKABLE) && !depth_flag && !self.has(DDSD_OTHER_KEYS) && !self.cuts_blocks();
            let overlaid = format.flags == DDPF_YUV_ON_RGB && !depth_flag && !self.caps(DDSCAPS_PRIMARYSURFACE);
            let odd_depth = self.caps(DDSCAPS_ZBUFFER) && format.flags == DDPF_ZBUFFER && format.bits == 15 && !(self.second() && depth_flag);
            if commands || overlaid || odd_depth {
                return Err(DDERR_INVALIDPIXELFORMAT);
            }
        }
        if self.caps2(DDSCAPS2_NOTUSERLOCKABLE) { Err(DDERR_INVALIDPARAMS) } else { Ok(()) }
    }

    /// DDSURFACEDESC2 を渡す版か。
    ///
    /// # 契約
    /// - 後: IDirectDraw4 か IDirectDraw7 なら真
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn second(&self) -> bool {
        matches!(self.version.surface().form(), DescForm::Second)
    }

    /// 主面の旗。
    ///
    /// # 契約
    /// - 拒む: 大きさ・形式・深さの指定とキューブマップは DDERR_INVALIDPARAMS、排他でないレベルの連鎖は DDERR_NOEXCLUSIVEMODE、ほかの色のキーは DDERR_NOCOLORKEYHW @test(sake::guests ddcreate::the_default_host_matches_windows)
    /// - 後: 画面の大きさの面にできる
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self, bool) -> Result<(), u32>)]
    const fn screen(&self, exclusive: bool) -> Result<(), u32> {
        if self.has(SIZED | DDSD_ZBUFFERBITDEPTH | DDSD_PIXELFORMAT) {
            Err(DDERR_INVALIDPARAMS)
        } else if self.caps(DDSCAPS_FLIP) && !exclusive {
            Err(DDERR_NOEXCLUSIVEMODE)
        } else if self.caps2(DDSCAPS2_CUBEMAP) {
            Err(DDERR_INVALIDPARAMS)
        } else if self.has(DDSD_OTHER_KEYS) {
            Err(DDERR_NOCOLORKEYHW)
        } else {
            Ok(())
        }
    }

    /// 主面でない面の大きさと、キューブマップの組。
    ///
    /// # 契約
    /// - 拒む: 大きさが無いか 1 から 65535 の外、正方形でないか面の無いキューブマップ、IDirectDraw7 のほかのキューブマップは DDERR_INVALIDPARAMS、DDSCAPS_COMPLEX の無いキューブマップは DDERR_DDSCAPSCOMPLEXREQUIRED @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 幅と高さは 1 から 65535
    ///
    /// 篩型で絞らない: 旗と大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Result<(), u32>)]
    fn sizes(&self) -> Result<(), u32> {
        let SurfaceDesc { width, height, .. } = *self.desc;
        if self.flags & SIZED != SIZED || !(1..0x1_0000).contains(&width) || !(1..0x1_0000).contains(&height) {
            return Err(DDERR_INVALIDPARAMS);
        }
        if self.caps2(DDSCAPS2_CUBEMAP) {
            let target = self.caps(DDSCAPS_3DDEVICE) && self.caps2 & !(DDSCAPS2_CUBEMAP | DDSCAPS2_FACES) == 0;
            let depth = self.format().is_some_and(|format| format.flags & DDPF_ZBUFFER != 0);
            if self.caps(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_FLIP) || !self.caps(DDSCAPS_TEXTURE) && !target || depth {
                return Err(DDERR_INVALIDPARAMS);
            }
            if !self.caps(DDSCAPS_COMPLEX) {
                return Err(DDERR_DDSCAPSCOMPLEXREQUIRED);
            }
            if width != height || !self.caps2(DDSCAPS2_FACES) || !matches!(self.version, DrawVersion::Seventh) {
                return Err(DDERR_INVALIDPARAMS);
            }
        }
        if self.has(DDSD_ZBUFFERBITDEPTH) && (self.second() || !self.caps(DDSCAPS_ZBUFFER)) {
            return Err(DDERR_INVALIDPARAMS);
        }
        if self.cuts_blocks() { Err(DDERR_INVALIDPARAMS) } else { Ok(()) }
    }

    /// キューブマップでない面に、キューブマップの面の旗があるか。
    ///
    /// # 契約
    /// - 後: 面の旗があり、DDSCAPS2_CUBEMAP が無ければ真 @test(sake::guests ddmany::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    const fn loose_faces(&self) -> bool {
        self.caps2(DDSCAPS2_FACES) && !self.caps2(DDSCAPS2_CUBEMAP)
    }

    /// 4×4 画素のまとまりを切る大きさの DXT の面か。
    ///
    /// # 契約
    /// - 後: DXT の形式で、幅か高さが 4 の倍数でなければ真 @test(sake::guests ddformat::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさと形式はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> bool)]
    fn cuts_blocks(&self) -> bool {
        let blocks = self.format().is_some_and(|format| format.flags & DDPF_FOURCC != 0 && format.four_cc.to_le_bytes().starts_with(b"DXT"));
        blocks && !(self.desc.width.is_multiple_of(4) && self.desc.height.is_multiple_of(4))
    }

    /// 深度の面の形式。
    ///
    /// # 契約
    /// - 拒む: DDSURFACEDESC2 の版で、深度の形式でないかマスクの無い形式、前の版で 8 ビットに満たないか深さの分からない記述は DDERR_INVALIDPARAMS。15 ビットと、前の版で 8・16・24・32 のほかの深さは DDERR_INVALIDPIXELFORMAT @test(sake::guests dddepth::the_default_host_matches_windows)
    /// - 後: 記述が返す形式と、作れる場所。DDSCAPS_OFFSCREENPLAIN の面はどこにも作れない @test(sake::guests dddepth::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Result<Offer, u32>)]
    fn depth(&self) -> Result<Offer, u32> {
        let offer = if self.second() {
            let Some(asked) = self.format() else { return Err(DDERR_INVALIDPARAMS) };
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
            let asked = match self.format() {
                Some(format) if format.flags & (DDPF_ZBUFFER | DDPF_STENCILBUFFER) == DDPF_ZBUFFER => *format,
                None if self.has(DDSD_ZBUFFERBITDEPTH) => PixelFormat { size: FORMAT_LEN, flags: DDPF_ZBUFFER, four_cc: 0, bits: self.desc.mipmaps, masks: [0; 4] },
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
        let plain = self.caps(DDSCAPS_OFFSCREENPLAIN);
        Ok(Offer { system: offer.system && !plain, video: offer.video.filter(|_| !plain), ..offer })
    }

    /// 深度でない面の形式。
    ///
    /// # 契約
    /// - 拒む: 深度の形式は DDERR_INVALIDPARAMS、色と YUV を兼ねる形式とビット数の無い DDPF_RGB は DDERR_INVALIDPIXELFORMAT @test(sake::guests dddepth::the_default_host_matches_windows)
    /// - 後: 記述が返す形式と、面の種類で作れる場所。形式の指定が無ければどちらにも作れる表示の形式 @test(sake::guests ddformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Result<Offer, u32>)]
    fn color(&self) -> Result<Offer, u32> {
        let Some(asked) = self.format() else { return Ok(Offer { described: DISPLAY, format: Format::Rgb32, system: true, video: Some(VIDEO_ALIGN) }) };
        if asked.flags & DDPF_ZBUFFER != 0 {
            return Err(DDERR_INVALIDPARAMS);
        }
        if asked.flags == DDPF_YUV_ON_RGB || asked.flags & DDPF_RGB != 0 && asked.bits == 0 {
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
        let described = PixelFormat { four_cc: if asked.flags & DDPF_FOURCC != 0 { asked.four_cc } else { 0 }, ..*asked };
        let Some(Known { format, offers, .. }) = known(asked) else { return Ok(Offer { described, format: Format::Rgb32, system: false, video: None }) };
        let (plain, texture, target) = (self.caps(DDSCAPS_OFFSCREENPLAIN), self.caps(DDSCAPS_TEXTURE), self.caps(DDSCAPS_3DDEVICE));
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

/// 一番大きい辺が `side` のミップマップの、1 画素までの段の数。
///
/// # 契約
/// - 後: 半分にして切り捨てることを繰り返して 1 になるまでの数 (0 なら 0) @kani(ddraw_mipmaps_end_at_one_pixel)
///
/// 篩型で絞らない: 大きさはどの値でも (ビットを数えるだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn levels_of(side: u32) -> u32 {
    u32::BITS.saturating_sub(side.leading_zeros())
}

/// 記述 `desc` で、`version` の DirectDraw が作る面。`exclusive` は排他の協調レベルか。
///
/// # 契約
/// - 拒む: 実機の作らない記述なら、実機と同じ順で見つけたエラー @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddformat::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests dddepth::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
/// - 後: 作る面。大きさは 1 から 65535、裏の面と段の数は 1 以上、場所の旗はシステムメモリか、ビデオメモリと装置の側かの一つ @kani(ddraw_surface_plans_are_consistent)
///
/// 篩型で絞らない: 記述はどの値でも (拒むものは名前で拒む)
#[flux_rs::spec(fn(DrawVersion, &SurfaceDesc, bool) -> Result<Plan, u32>)]
pub(super) fn plan(version: DrawVersion, desc: &SurfaceDesc, exclusive: bool) -> Result<Plan, u32> {
    let asked = Asked { desc, version, caps: desc.caps.caps, caps2: desc.caps.caps2, flags: desc.flags };
    asked.known_caps()?;
    asked.counts()?;
    asked.kinds()?;
    asked.leftovers()?;
    // 実機: 旗は、同じ場所を指す画素の形式の大きさの欄が 0 でないときだけ残る (guest/ddfvf.golden)。
    let kept = if asked.second() && desc.format.size != 0 { desc.flags & DDSD_KEPT } else { 0 };
    let key = asked.has(DDSD_CKSRCBLT).then_some(desc.src_blt.low);
    let stage = (asked.second() && asked.has(DDSD_TEXTURESTAGE)).then_some(desc.texture_stage);
    let caps2 = asked.caps2 & !DDSCAPS2_MIPMAPSUBLEVEL;
    let with = |caps: u32| Caps2 { caps, caps2, ..desc.caps };
    let group = if asked.caps(DDSCAPS_FLIP) { Group::Chain(desc.back_buffers) } else { Group::One };
    let front = if asked.caps(DDSCAPS_FLIP) { DDSCAPS_FRONTBUFFER } else { 0 };
    let kind = asked.caps & !PLACES | front;
    if asked.caps(DDSCAPS_PRIMARYSURFACE) {
        asked.screen(exclusive)?;
        let place = if asked.caps(DDSCAPS_SYSTEMMEMORY) { DDSCAPS_SYSTEMMEMORY } else { video_caps(asked.caps) };
        return Ok(Plan { body: Body::Screen, group, caps: with(kind | place | DDSCAPS_VISIBLE), described: DISPLAY, mipmaps: None, key, stage, kept });
    }
    asked.sizes()?;
    let offer = if asked.caps(DDSCAPS_ZBUFFER) { asked.depth()? } else { asked.color()? };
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
    let video = asked.place(&offer)?;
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
        Group::One if faces != 0 || mipmaps.is_some_and(|levels| levels > 1) => Group::Parts { levels: mipmaps.unwrap_or(1), faces },
        Group::One | Group::Chain(_) | Group::Parts { .. } => group,
    };
    let body = Body::Pixels(Pixels { width: desc.width, height: desc.height, format: offer.format, align });
    // 根の面は、キューブマップの面のうち一番下の旗の面。
    let caps2 = if faces == 0 { caps2 } else { caps2 & !DDSCAPS2_FACES | first_face(faces) };
    Ok(Plan { body, group, caps: Caps2 { caps2, ..with(kind | place) }, described, mipmaps, key, stage, kept })
}

/// キューブマップの面の旗 `faces` のうち一番下の旗。
///
/// # 契約
/// - 後: 一番下のビットだけ (0 なら 0) @kani(ddraw_surface_plans_are_consistent)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn first_face(faces: u32) -> u32 {
    faces & faces.wrapping_neg()
}

/// キューブマップの面の旗 `faces` を、一番上の旗から順に一つずつ。
///
/// # 契約
/// - 後: [`DDSCAPS2_FACES`] のうち `faces` にある旗を、大きい順に
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Vec<u32>)]
pub(super) fn faces_below(faces: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for face in [0x8000, 0x4000, 0x2000, 0x1000, 0x800, 0x400] {
        if faces & face != 0 {
            found.push(face);
        }
    }
    found
}

/// ビデオメモリの面の場所の旗。
///
/// # 契約
/// - 後: DDSCAPS_VIDEOMEMORY と、DDSCAPS_NONLOCALVIDMEM を指定していればそれ、ほかは DDSCAPS_LOCALVIDMEM @kani(ddraw_surface_plans_are_consistent)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn video_caps(caps: u32) -> u32 {
    DDSCAPS_VIDEOMEMORY | if caps & DDSCAPS_NONLOCALVIDMEM != 0 { DDSCAPS_NONLOCALVIDMEM } else { DDSCAPS_LOCALVIDMEM }
}

impl Asked<'_> {
    /// 作る場所。ビデオメモリなら行の幅の単位。
    ///
    /// # 契約
    /// - 拒む: 指定した場所に作れない形式は、システムメモリなら DDERR_INVALIDPIXELFORMAT、ビデオメモリなら E_NOTIMPL。大きすぎるビデオメモリのテクスチャと、どちらにも作れない形式は DDERR_INVALIDPIXELFORMAT @test(sake::guests ddformat::the_default_host_matches_windows)
    /// - 後: 指定した場所。指定が無ければビデオメモリ、そこに作れなければシステムメモリ @test(sake::guests ddformat::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(&Self, &Offer) -> Result<Option<u32>, u32>)]
    fn place(&self, offer: &Offer) -> Result<Option<u32>, u32> {
        let named = self.caps(DDSCAPS_VIDEOMEMORY);
        let system = self.caps(DDSCAPS_SYSTEMMEMORY) || self.caps2(DDSCAPS2_MANAGED) || self.caps2(DDSCAPS2_HINTANTIALIASING) && !named;
        let large = self.desc.width.max(self.desc.height) > LARGEST_TEXTURE;
        if named && !system && self.caps(DDSCAPS_TEXTURE) && large {
            return Err(DDERR_INVALIDPIXELFORMAT);
        }
        // 実機: 深度の面は、dwCaps3 の下の 8 ビット (標本の数) を指定するとビデオメモリに作れない。
        let video = if self.caps(DDSCAPS_ZBUFFER) && self.desc.caps.caps3 & 0xff != 0 { None } else { offer.video };
        match video {
            Some(align) if !system => Ok(Some(align)),
            None if named && !system => Err(E_NOTIMPL),
            Some(_) | None if offer.system => Ok(None),
            Some(_) | None => Err(DDERR_INVALIDPIXELFORMAT),
        }
    }

    /// DDSCAPS_MIPMAP の面の段の数。
    ///
    /// # 契約
    /// - 前: [`Asked::counts`] を通った記述
    /// - 後: DDSCAPS_COMPLEX が無ければ 1。指定した数か、IDirectDraw7 なら長い辺、前の版なら短い辺が 1 画素になるまでの数 @test(sake::guests ddmips::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    fn levels(&self) -> u32 {
        let SurfaceDesc { width, height, mipmaps, .. } = *self.desc;
        if !self.caps(DDSCAPS_COMPLEX) {
            1
        } else if self.has(DDSD_MIPMAPCOUNT) {
            mipmaps
        } else if matches!(self.version, DrawVersion::Seventh) {
            levels_of(width.max(height))
        } else {
            levels_of(width.min(height))
        }
    }
}
