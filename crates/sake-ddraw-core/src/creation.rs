//! CreateSurface の記述の検査と、面の性質の語の計算。
//!
//! 検査の順は Windows 実機のもの (guest/ddcreate.golden・guest/ddmips.golden・guest/ddmany.golden)。実機は一つの記述にいくつも
//! 誤りがあるときに返すエラーが決まっているので、順も規則のうちである。

#[cfg(test)]
mod tests;

/// DDSCAPS_ALPHA。
pub const DDSCAPS_ALPHA: u32 = 0x2;
/// DDSCAPS_BACKBUFFER。
pub const DDSCAPS_BACKBUFFER: u32 = 0x4;
/// DDSCAPS_COMPLEX。
pub const DDSCAPS_COMPLEX: u32 = 0x8;
/// DDSCAPS_FLIP。
pub const DDSCAPS_FLIP: u32 = 0x10;
/// DDSCAPS_FRONTBUFFER。
pub const DDSCAPS_FRONTBUFFER: u32 = 0x20;
/// DDSCAPS_OFFSCREENPLAIN。
pub const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
/// DDSCAPS_OVERLAY。
pub const DDSCAPS_OVERLAY: u32 = 0x80;
/// DDSCAPS_PRIMARYSURFACE。
pub const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
/// DDSCAPS_SYSTEMMEMORY。
pub const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
/// DDSCAPS_TEXTURE。
pub const DDSCAPS_TEXTURE: u32 = 0x1000;
/// DDSCAPS_3DDEVICE。
pub const DDSCAPS_3DDEVICE: u32 = 0x2000;
/// DDSCAPS_VIDEOMEMORY。
pub const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
/// DDSCAPS_VISIBLE。
pub const DDSCAPS_VISIBLE: u32 = 0x8000;
/// DDSCAPS_WRITEONLY。
pub const DDSCAPS_WRITEONLY: u32 = 0x1_0000;
/// DDSCAPS_ZBUFFER。
pub const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
/// DDSCAPS_OWNDC。
pub const DDSCAPS_OWNDC: u32 = 0x4_0000;
/// DDSCAPS_MIPMAP。
pub const DDSCAPS_MIPMAP: u32 = 0x40_0000;
/// DDSCAPS_EXECUTEBUFFER。
pub const DDSCAPS_EXECUTEBUFFER: u32 = 0x80_0000;
/// DDSCAPS_OPTIMIZED。
pub const DDSCAPS_OPTIMIZED: u32 = 0x400_0000;
/// DDSCAPS_LOCALVIDMEM。
pub const DDSCAPS_LOCALVIDMEM: u32 = 0x1000_0000;
/// DDSCAPS_NONLOCALVIDMEM。
pub const DDSCAPS_NONLOCALVIDMEM: u32 = 0x2000_0000;
/// DDSCAPS2_HINTANTIALIASING。
pub const DDSCAPS2_HINTANTIALIASING: u32 = 0x40;
/// DDSCAPS2_CUBEMAP。
pub const DDSCAPS2_CUBEMAP: u32 = 0x200;
/// DDSCAPS2_MIPMAPSUBLEVEL。
pub const DDSCAPS2_MIPMAPSUBLEVEL: u32 = 0x1_0000;
/// DDSCAPS2_STEREO。
pub const DDSCAPS2_STEREO: u32 = 0x4_0000;
/// DDSCAPS2_VOLUME。
pub const DDSCAPS2_VOLUME: u32 = 0x8_0000;
/// DDSCAPS2_NOTUSERLOCKABLE。
pub const DDSCAPS2_NOTUSERLOCKABLE: u32 = 0x800_0000;
/// DDSD_HEIGHT。
pub const DDSD_HEIGHT: u32 = 0x2;
/// DDSD_WIDTH。
pub const DDSD_WIDTH: u32 = 0x4;
/// DDSD_BACKBUFFERCOUNT。
pub const DDSD_BACKBUFFERCOUNT: u32 = 0x20;
/// DDSD_ZBUFFERBITDEPTH。
pub const DDSD_ZBUFFERBITDEPTH: u32 = 0x40;
/// DDSD_ALPHABITDEPTH。
pub const DDSD_ALPHABITDEPTH: u32 = 0x80;
/// DDSD_LPSURFACE。
pub const DDSD_LPSURFACE: u32 = 0x800;
/// DDSD_PIXELFORMAT。
pub const DDSD_PIXELFORMAT: u32 = 0x1000;
/// DDSD_CKSRCBLT。
pub const DDSD_CKSRCBLT: u32 = 0x1_0000;
/// DDSD_MIPMAPCOUNT。
pub const DDSD_MIPMAPCOUNT: u32 = 0x2_0000;
/// DDSD_TEXTURESTAGE。
pub const DDSD_TEXTURESTAGE: u32 = 0x10_0000;
/// 面の記述の旗のうち、そのまま残るもの (DDSD_FVF)。
pub const DDSD_KEPT: u32 = 0x20_0000;
/// DDPF_FOURCC。
pub const DDPF_FOURCC: u32 = 0x4;
/// DDPF_ZBUFFER。
pub const DDPF_ZBUFFER: u32 = 0x400;
/// DDPF_STENCILBUFFER。
pub const DDPF_STENCILBUFFER: u32 = 0x4000;
/// DDPF_YUV_ON_RGB。
pub const DDPF_YUV_ON_RGB: u32 = 0x240;
/// キューブマップの六つの面の旗。
pub const DDSCAPS2_FACES: u32 = 0xfc00;
/// D3DTEXTUREMANAGE と DDSCAPS2_D3DTEXTUREMANAGE の、置き場所を任せるテクスチャ。
pub const DDSCAPS2_MANAGED: u32 = 0x2_0010;
/// 転送元のキーのほかの、三つの色のキー。
pub const DDSD_OTHER_KEYS: u32 = 0xe000;
/// 作れる DDSCAPS2 の三つ目の語。
pub const KNOWN_CAPS3: u32 = 0x1fff;
/// 大きさの旗。
pub const SIZED: u32 = DDSD_WIDTH | DDSD_HEIGHT;
/// 場所の旗。
pub const PLACES: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM;
/// 作れる性質の最初の語 (DDSCAPS_WRITEONLY は実行バッファだけ)。IDirectDraw だけが [`DDSCAPS_BACKBUFFER`]・[`DDSCAPS_FRONTBUFFER`] も受ける。
const KNOWN_CAPS: u32 = 0x7cfe_7edb;
/// 作れる DDSCAPS2 の二つ目の語。
const KNOWN_CAPS2: u32 = 0xffdb_fffc;
/// テクスチャだけが受ける DDSCAPS2 の二つ目の語の旗。
const TEXTURE_CAPS2: u32 = 0x2_009c;

