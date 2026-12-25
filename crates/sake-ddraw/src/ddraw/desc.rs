//! ゲストと受け渡す DirectDraw の構造体: DDSURFACEDESC2 (中の DDPIXELFORMAT・DDSCAPS2・
//! DDCOLORKEY) と DDBLTFX。
//!
//! 位置は書かない: 各構造体は ddraw.h の順の欄を持つ `repr(C)` の型で、zerocopy がバイト列との読み書きを
//! 型から作る。大きさは const の表明で ddraw.h の sizeof と照合する。

use zerocopy::{FromBytes, Immutable, IntoBytes};

use sake_save::{Input, LoadError, Save, Writer};
use sake_save::shape::{Shape, Shapes};

use super::query::DescForm;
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
pub(super) use wire::{BltFx, ColorKey, SurfaceDesc, Tlvertex};

/// ゲストのメモリと同じバイト列で書く (並びは Windows の定めなので変わらない)。
impl Save for SurfaceDesc {
    fn save(&self, out: &mut Writer) {
        self.bytes().save(out);
    }

    fn load(input: Input<'_>) -> Result<SurfaceDesc, LoadError> {
        SurfaceDesc::read(&<Vec<u8>>::load(input)?).map_err(|_| LoadError::Malformed)
    }

    fn shape(shapes: &Shapes) -> Shape {
        <Vec<u8>>::shape(shapes)
    }
}

/// 受け渡す構造体の宣言だけを置く。zerocopy の derive が作る本体は Flux が解析できないので、ここは信頼済みにする。
/// 読み書きの論理は置かない。 @test(any_ddraw_struct_round_trips)
#[flux_rs::trusted]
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
        #[save(1)]
        pub size: u32,
        #[save(2)]
        pub flags: u32,
        #[save(3)]
        pub four_cc: u32,
        #[save(4)]
        pub bits: u32,
        /// 赤・緑・青・α の位置 (dwRBitMask・dwGBitMask・dwBBitMask・dwRGBAlphaBitMask)。
        #[save(5)]
        pub masks: [u32; 4],
    }

    /// DDSCAPS2。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout, Save)]
    #[repr(C)]
    pub(crate) struct Caps2 {
        #[save(1)]
        pub caps: u32,
        #[save(2)]
        pub caps2: u32,
        #[save(3)]
        pub caps3: u32,
        #[save(4)]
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

    /// D3DFVF_TLVERTEX の頂点 (32 バイト): sx sy sz rhw color specular tu tv。
    /// 浮動小数点の欄は語の並びのまま持ち、読む側で意味を付ける。
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, FromBytes, IntoBytes, Immutable, KnownLayout)]
    #[repr(C)]
    pub(in crate::ddraw) struct Tlvertex {
        pub sx: u32,
        pub sy: u32,
        pub sz: u32,
        pub rhw: u32,
        pub color: u32,
        pub specular: u32,
        pub tu: u32,
        pub tv: u32,
    }
}

// ゲストは小さい端。型の欄をそのままバイト列にするので、大きい端のホストでは作らない。
const _: () = assert!(cfg!(target_endian = "little"));
const _: () = assert!(size_of::<SurfaceDesc>() == 124 && size_of::<PixelFormat>() == 32 && size_of::<BltFx>() == 100);
const _: () = assert!(size_of::<ColorKey>() == 8 && size_of::<Caps2>() == 16 && size_of::<Tlvertex>() == 32);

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
    /// 付いている面の性質 `self` が、GetAttachedSurface の求める性質 `asked` に当たるか。
    ///
    /// # 契約
    /// - 後: 求めるどの語のビットも全て持てば真。求めるビットが一つも無ければ偽 @kani(ddraw_attachments_hold_every_asked_bit) @test(sake::guests ddmips::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    pub(super) const fn answers(self, asked: Caps2) -> bool {
        let missing = asked.caps & !self.caps | asked.caps2 & !self.caps2 | asked.caps3 & !self.caps3 | asked.caps4 & !self.caps4;
        missing == 0 && asked.caps | asked.caps2 | asked.caps3 | asked.caps4 != 0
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
    ///
    /// 篩型で絞らない: 欄はどの値でも (並べるだけ)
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
    ///
    /// 篩型で絞らない: 語を返すだけ
    pub(super) const fn rop(&self) -> u32 {
        let [rop, ..] = self.rest;
        rop
    }
}

