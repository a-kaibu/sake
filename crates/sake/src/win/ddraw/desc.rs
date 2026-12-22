//! ゲストと受け渡す DirectDraw の構造体: DDSURFACEDESC2 (中の DDPIXELFORMAT・DDSCAPS2・
//! DDCOLORKEY) と DDBLTFX。
//!
//! 位置は書かない: 各構造体は欄を ddraw.h の順に一つずつ読み書きし ([`Reader`]・[`Writer`])、
//! 位置は前の欄の大きさの和になる。大きさ ([`Layout::LEN`]) は const の表明で ddraw.h の sizeof
//! と照合し、読むときは長さがちょうどであることを確かめる。

use super::query::DescForm;
use crate::end::End;
use crate::guest::host_len;
use crate::win::state;

/// DDSURFACEDESC2 の大きさ (sizeof)。
pub(super) const DESC_LEN: u32 = <SurfaceDesc as Layout>::LEN;
/// DDPIXELFORMAT の大きさ (sizeof)。
pub(super) const FORMAT_LEN: u32 = <PixelFormat as Layout>::LEN;
/// DDBLTFX の大きさ (sizeof)。
pub(super) const FX_LEN: u32 = <BltFx as Layout>::LEN;

const _: () = assert!(DESC_LEN == 124 && FORMAT_LEN == 32 && FX_LEN == 100 && <ColorKey as Layout>::LEN == 8 && <Caps2 as Layout>::LEN == 16);

/// 欄を ddraw.h の順に読む。
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// # 契約
    /// - 拒む: 残りが 4 バイトに満たなければ内部の不変条件の違反
    /// - 後: 今の位置の小さい端の語を返し、位置を 4 進める
    /// - 変える: self.at
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, End>)]
    fn word(&mut self) -> Result<u32, End> {
        let end = self.at.checked_add(4).ok_or(state("記述の位置"))?;
        let mut four = [0u8; 4];
        four.copy_from_slice(self.bytes.get(self.at..end).ok_or(state("記述の長さ"))?);
        self.at = end;
        Ok(u32::from_le_bytes(four))
    }

    /// # 契約
    /// - 拒む: 残りが `N` 語に満たなければ内部の不変条件の違反
    /// - 後: 今の位置から `N` 語を順に読み、位置を `4 * N` 進める
    /// - 変える: self.at
    /// - 失敗: 変えうる self.at — 読めた語の分だけ位置が進む
    ///
    /// 篩型で絞らない: 語はどの値でも (読んで進めるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<[u32; N], End>)]
    fn words<const N: usize>(&mut self) -> Result<[u32; N], End> {
        let mut out = [0u32; N];
        for word in &mut out {
            *word = self.word()?;
        }
        Ok(out)
    }
}

/// 欄を ddraw.h の順に書く。
pub(super) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// # 契約
    /// - 後: 語を小さい端の 4 バイトで足す
    /// - 変える: self.bytes
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    fn word(&mut self, value: u32) {
        self.bytes.extend_from_slice(&value.to_le_bytes());
    }

    /// # 契約
    /// - 後: 語を順に小さい端の 4 バイトずつ足す
    /// - 変える: self.bytes
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, &[u32]))]
    fn words(&mut self, values: &[u32]) {
        for value in values {
            self.word(*value);
        }
    }
}

/// ゲストと受け渡す構造体。
pub(super) trait Layout: Sized {
    /// 大きさ (sizeof)。
    const LEN: u32;
    /// 欄を順に読む。
    ///
    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: 構造体の欄を Windows の並びの順に読み、位置をその分進める
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<Self, End>;
    /// 欄を順に書く。
    ///
    /// # 契約
    /// - 後: 構造体の欄を Windows の並びの順に足す。`take` の逆
    /// - 変える: to
    fn put(&self, to: &mut Writer);

    /// ちょうど [`Layout::LEN`] バイトの `bytes` を読む。
    ///
    /// # 契約
    /// - 拒む: 長さが [`Layout::LEN`] でないか読み残しがあれば内部の不変条件の違反
    /// - 後: `bytes` を読んだ構造体
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&[u8]) -> Result<Self, End>)]
    fn read(bytes: &[u8]) -> Result<Self, End> {
        let mut from = Reader { bytes, at: 0 };
        let value = Self::take(&mut from)?;
        if usize::try_from(Self::LEN).ok() != Some(bytes.len()) || from.at != bytes.len() {
            return Err(state("構造体の長さ"));
        }
        Ok(value)
    }

    /// ゲストへ書くバイト列 ([`Layout::LEN`] バイト)。
    ///
    /// # 契約
    /// - 後: `put` が書く [`Layout::LEN`] バイト
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self) -> Vec<u8>)]
    fn bytes(&self) -> Vec<u8> {
        let mut to = Writer { bytes: Vec::with_capacity(host_len(Self::LEN)) };
        self.put(&mut to);
        to.bytes
    }
}