/// 検査で断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// DDERR_INVALIDCAPS。
    Caps,
    /// DDERR_INVALIDPARAMS。
    Params,
    /// DDERR_INVALIDPIXELFORMAT。
    PixelFormat,
    /// DDERR_NOCOLORKEYHW。
    NoColorKey,
    /// DDERR_NOEXCLUSIVEMODE。
    NoExclusive,
    /// DDERR_NOOVERLAYHW。
    NoOverlay,
    /// DDERR_DDSCAPSCOMPLEXREQUIRED。
    NeedsComplex,
    /// E_NOTIMPL。
    NotImplemented,
}

impl Refusal {
    /// API の返す HRESULT。
    ///
    /// # 契約
    /// - 後: 失敗の HRESULT (最上位のビットが立つ) @test(sake_ddraw_core::creation::tests::refusals_are_failures)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Refusal::Caps => 0x8876_0064,
            Refusal::Params => 0x8007_0057,
            Refusal::PixelFormat => 0x8876_0091,
            Refusal::NoColorKey => 0x8876_00dc,
            Refusal::NoExclusive => 0x8876_00e1,
            Refusal::NoOverlay => 0x8876_0104,
            Refusal::NeedsComplex => 0x8876_021e,
            Refusal::NotImplemented => 0x8000_4001,
        }
    }
}

