//! ゲストと受け渡す DirectDraw の構造体: DDSURFACEDESC2 (中の DDPIXELFORMAT・DDSCAPS2・
//! DDCOLORKEY) と DDBLTFX。
//!
//! 位置は書かない: 各構造体は ddraw.h の順の欄を持つ `repr(C)` の型で、zerocopy がバイト列との読み書きを
//! 型から作る。大きさは const の表明で ddraw.h の sizeof と照合する。

use sake_num::{Absent, OrAbsent as _};
use zerocopy::{FromBytes, Immutable, IntoBytes};

use sake_save::{Input, LoadError, Save, Writer};

use crate::creation::{CapsWords, Holding, answers};
use crate::faces::DescForm;

/// DDSURFACEDESC2 の大きさ (sizeof)。
pub const DESC_LEN: u32 = <SurfaceDesc as Layout>::LEN;
/// DDPIXELFORMAT の大きさ (sizeof)。
pub const FORMAT_LEN: u32 = <PixelFormat as Layout>::LEN;
/// DDBLTFX の大きさ (sizeof)。
pub const FX_LEN: u32 = <BltFx as Layout>::LEN;

const _: () = assert!(DESC_LEN == 124 && FORMAT_LEN == 32 && FX_LEN == 100 && <ColorKey as Layout>::LEN == 8 && <Caps2 as Layout>::LEN == 16);

pub use repr::{BltFx, Caps2, ColorKey, PixelFormat, SurfaceDesc};

/// ゲストのメモリと同じバイト列で書く (並びは Windows の定めなので変わらない)。
impl Save for SurfaceDesc {
    fn save(&self, out: &mut Writer) {
        self.bytes().save(out);
    }

    fn load(input: Input<'_>) -> Result<SurfaceDesc, LoadError> {
        SurfaceDesc::read(&<Vec<u8>>::load(input)?).ok_or(LoadError::Malformed)
    }
}

/// 受け渡す構造体の宣言だけを置く。zerocopy の derive が作る本体は生ポインタを読むので、ここは Flux にそれを許して検査する。
/// 読み書きの論理は置かない。 @test(any_ddraw_struct_round_trips)
#[flux_rs::opts(allow_raw_deref = "ok")]
mod repr {
    use sake_save::Save;
    use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

    /// DDCOLORKEY。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub struct ColorKey {
        /// dwColorSpaceLowValue。
        pub low: u32,
        /// dwColorSpaceHighValue。
        pub high: u32,
    }

    /// DDPIXELFORMAT。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout, Save)]
    #[repr(C)]
    pub struct PixelFormat {
        /// dwSize。
        pub size: u32,
        /// dwFlags (DDPF_*)。
        pub flags: u32,
        /// dwFourCC。
        pub four_cc: u32,
        /// dwRGBBitCount (深度の形式では dwZBufferBitDepth)。
        pub bits: u32,
        /// 赤・緑・青・α の位置 (dwRBitMask・dwGBitMask・dwBBitMask・dwRGBAlphaBitMask)。
        pub masks: [u32; 4],
    }

    /// DDSCAPS2。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout, Save)]
    #[repr(C)]
    pub struct Caps2 {
        /// dwCaps。
        pub caps: u32,
        /// dwCaps2。
        pub caps2: u32,
        /// dwCaps3。
        pub caps3: u32,
        /// dwCaps4。
        pub caps4: u32,
    }

    /// DDSURFACEDESC2。共用体の欄は、sake が使う方の名前で持つ (lPitch・dwMipMapCount・
    /// ddckCKDestOverlay・dwTextureStage)。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub struct SurfaceDesc {
        /// dwSize。
        pub size: u32,
        /// dwFlags (DDSD_*)。
        pub flags: u32,
        /// dwHeight。
        pub height: u32,
        /// dwWidth。
        pub width: u32,
        /// lPitch (圧縮の面では dwLinearSize)。
        pub pitch: u32,
        /// dwBackBufferCount。
        pub back_buffers: u32,
        /// dwMipMapCount。
        pub mipmaps: u32,
        /// dwAlphaBitDepth。
        pub alpha_bits: u32,
        /// dwReserved。
        pub reserved: u32,
        /// lpSurface。
        pub surface: u32,
        /// ddckCKDestOverlay。
        pub dest_overlay: ColorKey,
        /// ddckCKDestBlt。
        pub dest_blt: ColorKey,
        /// ddckCKSrcOverlay。
        pub src_overlay: ColorKey,
        /// ddckCKSrcBlt。
        pub src_blt: ColorKey,
        /// ddpfPixelFormat。
        pub format: PixelFormat,
        /// ddsCaps。
        pub caps: Caps2,
        /// dwTextureStage。
        pub texture_stage: u32,
    }

    /// DDBLTFX。dwSize・dwDDFX、dwROP から dwAlphaSrcConst までの 18 語 (共用体は語として持つ) と、塗りの色・
    /// 二つの色のキー。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub struct BltFx {
        /// dwSize。
        pub size: u32,
        /// dwDDFX (DDBLTFX_*)。
        pub effects: u32,
        /// dwROP から dwAlphaSrcConst (共用体 lpDDSAlphaSrc) まで。
        pub rest: [u32; 18],
        /// dwFillColor (共用体 dwFillDepth・dwFillPixel・lpDDSPattern)。
        pub fill_color: u32,
        /// ddckDestColorkey。
        pub dest_key: ColorKey,
        /// ddckSrcColorkey。
        pub src_key: ColorKey,
    }
}