/// DDCOLORKEY。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ColorKey {
    pub low: u32,
    pub high: u32,
}

impl Layout for ColorKey {
    const LEN: u32 = 8;

    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: low, high を順に読んだ値
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<ColorKey, End> {
        Ok(ColorKey { low: from.word()?, high: from.word()? })
    }

    /// # 契約
    /// - 後: low, high を順に足す
    /// - 変える: to
    fn put(&self, to: &mut Writer) {
        to.words(&[self.low, self.high]);
    }
}

/// DDPIXELFORMAT。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PixelFormat {
    pub size: u32,
    pub flags: u32,
    pub four_cc: u32,
    pub bits: u32,
    /// 赤・緑・青・α の位置 (dwRBitMask・dwGBitMask・dwBBitMask・dwRGBAlphaBitMask)。
    pub masks: [u32; 4],
}

impl PixelFormat {
    /// 大きさの欄のほかが同じか。
    ///
    /// # 契約
    /// - 後: 旗・FourCC・ビット数・マスクが全て同じなら真
    ///
    /// 篩型で絞らない: 語はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    pub(super) fn same(&self, other: &PixelFormat) -> bool {
        PixelFormat { size: other.size, ..*self } == *other
    }
}

impl Layout for PixelFormat {
    const LEN: u32 = 32;

    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: size, flags, four_cc, bits, masks を順に読んだ値
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<PixelFormat, End> {
        let [size, flags, four_cc, bits] = from.words()?;
        Ok(PixelFormat { size, flags, four_cc, bits, masks: from.words()? })
    }

    /// # 契約
    /// - 後: size, flags, four_cc, bits, masks を順に足す
    /// - 変える: to
    fn put(&self, to: &mut Writer) {
        to.words(&[self.size, self.flags, self.four_cc, self.bits]);
        to.words(&self.masks);
    }
}

/// DDSCAPS2。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Caps2 {
    pub caps: u32,
    pub caps2: u32,
    pub caps3: u32,
    pub caps4: u32,
}

impl Caps2 {
    /// 付いている面の性質 `self` が、GetAttachedSurface の求める性質 `asked` に当たるか。
    ///
    /// # 契約
    /// - 後: 求めるどの語のビットも全て持てば真。求めるビットが一つも無ければ偽 @kani(ddraw_attachments_hold_every_asked_bit) @test(sake::guests ddmips::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
    #[flux_rs::spec(fn(Self, Self) -> bool)]
    pub(super) const fn answers(self, asked: Caps2) -> bool {
        let missing = asked.caps & !self.caps | asked.caps2 & !self.caps2 | asked.caps3 & !self.caps3 | asked.caps4 & !self.caps4;
        missing == 0 && asked.caps | asked.caps2 | asked.caps3 | asked.caps4 != 0
    }
}

impl Layout for Caps2 {
    const LEN: u32 = 16;

    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: caps 4 語 を順に読んだ値
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<Caps2, End> {
        let [caps, caps2, caps3, caps4] = from.words()?;
        Ok(Caps2 { caps, caps2, caps3, caps4 })
    }

    /// # 契約
    /// - 後: caps 4 語 を順に足す
    /// - 変える: to
    fn put(&self, to: &mut Writer) {
        to.words(&[self.caps, self.caps2, self.caps3, self.caps4]);
    }
}

/// DDSURFACEDESC2。共用体の欄は、sake が使う方の名前で持つ (lPitch・dwMipMapCount・
/// ddckCKDestOverlay・dwTextureStage)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SurfaceDesc {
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

impl SurfaceDesc {
    /// ゲストへ渡す `form` の大きさのバイト列。
    ///
    /// # 契約
    /// - 後: 欄のバイト列の先頭の `form` の大きさ (DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並び) @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(&Self, DescForm) -> Vec<u8>)]
    pub(super) fn bytes_of(&self, form: DescForm) -> Vec<u8> {
        let mut bytes = self.bytes();
        bytes.truncate(host_len(form.size()));
        bytes
    }
}