/// 記述の画素の形式のうち、検査の読む欄。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Given {
    /// dwFlags。
    pub flags: u32,
    /// dwRGBBitCount。
    pub bits: u32,
    /// dwFourCC。
    pub four_cc: u32,
}

/// CreateSurface の記述のうち、検査の読む値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Request {
    /// IDirectDraw のインターフェイスからの呼び出し。
    pub first: bool,
    /// DDSURFACEDESC2 を渡すインターフェイス。
    pub long: bool,
    /// IDirectDraw7 からの呼び出し。
    pub seventh: bool,
    /// dwFlags。
    pub flags: u32,
    /// dwCaps。
    pub caps: u32,
    /// dwCaps2。
    pub caps2: u32,
    /// dwCaps3。
    pub caps3: u32,
    /// dwCaps4。
    pub caps4: u32,
    /// dwWidth。
    pub width: u32,
    /// dwHeight。
    pub height: u32,
    /// dwMipMapCount (前の版では dwZBufferBitDepth)。
    pub mipmaps: u32,
    /// dwBackBufferCount。
    pub back_buffers: u32,
    /// 指定した画素の形式 (DDSD_PIXELFORMAT)。
    pub format: Option<Given>,
}

impl Request {
    /// 性質の最初の語に `bits` のどれかがあるか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @test(sake_ddraw_core::creation::tests::the_readers_look_at_their_words)
    #[must_use]
    pub const fn caps(&self, bits: u32) -> bool {
        self.caps & bits != 0
    }

    /// 性質の二つ目の語に `bits` のどれかがあるか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @test(sake_ddraw_core::creation::tests::the_readers_look_at_their_words)
    #[must_use]
    pub const fn caps2(&self, bits: u32) -> bool {
        self.caps2 & bits != 0
    }

    /// 記述の旗に `bits` のどれかがあるか。
    ///
    /// # 契約
    /// - 後: 共通のビットがあれば真 @test(sake_ddraw_core::creation::tests::the_readers_look_at_their_words)
    #[must_use]
    pub const fn has(&self, bits: u32) -> bool {
        self.flags & bits != 0
    }

    /// 場所・種類・大きさに依らない検査を、実機の順に通す。
    ///
    /// # 契約
    /// - 拒む: 知らない旗、数の指定の矛盾、面の種類の矛盾、残りの旗と形式の組の、初めに見つけた理由 @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 通った記述は、種類が多くても一つで、場所が矛盾しない @test(sake_ddraw_core::creation::tests::accepted_requests_have_one_kind_and_place)
    pub fn check(&self) -> Result<(), Refusal> {
        self.known_caps()?;
        self.counts()?;
        self.kinds()?;
        self.leftovers()
    }

    /// 作れない性質の旗と、性質どうしの初めの矛盾。
    ///
    /// # 契約
    /// - 拒む: 知らない旗、場所の矛盾、テクスチャでない面のテクスチャの旗は DDERR_INVALIDCAPS、ビデオメモリの DDSCAPS_OWNDC は E_NOTIMPL、画素の番地の指定は場所に応じて DDERR_INVALIDPARAMS か DDERR_INVALIDCAPS @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 知っている旗だけを、テクスチャの旗ならテクスチャに持つ
    const fn known_caps(&self) -> Result<(), Refusal> {
        let links = DDSCAPS_BACKBUFFER | DDSCAPS_FRONTBUFFER;
        let first = self.first;
        let write = if self.caps(DDSCAPS_EXECUTEBUFFER) { DDSCAPS_WRITEONLY } else { 0 };
        let known = KNOWN_CAPS | write | if first { links } else { 0 };
        if self.caps & !known & !DDSCAPS_VISIBLE != 0 || self.caps(DDSCAPS_BACKBUFFER) && self.caps(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_PRIMARYSURFACE) {
            return Err(Refusal::Caps);
        }
        if self.caps(DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM) && !self.caps(DDSCAPS_VIDEOMEMORY) {
            return Err(Refusal::Caps);
        }
        if self.caps(DDSCAPS_OWNDC) && !self.caps(DDSCAPS_SYSTEMMEMORY) {
            return Err(Refusal::NotImplemented);
        }
        if self.has(DDSD_LPSURFACE) {
            return Err(if self.caps(DDSCAPS_SYSTEMMEMORY) { Refusal::Params } else { Refusal::Caps });
        }
        let (caps3, caps4) = (self.caps3, self.caps4);
        let refused = self.caps2 & !KNOWN_CAPS2 & !DDSCAPS2_STEREO != 0
            || caps3 & !KNOWN_CAPS3 != 0
            || caps4 != 0
            || self.caps2(DDSCAPS2_MANAGED) && self.caps(DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY);
        if refused { Err(Refusal::Caps) } else { Ok(()) }
    }

