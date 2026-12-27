//! CreateSurface が受け取る記述と、その検査。

use super::*;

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