// ゲストは小さい端。型の欄をそのままバイト列にするので、大きい端のホストでは作らない。
const _: () = assert!(cfg!(target_endian = "little"));
const _: () = assert!(size_of::<SurfaceDesc>() == 124 && size_of::<PixelFormat>() == 32 && size_of::<BltFx>() == 100);
const _: () = assert!(size_of::<ColorKey>() == 8 && size_of::<Caps2>() == 16);

/// ゲストと受け渡す構造体。
pub trait Layout: FromBytes + IntoBytes + Immutable {
    /// 大きさ (sizeof)。
    const LEN: u32;

    /// ちょうど [`Layout::LEN`] バイトの `bytes` を読む。長さが違えば `None`。
    #[must_use]
    fn read(bytes: &[u8]) -> Option<Self>
    where
        Self: Sized,
    {
        Self::read_from_bytes(bytes).ok()
    }

    /// ゲストへ書くバイト列 ([`Layout::LEN`] バイト)。
    fn bytes(&self) -> Vec<u8> {
        self.as_bytes().to_vec()
    }
}

impl Layout for ColorKey {
    const LEN: u32 = 8;
}

impl PixelFormat {
    /// 大きさの欄のほかが同じか。
    #[must_use]
    pub fn same(&self, other: &PixelFormat) -> bool {
        PixelFormat { size: other.size, ..*self } == *other
    }
}

impl Layout for PixelFormat {
    const LEN: u32 = 32;
}

impl Caps2 {
    /// 四つの語。
    const fn words(self) -> CapsWords {
        [self.caps, self.caps2, self.caps3, self.caps4]
    }

    /// 付いている面の性質 `self` が、GetAttachedSurface の求める性質 `asked` に当たるか。
    ///
    /// # 契約
    /// - 後: 求めるどの語のビットも全て持てば真。求めるビットが一つも無ければ偽 @kani(ddraw_attachments_hold_every_asked_bit) @test(sake::guests ddmips::the_default_host_matches_windows)
    #[must_use]
    pub fn answers(self, asked: Caps2) -> bool {
        answers(Holding { has: self.words(), asked: asked.words() })
    }
}

impl Layout for Caps2 {
    const LEN: u32 = 16;
}

impl SurfaceDesc {
    /// ゲストへ渡す `form` の大きさのバイト列。
    ///
    /// # 契約
    /// - 後: 欄のバイト列の先頭の `form` の大きさ (DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並び) @test(sake::guests ddfaces::the_default_host_matches_windows)
    #[must_use]
    pub fn bytes_of(&self, form: DescForm) -> &[u8] {
        let bytes = self.as_bytes();
        bytes.get(..sake_num::host_len(form.size())).absent(Absent::OutOfRange, bytes)
    }
}

impl Layout for SurfaceDesc {
    const LEN: u32 = 10 * 4 + 4 * ColorKey::LEN + PixelFormat::LEN + Caps2::LEN + 4;
}

impl BltFx {
    /// dwROP。
    ///
    /// # 契約
    /// - 後: ラスター演算の番号 @test(sake::guests ddmix::the_default_host_matches_windows)
    #[must_use]
    pub const fn rop(&self) -> u32 {
        let [rop, ..] = self.rest;
        rop
    }
}

impl Layout for BltFx {
    const LEN: u32 = 21 * 4 + 2 * ColorKey::LEN;
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
