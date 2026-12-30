//! ゲストと受け渡す DirectDraw の構造体: DDSURFACEDESC2 (中の DDPIXELFORMAT・DDSCAPS2・
//! DDCOLORKEY) と DDBLTFX。
//!
//! 位置は書かない: 各構造体は ddraw.h の順の欄を持つ `repr(C)` の型で、zerocopy がバイト列との読み書きを
//! 型から作る。大きさは const の表明で ddraw.h の sizeof と照合する。

use zerocopy::{FromBytes, Immutable, IntoBytes};

use sake_save::{Input, LoadError, Save, Writer};

use super::query::DescForm;
use sake_ddraw_core::creation::{CapsWords, Holding, answers};
use sake::end::End;
use sake::guest::host_len;
use sake::win::state;

/// DDSURFACEDESC2 の大きさ (sizeof)。
pub(super) const DESC_LEN: u32 = <SurfaceDesc as Layout>::LEN;
/// DDPIXELFORMAT の大きさ (sizeof)。
pub(super) const FORMAT_LEN: u32 = <PixelFormat as Layout>::LEN;
/// DDBLTFX の大きさ (sizeof)。
pub(super) const FX_LEN: u32 = <BltFx as Layout>::LEN;

const _: () = assert!(DESC_LEN == 124 && FORMAT_LEN == 32 && FX_LEN == 100 && <ColorKey as Layout>::LEN == 8 && <Caps2 as Layout>::LEN == 16);

pub(crate) use wire::{Caps2, PixelFormat};
pub(super) use wire::{BltFx, ColorKey, SurfaceDesc};

/// ゲストのメモリと同じバイト列で書く (並びは Windows の定めなので変わらない)。
impl Save for SurfaceDesc {
    fn save(&self, out: &mut Writer) {
        self.bytes().save(out);
    }

    fn load(input: Input<'_>) -> Result<SurfaceDesc, LoadError> {
        SurfaceDesc::read(&<Vec<u8>>::load(input)?).map_err(|_| LoadError::Malformed)
    }
}

/// 受け渡す構造体の宣言だけを置く。zerocopy の derive が作る本体は生ポインタを読むので、ここは Flux にそれを許して検査する。
/// 読み書きの論理は置かない。 @test(any_ddraw_struct_round_trips)
#[flux_rs::opts(allow_raw_deref = "ok")]
mod wire {
    use sake_save::Save;
    use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

    /// DDCOLORKEY。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub(in crate::ddraw) struct ColorKey {
        pub low: u32,
        pub high: u32,
    }

    /// DDPIXELFORMAT。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout, Save)]
    #[repr(C)]
    pub(crate) struct PixelFormat {
        pub size: u32,
        pub flags: u32,
        pub four_cc: u32,
        pub bits: u32,
        /// 赤・緑・青・α の位置 (dwRBitMask・dwGBitMask・dwBBitMask・dwRGBAlphaBitMask)。
        pub masks: [u32; 4],
    }

    /// DDSCAPS2。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout, Save)]
    #[repr(C)]
    pub(crate) struct Caps2 {
        pub caps: u32,
        pub caps2: u32,
        pub caps3: u32,
        pub caps4: u32,
    }

    /// DDSURFACEDESC2。共用体の欄は、sake が使う方の名前で持つ (lPitch・dwMipMapCount・
    /// ddckCKDestOverlay・dwTextureStage)。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub(in crate::ddraw) struct SurfaceDesc {
        pub size: u32,
        pub flags: u32,
        pub height: u32,
        pub width: u32,
        pub pitch: u32,
        pub back_buffers: u32,
        pub mipmaps: u32,
        pub alpha_bits: u32,
        pub reserved: u32,
        pub surface: u32,
        pub dest_overlay: ColorKey,
        pub dest_blt: ColorKey,
        pub src_overlay: ColorKey,
        pub src_blt: ColorKey,
        pub format: PixelFormat,
        pub caps: Caps2,
        pub texture_stage: u32,
    }

    /// DDBLTFX。dwSize・dwDDFX、dwROP から dwAlphaSrcConst までの 18 語 (共用体は語として持つ) と、塗りの色・
    /// 二つの色のキー。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub(in crate::ddraw) struct BltFx {
        pub size: u32,
        /// dwDDFX (DDBLTFX_*)。
        pub effects: u32,
        /// dwROP から dwAlphaSrcConst (共用体 lpDDSAlphaSrc) まで。
        pub rest: [u32; 18],
        /// dwFillColor (共用体 dwFillDepth・dwFillPixel・lpDDSPattern)。
        pub fill_color: u32,
        pub dest_key: ColorKey,
        pub src_key: ColorKey,
    }
}

// ゲストは小さい端。型の欄をそのままバイト列にするので、大きい端のホストでは作らない。
const _: () = assert!(cfg!(target_endian = "little"));
const _: () = assert!(size_of::<SurfaceDesc>() == 124 && size_of::<PixelFormat>() == 32 && size_of::<BltFx>() == 100);
const _: () = assert!(size_of::<ColorKey>() == 8 && size_of::<Caps2>() == 16);

/// ゲストと受け渡す構造体。
pub(super) trait Layout: FromBytes + IntoBytes + Immutable {
    /// 大きさ (sizeof)。
    const LEN: u32;

    /// ちょうど [`Layout::LEN`] バイトの `bytes` を読む。
    fn read(bytes: &[u8]) -> Result<Self, End>
    where
        Self: Sized,
    {
        Self::read_from_bytes(bytes).map_err(|_| state("構造体の長さ"))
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
    pub(super) fn same(&self, other: &PixelFormat) -> bool {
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
    pub(super) fn answers(self, asked: Caps2) -> bool {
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
    pub(super) fn bytes_of(&self, form: DescForm) -> Vec<u8> {
        let mut bytes = self.bytes();
        bytes.truncate(host_len(form.size()));
        bytes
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
    pub(super) const fn rop(&self) -> u32 {
        let [rop, ..] = self.rest;
        rop
    }
}

impl Layout for BltFx {
    const LEN: u32 = 21 * 4 + 2 * ColorKey::LEN;
}

#[cfg(test)]
mod tests;