    /// 裏の面とミップマップの数の指定。
    ///
    /// # 契約
    /// - 拒む: 性質と合わない数の指定は、組によって DDERR_INVALIDPARAMS か DDERR_INVALIDCAPS。2 の冪でない大きさのミップマップと、段の数の外の数は DDERR_INVALIDPARAMS @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 数の指定が、それを読む性質の面にだけある
    fn counts(&self) -> Result<(), Refusal> {
        let (backs, levels) = (self.has(DDSD_BACKBUFFERCOUNT), self.has(DDSD_MIPMAPCOUNT));
        let (complex, flip, mipmap) = (self.caps(DDSCAPS_COMPLEX), self.caps(DDSCAPS_FLIP), self.caps(DDSCAPS_MIPMAP));
        if backs && levels && complex && flip {
            return Err(Refusal::Params);
        }
        if self.caps(DDSCAPS_VISIBLE) {
            return Err(Refusal::Caps);
        }
        let cube_kind = self.caps(DDSCAPS_PRIMARYSURFACE) || if self.caps2(DDSCAPS2_FACES) { self.caps(DDSCAPS_OFFSCREENPLAIN) } else { self.caps(DDSCAPS_TEXTURE) };
        if self.caps2(DDSCAPS2_CUBEMAP) && complex && !mipmap && !flip && cube_kind {
            return Err(Refusal::Params);
        }
        if backs && !flip {
            return Err(if complex && mipmap && (levels || !self.caps(DDSCAPS_PRIMARYSURFACE)) { Refusal::Params } else { Refusal::Caps });
        }
        if levels && complex && mipmap && self.mipmaps == 0 && !self.has(SIZED) {
            return Err(Refusal::Params);
        }
        if levels && !(mipmap && complex && self.caps(DDSCAPS_TEXTURE)) {
            return Err(Refusal::Caps);
        }
        if levels && self.loose_faces() {
            return Err(Refusal::Caps);
        }
        let sized = self.flags & SIZED == SIZED;
        if mipmap && (complex || self.caps(DDSCAPS_TEXTURE)) && sized && !self.caps2(DDSCAPS2_VOLUME) {
            let Request { width, height, mipmaps, .. } = *self;
            let square = |side: u32| side.count_ones() <= 1;
            let fits = (1..=levels_of(width.max(height))).contains(&mipmaps) || self.caps(DDSCAPS_EXECUTEBUFFER);
            if !square(width) || !square(height) || levels && !fits {
                return Err(Refusal::Params);
            }
        }
        Ok(())
    }