impl Layout for SurfaceDesc {
    const LEN: u32 = 10 * 4 + 4 * ColorKey::LEN + PixelFormat::LEN + Caps2::LEN + 4;

    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: DDSURFACEDESC2 の全ての欄 を順に読んだ値
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<SurfaceDesc, End> {
        let [size, flags, height, width, pitch, back_buffers, mipmaps, alpha_bits, reserved, surface] = from.words()?;
        let [dest_overlay, dest_blt, src_overlay, src_blt] = [ColorKey::take(from)?, ColorKey::take(from)?, ColorKey::take(from)?, ColorKey::take(from)?];
        let (format, caps, texture_stage) = (PixelFormat::take(from)?, Caps2::take(from)?, from.word()?);
        Ok(SurfaceDesc { size, flags, height, width, pitch, back_buffers, mipmaps, alpha_bits, reserved, surface, dest_overlay, dest_blt, src_overlay, src_blt, format, caps, texture_stage })
    }

    /// # 契約
    /// - 後: DDSURFACEDESC2 の全ての欄 を順に足す
    /// - 変える: to
    fn put(&self, to: &mut Writer) {
        to.words(&[self.size, self.flags, self.height, self.width, self.pitch, self.back_buffers, self.mipmaps, self.alpha_bits, self.reserved, self.surface]);
        for key in [self.dest_overlay, self.dest_blt, self.src_overlay, self.src_blt] {
            key.put(to);
        }
        self.format.put(to);
        self.caps.put(to);
        to.word(self.texture_stage);
    }
}

/// DDBLTFX。dwSize・dwDDFX、dwROP から dwAlphaSrcConst までの 18 語 (共用体は語として持つ) と、塗りの色・
/// 二つの色のキー。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct BltFx {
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

impl BltFx {
    /// dwROP。
    ///
    /// # 契約
    /// - 後: ラスター演算の番号 @test(sake::guests ddmix::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語を返すだけ
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn rop(&self) -> u32 {
        let [rop, ..] = self.rest;
        rop
    }
}

impl Layout for BltFx {
    const LEN: u32 = 21 * 4 + 2 * ColorKey::LEN;

    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: DDBLTFX の欄 を順に読んだ値
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<BltFx, End> {
        let [size, effects] = from.words()?;
        let rest = from.words()?;
        let fill_color = from.word()?;
        Ok(BltFx { size, effects, rest, fill_color, dest_key: ColorKey::take(from)?, src_key: ColorKey::take(from)? })
    }

    /// # 契約
    /// - 後: DDBLTFX の欄 を順に足す
    /// - 変える: to
    fn put(&self, to: &mut Writer) {
        to.words(&[self.size, self.effects]);
        to.words(&self.rest);
        to.word(self.fill_color);
        self.dest_key.put(to);
        self.src_key.put(to);
    }
}

/// D3DFVF_TLVERTEX の頂点 (32 バイト): sx sy sz rhw color specular tu tv。
/// 浮動小数点の欄は語の並びのまま持ち、読む側で意味を付ける。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Tlvertex {
    pub sx: u32,
    pub sy: u32,
    pub sz: u32,
    pub rhw: u32,
    pub color: u32,
    pub specular: u32,
    pub tu: u32,
    pub tv: u32,
}

impl Layout for Tlvertex {
    const LEN: u32 = 32;

    /// # 契約
    /// - 拒む: 足りなければ内部の不変条件の違反
    /// - 後: sx, sy, sz, rhw, color, specular, tu, tv を順に読んだ値
    /// - 変える: from
    /// - 失敗: 変えうる from — 読めた欄の分だけ位置が進む
    fn take(from: &mut Reader<'_>) -> Result<Tlvertex, End> {
        let [sx, sy, sz, rhw, color, specular, tu, tv] = from.words::<8>()?;
        Ok(Tlvertex { sx, sy, sz, rhw, color, specular, tu, tv })
    }

    /// # 契約
    /// - 後: sx, sy, sz, rhw, color, specular, tu, tv を順に足す
    /// - 変える: to
    fn put(&self, to: &mut Writer) {
        to.words(&[self.sx, self.sy, self.sz, self.rhw, self.color, self.specular, self.tu, self.tv]);
    }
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
