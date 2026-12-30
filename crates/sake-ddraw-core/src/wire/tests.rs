//! 記述の構造体の読み書きの試験。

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
    prop_assert!(T::read(&exact[..short.checked_rem(wide).unwrap()]).is_none());
    prop_assert!(T::read(&bytes[..wide.wrapping_add(1)]).is_none());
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
    }
}

proptest! {
    #[test]
    fn ddraw_formats_differ_only_by_size(size in any::<u32>(), flags in any::<u32>(), bits in any::<u32>(), other in any::<u32>()) {
        let format = PixelFormat { flags, bits, ..PixelFormat::default() };
        let resized = format.same(&PixelFormat { size, ..format });
        prop_assert!(resized);
        let rebitted = format.same(&PixelFormat { bits: other, ..format });
        prop_assert_eq!(rebitted, bits == other);
    }
}