    /// 面の種類と、種類に合わない性質。
    ///
    /// # 契約
    /// - 拒む: 二つの種類、種類と合わないミップマップ・連鎖・場所は DDERR_INVALIDCAPS、オーバーレイは DDERR_NOOVERLAYHW @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 種類の旗は多くても一つで、ミップマップと連鎖と複合の旗は、それを持てる種類にだけある
    fn kinds(&self) -> Result<(), Refusal> {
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
            return Err(Refusal::Caps);
        }
        let kind = self.caps & KINDS;
        let backed = complex && self.has(DDSD_BACKBUFFERCOUNT) && self.back_buffers != 0;
        if kind == DDSCAPS_OVERLAY && (!complex || flip && backed) {
            return Err(Refusal::NoOverlay);
        }
        if kind.count_ones() > 1 || both(DDSCAPS_PRIMARYSURFACE, DDSCAPS_ZBUFFER) || self.caps(DDSCAPS_OPTIMIZED) && !self.caps(DDSCAPS_TEXTURE) {
            return Err(Refusal::Caps);
        }
        if both(DDSCAPS_ALPHA, DDSCAPS_PRIMARYSURFACE) && !mipmap {
            return Err(Refusal::Params);
        }
        let cube = self.caps2(DDSCAPS2_CUBEMAP) && self.caps(DDSCAPS_TEXTURE);
        let linked = backed && self.caps(LINKED);
        if complex && !mipmap && !flip && !cube || flip && !linked { Err(Refusal::Caps) } else { Ok(()) }
    }

    /// 種類の合った面の、残る旗と形式の組。
    ///
    /// # 契約
    /// - 拒む: α だけの面、α の深さの指定、深度の面の連鎖、立体と一緒のキューブマップは DDERR_INVALIDPARAMS、立体は E_NOTIMPL、作れない形式は DDERR_INVALIDPIXELFORMAT @test(sake::guests ddcreate::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 残る旗は大きさと種類だけで決められる
    fn leftovers(&self) -> Result<(), Refusal> {
        let cube = self.caps2(DDSCAPS2_CUBEMAP);
        if self.caps(DDSCAPS_ALPHA) || self.has(DDSD_ALPHABITDEPTH) || self.caps(DDSCAPS_FLIP) && self.caps(DDSCAPS_ZBUFFER) || cube && (self.caps2(DDSCAPS2_VOLUME) || self.caps3 & 0xff != 0) {
            return Err(Refusal::Params);
        }
        if self.caps2(DDSCAPS2_VOLUME) {
            return Err(Refusal::NotImplemented);
        }
        if let Some(format) = self.format && !cube {
            let depth_flag = self.has(DDSD_ZBUFFERBITDEPTH);
            let commands = self.caps(DDSCAPS_EXECUTEBUFFER) && self.caps(DDSCAPS_VIDEOMEMORY) && !self.caps2(DDSCAPS2_NOTUSERLOCKABLE) && !depth_flag && !self.has(DDSD_OTHER_KEYS) && !self.cuts_blocks();
            let overlaid = format.flags == DDPF_YUV_ON_RGB && !depth_flag && !self.caps(DDSCAPS_PRIMARYSURFACE);
            let odd_depth = self.caps(DDSCAPS_ZBUFFER) && format.flags == DDPF_ZBUFFER && format.bits == 15 && !(self.long && depth_flag);
            if commands || overlaid || odd_depth {
                return Err(Refusal::PixelFormat);
            }
        }
        if self.caps2(DDSCAPS2_NOTUSERLOCKABLE) { Err(Refusal::Params) } else { Ok(()) }
    }

    /// 主面の旗。
    ///
    /// # 契約
    /// - 拒む: 大きさ・形式・深さの指定とキューブマップは DDERR_INVALIDPARAMS、排他でないレベルの連鎖は DDERR_NOEXCLUSIVEMODE、ほかの色のキーは DDERR_NOCOLORKEYHW @test(sake::guests ddcreate::the_default_host_matches_windows)
    /// - 後: 画面の大きさの面にできる
    pub const fn screen(&self, exclusive: bool) -> Result<(), Refusal> {
        if self.has(SIZED | DDSD_ZBUFFERBITDEPTH | DDSD_PIXELFORMAT) {
            Err(Refusal::Params)
        } else if self.caps(DDSCAPS_FLIP) && !exclusive {
            Err(Refusal::NoExclusive)
        } else if self.caps2(DDSCAPS2_CUBEMAP) {
            Err(Refusal::Params)
        } else if self.has(DDSD_OTHER_KEYS) {
            Err(Refusal::NoColorKey)
        } else {
            Ok(())
        }
    }

    /// 主面でない面の大きさと、キューブマップの組。
    ///
    /// # 契約
    /// - 拒む: 大きさが無いか 1 から 65535 の外、正方形でないか面の無いキューブマップ、IDirectDraw7 のほかのキューブマップは DDERR_INVALIDPARAMS、DDSCAPS_COMPLEX の無いキューブマップは DDERR_DDSCAPSCOMPLEXREQUIRED @test(sake::guests ddmips::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    /// - 後: 幅と高さは 1 から 65535
    pub fn sizes(&self) -> Result<(), Refusal> {
        let Request { width, height, .. } = *self;
        if self.flags & SIZED != SIZED || !(1..0x1_0000).contains(&width) || !(1..0x1_0000).contains(&height) {
            return Err(Refusal::Params);
        }
        if self.caps2(DDSCAPS2_CUBEMAP) {
            let target = self.caps(DDSCAPS_3DDEVICE) && self.caps2 & !(DDSCAPS2_CUBEMAP | DDSCAPS2_FACES) == 0;
            let depth = self.format.is_some_and(|format| format.flags & DDPF_ZBUFFER != 0);
            if self.caps(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_FLIP) || !self.caps(DDSCAPS_TEXTURE) && !target || depth {
                return Err(Refusal::Params);
            }
            if !self.caps(DDSCAPS_COMPLEX) {
                return Err(Refusal::NeedsComplex);
            }
            if width != height || !self.caps2(DDSCAPS2_FACES) || !self.seventh {
                return Err(Refusal::Params);
            }
        }
        if self.has(DDSD_ZBUFFERBITDEPTH) && (self.long || !self.caps(DDSCAPS_ZBUFFER)) {
            return Err(Refusal::Params);
        }
        if self.cuts_blocks() { Err(Refusal::Params) } else { Ok(()) }
    }

    /// キューブマップでない面に、キューブマップの面の旗があるか。
    ///
    /// # 契約
    /// - 後: 面の旗があり、DDSCAPS2_CUBEMAP が無ければ真 @test(sake::guests ddmany::the_default_host_matches_windows)
    const fn loose_faces(&self) -> bool {
        self.caps2(DDSCAPS2_FACES) && !self.caps2(DDSCAPS2_CUBEMAP)
    }

    /// 4×4 画素のまとまりを切る大きさの DXT の面か。
    ///
    /// # 契約
    /// - 後: DXT の形式で、幅か高さが 4 の倍数でなければ真 @test(sake::guests ddformat::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows)
    fn cuts_blocks(&self) -> bool {
        let blocks = self.format.is_some_and(|format| format.flags & DDPF_FOURCC != 0 && format.four_cc.to_le_bytes().starts_with(b"DXT"));
        blocks && !(self.width.is_multiple_of(4) && self.height.is_multiple_of(4))
    }

    /// DDSCAPS_MIPMAP の面の段の数。
    ///
    /// # 契約
    /// - 前: [`Request::check`] を通った記述
    /// - 後: DDSCAPS_COMPLEX が無ければ 1。指定した数か、IDirectDraw7 なら長い辺、前の版なら短い辺が 1 画素になるまでの数 @test(sake_ddraw_core::creation::tests::levels_follow_the_sides)
    #[must_use]
    pub fn levels(&self) -> u32 {
        let Request { width, height, mipmaps, .. } = *self;
        if !self.caps(DDSCAPS_COMPLEX) {
            1
        } else if self.has(DDSD_MIPMAPCOUNT) {
            mipmaps
        } else if self.seventh {
            levels_of(width.max(height))
        } else {
            levels_of(width.min(height))
        }
    }
}