impl Layout for BltFx {
    const LEN: u32 = 21 * 4 + 2 * ColorKey::LEN;
}

impl Layout for Tlvertex {
    const LEN: u32 = 32;
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// ddraw.h の各欄の位置 (DDSURFACEDESC2・DDPIXELFORMAT・DDSCAPS2 の宣言を数えた値)。実装の
    /// 欄の順とは別に書き、取り違えを見つける。
    const DOCUMENTED: [(&str, usize); 31] = [
        ("dwSize", 0), ("dwFlags", 4), ("dwHeight", 8), ("dwWidth", 12), ("lPitch", 16),
        ("dwBackBufferCount", 20), ("dwMipMapCount", 24), ("dwAlphaBitDepth", 28), ("dwReserved", 32), ("lpSurface", 36),
        ("ddckCKDestOverlay.low", 40), ("ddckCKDestOverlay.high", 44), ("ddckCKDestBlt.low", 48), ("ddckCKDestBlt.high", 52),
        ("ddckCKSrcOverlay.low", 56), ("ddckCKSrcOverlay.high", 60), ("ddckCKSrcBlt.low", 64), ("ddckCKSrcBlt.high", 68),
        ("ddpf.dwSize", 72), ("ddpf.dwFlags", 76), ("ddpf.dwFourCC", 80), ("ddpf.dwRGBBitCount", 84),
        ("ddpf.dwRBitMask", 88), ("ddpf.dwGBitMask", 92), ("ddpf.dwBBitMask", 96), ("ddpf.dwRGBAlphaBitMask", 100),
        ("ddsCaps.dwCaps", 104), ("ddsCaps.dwCaps2", 108), ("ddsCaps.dwCaps3", 112), ("ddsCaps.dwCaps4", 116),
        ("dwTextureStage", 120),
    ];

    /// 名前の欄の値。
    fn field(desc: &SurfaceDesc, name: &str) -> u32 {
        match name {
            "dwSize" => desc.size,
            "dwFlags" => desc.flags,
            "dwHeight" => desc.height,
            "dwWidth" => desc.width,
            "lPitch" => desc.pitch,
            "dwBackBufferCount" => desc.back_buffers,
            "dwMipMapCount" => desc.mipmaps,
            "dwAlphaBitDepth" => desc.alpha_bits,
            "dwReserved" => desc.reserved,
            "lpSurface" => desc.surface,
            "ddckCKDestOverlay.low" => desc.dest_overlay.low,
            "ddckCKDestOverlay.high" => desc.dest_overlay.high,
            "ddckCKDestBlt.low" => desc.dest_blt.low,
            "ddckCKDestBlt.high" => desc.dest_blt.high,
            "ddckCKSrcOverlay.low" => desc.src_overlay.low,
            "ddckCKSrcOverlay.high" => desc.src_overlay.high,
            "ddckCKSrcBlt.low" => desc.src_blt.low,
            "ddckCKSrcBlt.high" => desc.src_blt.high,
            "ddpf.dwSize" => desc.format.size,
            "ddpf.dwFlags" => desc.format.flags,
            "ddpf.dwFourCC" => desc.format.four_cc,
            "ddpf.dwRGBBitCount" => desc.format.bits,
            "ddpf.dwRBitMask" => desc.format.masks[0],
            "ddpf.dwGBitMask" => desc.format.masks[1],
            "ddpf.dwBBitMask" => desc.format.masks[2],
            "ddpf.dwRGBAlphaBitMask" => desc.format.masks[3],
            "ddsCaps.dwCaps" => desc.caps.caps,
            "ddsCaps.dwCaps2" => desc.caps.caps2,
            "ddsCaps.dwCaps3" => desc.caps.caps3,
            "ddsCaps.dwCaps4" => desc.caps.caps4,
            "dwTextureStage" => desc.texture_stage,
            other => panic!("知らない欄 {other}"),
        }
    }