/// 一番大きい辺が `side` のミップマップの、1 画素までの段の数。
///
/// # 契約
/// - 後: 半分にして切り捨てることを繰り返して 1 になるまでの数 (0 なら 0) @kani(ddraw_mipmaps_end_at_one_pixel)
#[must_use]
pub const fn levels_of(side: u32) -> u32 {
    u32::BITS.saturating_sub(side.leading_zeros())
}

/// キューブマップの面の旗 `faces` のうち一番下の旗。
///
/// # 契約
/// - 後: 一番下のビットだけ (0 なら 0) @test(sake_ddraw_core::creation::tests::faces_come_from_the_top)
#[must_use]
pub const fn first_face(faces: u32) -> u32 {
    faces.isolate_lowest_one()
}

/// キューブマップの面の旗 `faces` を、一番上の旗から順に一つずつ。
///
/// # 契約
/// - 後: 面の旗だけを、大きい順に一度ずつ @test(sake_ddraw_core::creation::tests::faces_come_from_the_top)
#[must_use]
pub fn faces_below(faces: u32) -> Vec<u32> {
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
/// - 後: DDSCAPS_VIDEOMEMORY と、DDSCAPS_NONLOCALVIDMEM を指定していればそれ、ほかは DDSCAPS_LOCALVIDMEM @test(sake_ddraw_core::creation::tests::video_places_name_one_side)
#[must_use]
pub const fn video_caps(caps: u32) -> u32 {
    DDSCAPS_VIDEOMEMORY | if caps & DDSCAPS_NONLOCALVIDMEM != 0 { DDSCAPS_NONLOCALVIDMEM } else { DDSCAPS_LOCALVIDMEM }
}

/// 根の面の性質の最初の語のうち、場所を除いたもの。Flip の連鎖なら DDSCAPS_FRONTBUFFER を持つ。
///
/// # 契約
/// - 後: 場所の旗は無く、DDSCAPS_FLIP があれば DDSCAPS_FRONTBUFFER がある @test(sake_ddraw_core::creation::tests::roots_keep_no_place)
#[must_use]
pub const fn root_kind(caps: u32) -> u32 {
    let front = if caps & DDSCAPS_FLIP != 0 { DDSCAPS_FRONTBUFFER } else { 0 };
    caps & !PLACES | front
}

/// キューブマップとミップマップの面の組の一つの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// 根の面の性質の二つ目の語。
    pub caps2: u32,
    /// この面の面の旗 (キューブマップでなければ 0)。
    pub face: u32,
}

impl Member {
    /// この面の性質の二つ目の語。
    ///
    /// # 契約
    /// - 後: `face` が 0 でなければ、面の旗は `face` だけで DDSCAPS2_CUBEMAP がある @test(sake_ddraw_core::creation::tests::a_member_holds_one_face_bit)
    #[must_use]
    pub const fn face_caps2(self) -> u32 {
        let Member { caps2, face } = self;
        if face == 0 { caps2 } else { caps2 & !DDSCAPS2_FACES | DDSCAPS2_CUBEMAP | face }
    }
}

/// 記述の旗のうち、作った面や探した面の記述に指定のまま残るものを決める値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// 記述の dwFlags。
    pub flags: u32,
    /// 記述の画素の形式の大きさの欄。
    pub format_size: u32,
}

impl Kept {
    /// CreateSurface の作る面に残る旗。`long` は DDSURFACEDESC2 を渡すインターフェイス。
    ///
    /// # 契約
    /// - 後: `long` で形式の大きさの欄が 0 でなければ指定の DDSD_FVF、他は 0 @test(sake_ddraw_core::creation::tests::kept_flags_come_from_the_request)
    #[must_use]
    pub const fn created(self, long: bool) -> u32 {
        if long && self.format_size != 0 { self.flags & DDSD_KEPT } else { 0 }
    }

    /// 形式の一覧から探した面の記述に残る旗。
    ///
    /// # 契約
    /// - 後: 指定の DDSD_TEXTURESTAGE と、形式の大きさの欄が 0 でなければ指定の DDSD_FVF @test(sake_ddraw_core::creation::tests::kept_flags_come_from_the_request)
    #[must_use]
    pub const fn searched(self) -> u32 {
        let kept = if self.format_size == 0 { DDSD_TEXTURESTAGE } else { DDSD_TEXTURESTAGE | DDSD_KEPT };
        self.flags & kept
    }
}