    #[test]
    fn every_field_of_the_surface_desc_is_at_its_documented_offset() {
        for (name, offset) in DOCUMENTED {
            let mut bytes = vec![0u8; 124];
            bytes[offset..offset.wrapping_add(4)].copy_from_slice(&0xA1B2_C3D4u32.to_le_bytes());
            let desc = SurfaceDesc::read(&bytes).unwrap();
            for (other, _) in DOCUMENTED {
                let expected = if other == name { 0xA1B2_C3D4 } else { 0 };
                assert_eq!(field(&desc, other), expected, "{offset} に置いた値を {other} が読んだ (置いたのは {name})");
            }
            assert_eq!(desc.bytes(), bytes, "{name}");
        }
    }

    /// DDBLTFX の欄の位置 (ddraw.h)。
    const FX_DOCUMENTED: [(&str, usize); 7] = [("dwSize", 0), ("dwDDFX", 4), ("dwFillColor", 80), ("ddckDestColorkey.low", 84), ("ddckDestColorkey.high", 88), ("ddckSrcColorkey.low", 92), ("ddckSrcColorkey.high", 96)];

    fn fx_field(fx: &BltFx, name: &str) -> u32 {
        match name {
            "dwSize" => fx.size,
            "dwDDFX" => fx.effects,
            "dwFillColor" => fx.fill_color,
            "ddckDestColorkey.low" => fx.dest_key.low,
            "ddckDestColorkey.high" => fx.dest_key.high,
            "ddckSrcColorkey.low" => fx.src_key.low,
            "ddckSrcColorkey.high" => fx.src_key.high,
            other => panic!("知らない欄 {other}"),
        }
    }

    #[test]
    fn every_named_field_of_the_blt_fx_is_at_its_documented_offset() {
        for (name, offset) in FX_DOCUMENTED {
            let mut bytes = vec![0u8; 100];
            bytes[offset..offset.wrapping_add(4)].copy_from_slice(&0xA1B2_C3D4u32.to_le_bytes());
            let fx = BltFx::read(&bytes).unwrap();
            for (other, _) in FX_DOCUMENTED {
                let expected = if other == name { 0xA1B2_C3D4 } else { 0 };
                assert_eq!(fx_field(&fx, other), expected, "{offset} に置いた値を {other} が読んだ (置いたのは {name})");
            }
            // 名前を付けない欄は名前の欄の間にだけある。
            assert_eq!(fx.rest, [0; 18], "{name}");
        }
    }

    /// どんなバイト列も読んで書けば同じ列になり、長さが違えば読まない。
    fn round_trips<T: Layout>(bytes: &[u8], short: usize) -> Result<(), TestCaseError> {
        let wide = usize::try_from(T::LEN).unwrap();
        let exact = &bytes[..wide];
        prop_assert_eq!(T::read(exact).unwrap().bytes(), exact.to_vec());
        prop_assert!(T::read(&exact[..short.checked_rem(wide).unwrap()]).is_err());
        prop_assert!(T::read(&bytes[..wide.wrapping_add(1)]).is_err());
        Ok(())
    }

    proptest! {
        #[test]
        fn any_ddraw_struct_round_trips(bytes in proptest::collection::vec(any::<u8>(), 125), short in any::<usize>()) {
            round_trips::<SurfaceDesc>(&bytes, short)?;
            round_trips::<BltFx>(&bytes, short)?;
            round_trips::<PixelFormat>(&bytes, short)?;
            round_trips::<Caps2>(&bytes, short)?;
            round_trips::<ColorKey>(&bytes, short)?;
            round_trips::<Tlvertex>(&bytes, short)?;
        }
    }
}