/// キューブマップの面の旗。
///
/// # 契約
/// - 後: DDSCAPS2_CUBEMAP があれば面の旗の部分、他は 0 @test(sake_ddraw_core::creation::tests::faces_need_a_cube_map)
#[must_use]
pub const fn cube_faces(caps2: u32) -> u32 {
    if caps2 & DDSCAPS2_CUBEMAP != 0 { caps2 & DDSCAPS2_FACES } else { 0 }
}

/// ミップマップの根の段の数と、面の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// 根の面の段の数。
    pub levels: u32,
    /// この面の段 (根は 0)。
    pub level: u32,
}

impl Level {
    /// この面の記述の段の数。
    ///
    /// # 契約
    /// - 拒む: 段の数より深い段は `None` @test(sake_ddraw_core::creation::tests::deeper_levels_count_fewer)
    /// - 後: 段の数から段を引いた数 @test(sake_ddraw_core::creation::tests::deeper_levels_count_fewer)
    #[must_use]
    pub const fn left(self) -> Option<u32> {
        self.levels.checked_sub(self.level)
    }
}

/// Flip の連鎖の一つの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// 根の面の性質の最初の語。
    pub caps: u32,
    /// 表の面を 0 とする順。
    pub position: u32,
}

impl Link {
    /// この面の性質の最初の語。
    ///
    /// # 契約
    /// - 後: 表の面だけが DDSCAPS_FRONTBUFFER を保ち、次の面が DDSCAPS_BACKBUFFER を持つ @test(sake_ddraw_core::creation::tests::a_chain_has_one_front_and_one_back)
    #[must_use]
    pub const fn link_caps(self) -> u32 {
        match self.position {
            0 => self.caps,
            1 => self.caps & !DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER,
            _later => self.caps & !DDSCAPS_FRONTBUFFER,
        }
    }
}

/// 記述の旗 `flags` に、幅と高さの片方だけがあるか。
///
/// # 契約
/// - 後: DDSD_WIDTH と DDSD_HEIGHT の一方だけがあれば真 @test(sake_ddraw_core::creation::tests::half_a_size_is_one_flag)
#[must_use]
pub const fn half_sized(flags: u32) -> bool {
    !matches!(flags & SIZED, 0 | SIZED)
}

/// 根の面の性質の二つ目の語: ミップマップの下の段の旗を落とし、キューブマップの面の旗は一番下の一つにする。
///
/// # 契約
/// - 後: DDSCAPS2_MIPMAPSUBLEVEL は無く、面の旗は多くても一つ @test(sake_ddraw_core::creation::tests::roots_keep_one_face)
#[must_use]
pub const fn root_caps2(caps2: u32) -> u32 {
    let caps2 = caps2 & !DDSCAPS2_MIPMAPSUBLEVEL;
    let faces = if caps2 & DDSCAPS2_CUBEMAP != 0 { caps2 & DDSCAPS2_FACES } else { 0 };
    if faces == 0 { caps2 } else { caps2 & !DDSCAPS2_FACES | first_face(faces) }
}

/// 面の性質の四つの語。
pub type CapsWords = [u32; 4];

/// 付いている面の性質と、GetAttachedSurface の求める性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holding {
    /// 付いている面の性質。
    pub has: CapsWords,
    /// 求める性質。
    pub asked: CapsWords,
}

/// 付いている面の性質 `has` が、GetAttachedSurface の求める性質 `asked` に当たるか。
///
/// # 契約
/// - 後: 求めるどの語のビットも全て持てば真。求めるビットが一つも無ければ偽 @test(sake_ddraw_core::creation::tests::a_surface_answers_its_own_bits)
#[must_use]
pub fn answers(Holding { has, asked }: Holding) -> bool {
    has.iter().zip(asked).all(|(&has, asked)| asked & !has == 0) && asked.iter().any(|&word| word != 0)
}
