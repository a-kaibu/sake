//! OleLoadPicture の JPEG。
//!
//! Windows 実機 (guest/olepicture.golden) で測った形だけを受ける: SOF0 (8 ビット、Huffman、baseline) の、全ての成分を一つの scan に
//! 入れた JPEG。成分は三つ (Y の標本化が 1x1・2x1・2x2 で Cb・Cr が 1x1) か一つ (灰色) で、色差を拡大する場合は縮めた幅が 3 以上
//! (libjpeg-turbo は幅 2 以下を滑らかに拡大しない。Windows では測っていない)。JFIF の解像度の単位は 0 (縦横の比だけ)。他は理由を
//! 付けて拒む。形はここで確かめ、画素は WIC と同じ読み手 (sake-image) が出す。

use crate::win::cases::Oleaut32Case;
use sake_image::{File, Format, Unread};

/// 復号した絵 (上から下の行、行ごとに B G R を詰めて並べる)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// 幅 (画素)。
    pub width: u32,
    /// 高さ (画素)。
    pub height: u32,
    /// 画素 (行ごとに `width * 3` バイトの B G R)。
    pub bgr: Vec<u8>,
}

/// SOF0 の標本の精度 (ビット)。
const PRECISION: u8 = 8;

/// 一つの成分の宣言 (SOF0)。
#[derive(Clone, Copy, Debug)]
struct Component {
    /// 成分の番号。
    id: u8,
    /// 横の標本化の倍率。
    h: u8,
    /// 縦の標本化の倍率。
    v: u8,
}

/// 読んだ見出し。
#[derive(Debug, Default)]
struct Header {
    /// 幅と高さ。
    size: Option<(u16, u16)>,
    /// 成分。
    components: Vec<Component>,
    /// JFIF の APP0 を読んだ。
    jfif: bool,
}

/// 大きい端の 16 ビット。
///
/// # 契約
/// - 拒む: データの外なら理由
/// - 後: `at` からの 2 バイトの大きい端の値 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Result<u16, Oleaut32Case>)]
fn word(data: &[u8], at: usize) -> Result<u16, Oleaut32Case> {
    let bytes = data.get(at..).and_then(|rest| rest.first_chunk::<2>()).ok_or(Oleaut32Case::TruncatedJpeg)?;
    Ok(u16::from_be_bytes(*bytes))
}

/// 印の中身 (長さの 2 バイトの後から、長さの終わりまで)。
///
/// # 契約
/// - 拒む: 長さが 2 未満かデータの外なら理由
/// - 後: 中身と、印の次の位置 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Result<(&[u8], usize), Oleaut32Case>)]
fn segment(data: &[u8], at: usize) -> Result<(&[u8], usize), Oleaut32Case> {
    let length = usize::from(word(data, at)?);
    if length < 2 {
        return Err(Oleaut32Case::MarkerLengthBelow2);
    }
    let end = at.checked_add(length).ok_or(Oleaut32Case::TruncatedJpeg)?;
    let body = data.get(at.wrapping_add(2)..end).ok_or(Oleaut32Case::TruncatedJpeg)?;
    Ok((body, end))
}

impl Header {
    /// SOF0 を読む。
    ///
    /// # 契約
    /// - 拒む: 二つ目の SOF、8 ビット以外の精度、大きさ 0 (DNL の高さ)、成分の数が 1・3 以外、標本化の倍率が 1..=4 の外、
    ///   中身が足りなければ理由
    /// - 後: 大きさと成分を覚える @test(sake::guests olepicture::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の成分を覚えた後で止まる
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Oleaut32Case>)]
    fn frame(&mut self, body: &[u8]) -> Result<(), Oleaut32Case> {
        if self.size.is_some() {
            return Err(Oleaut32Case::SecondSof);
        }
        if body.first() != Some(&PRECISION) {
            return Err(Oleaut32Case::SamplePrecisionNot8);
        }
        let (height, width) = (word(body, 1)?, word(body, 3)?);
        if width == 0 || height == 0 {
            return Err(Oleaut32Case::JpegZeroSize);
        }
        let count = *body.get(5).ok_or(Oleaut32Case::TruncatedSof)?;
        if count != 1 && count != 3 {
            return Err(Oleaut32Case::ComponentCountOther);
        }
        let table = body.get(6..6usize.wrapping_add(usize::from(count).wrapping_mul(3))).ok_or(Oleaut32Case::TruncatedSof)?;
        for [id, factors, _] in table.as_chunks::<3>().0.iter().copied() {
            let (h, v) = (factors >> 4, factors & 15);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                return Err(Oleaut32Case::SamplingFactorOutside1To4);
            }
            self.components.push(Component { id, h, v });
        }
        self.size = Some((width, height));
        Ok(())
    }

    /// SOS を確かめる。
    ///
    /// # 契約
    /// - 拒む: SOF の前、成分の全てを一つの scan に入れていない、SOF と違う順の成分、baseline でない Ss・Se・Ah・Al、
    ///   中身が足りなければ理由
    /// - 後: 受けた scan @test(sake::guests olepicture::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&Self, &[u8]) -> Result<(), Oleaut32Case>)]
    fn scan(&self, body: &[u8]) -> Result<(), Oleaut32Case> {
        if self.size.is_none() {
            return Err(Oleaut32Case::SosBeforeSof);
        }
        let count = usize::from(*body.first().ok_or(Oleaut32Case::TruncatedSos)?);
        if count != self.components.len() {
            return Err(Oleaut32Case::NonInterleavedScan);
        }
        let table = body.get(1..1usize.wrapping_add(count.wrapping_mul(2))).ok_or(Oleaut32Case::TruncatedSos)?;
        if self.components.iter().zip(table.as_chunks::<2>().0).any(|(component, &[id, _])| component.id != id) {
            return Err(Oleaut32Case::ScanComponentOrder);
        }
        let tail = body.get(1usize.wrapping_add(count.wrapping_mul(2))..).ok_or(Oleaut32Case::TruncatedSos)?;
        if tail != [0, 63, 0] {
            return Err(Oleaut32Case::NonBaselineScan);
        }
        Ok(())
    }

    /// 測った標本化かを確かめる。
    ///
    /// # 契約
    /// - 拒む: JFIF の APP0 が無い、SOF が無い、一つの成分の倍率が 1x1 でない、三つの成分で Y が 1x1・2x1・2x2 以外か色差が 1x1 でない、
    ///   色差を横に拡大するのに縮めた幅が 2 以下なら理由
    /// - 後: 受けた形 @test(sake::guests olepicture::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 見出しはどの値でも (拒む)
    #[flux_rs::spec(fn(&Self) -> Result<(), Oleaut32Case>)]
    fn measured(&self) -> Result<(), Oleaut32Case> {
        if !self.jfif {
            return Err(Oleaut32Case::JpegWithoutJfif);
        }
        let (width, _) = self.size.ok_or(Oleaut32Case::JpegWithoutSof)?;
        match self.components.as_slice() {
            [gray] if (gray.h, gray.v) == (1, 1) => Ok(()),
            [_] => Err(Oleaut32Case::GrayNot1x1),
            [y, cb, cr] if (cb.h, cb.v, cr.h, cr.v) == (1, 1, 1, 1) => match (y.h, y.v) {
                (1, 1) => Ok(()),
                (2, 1 | 2) if width > 4 => Ok(()),
                (2, 1 | 2) => Err(Oleaut32Case::ChromaWidthAtMost2),
                _ => Err(Oleaut32Case::LumaFactorOther),
            },
            _ => Err(Oleaut32Case::ChromaNot1x1),
        }
    }
}

/// 圧縮のデータの後の初めの印が EOI か。`scan` は SOS の次の位置。
///
/// # 契約
/// - 後: 詰め物 (`FF 00`)、やり直しの印、埋め草の `FF` を除いた初めの印が `FF D9` なら真 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
#[flux_rs::spec(fn(&[u8], usize) -> bool)]
fn ends_with_eoi(data: &[u8], scan: usize) -> bool {
    let coded = data.get(scan..).unwrap_or(&[]);
    coded.array_windows::<2>().find(|&&[sign, code]| sign == 0xff && !matches!(code, 0x00 | 0xd0..=0xd7 | 0xff)).is_some_and(|&[_, code]| code == 0xd9)
}

/// 見出しを読んで、測った形かを確かめる。
///
/// # 契約
/// - 拒む: SOI で始まらない、SOF0 以外の SOF、測っていない形 ([`Header::measured`])、圧縮のデータの後が EOI でないなら理由
/// - 後: 受けた JPEG @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<(), Oleaut32Case>)]
fn accepted(data: &[u8]) -> Result<(), Oleaut32Case> {
    if data.get(..2) != Some(&[0xFF, 0xD8]) {
        return Err(Oleaut32Case::DataNotStartingWithSoi);
    }
    let mut header = Header::default();
    let mut at = 2usize;
    loop {
        if data.get(at) != Some(&0xFF) {
            return Err(Oleaut32Case::NotAtMarker);
        }
        let marker = *data.get(at.wrapping_add(1)).ok_or(Oleaut32Case::TruncatedJpeg)?;
        at = at.wrapping_add(2);
        match marker {
            0xFF => at = at.wrapping_sub(1),
            0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7 => return Err(Oleaut32Case::StandaloneMarkerInHeader),
            0xC0 => {
                let (body, next) = segment(data, at)?;
                header.frame(body)?;
                at = next;
            }
            0xC1..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err(Oleaut32Case::OtherSofKind),
            0xC8 => return Err(Oleaut32Case::JpgMarker),
            0xCC => return Err(Oleaut32Case::ArithmeticTable),
            0xDC => return Err(Oleaut32Case::DnlMarker),
            0xE0 => {
                let (body, next) = segment(data, at)?;
                if body.get(..5) == Some(b"JFIF\0") && !header.jfif {
                    if body.get(7) != Some(&0) {
                        return Err(Oleaut32Case::JfifUnitsNotZero);
                    }
                    header.jfif = true;
                }
                at = next;
            }
            0xDA => {
                let (body, next) = segment(data, at)?;
                header.scan(body)?;
                header.measured()?;
                return if ends_with_eoi(data, next) { Ok(()) } else { Err(Oleaut32Case::JpegNotEndingWithEoi) };
            }
            0x02..=0xBF | 0xC4 | 0xDB | 0xDD..=0xDF | 0xE1..=0xFE => {
                let (_, next) = segment(data, at)?;
                at = next;
            }
            0x00 => return Err(Oleaut32Case::ZeroAfterMarker),
        }
    }
}

/// JPEG を復号する。
///
/// # 契約
/// - 拒む: 測っていない形 ([`accepted`])、解読できない表か圧縮のデータ、番地に収まらない大きさなら理由
/// - 後: 上から下の B G R の画素 (灰色は B=G=R) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読めなければ拒む)
#[flux_rs::spec(fn(&[u8]) -> Result<Image, Oleaut32Case>)]
pub fn decode(data: &[u8]) -> Result<Image, Oleaut32Case> {
    accepted(data)?;
    let file = File::read(data).map_err(|why| match why {
        Unread::Fault(_) => Oleaut32Case::CorruptJpeg,
        Unread::Unmeasured => Oleaut32Case::JpegTooLarge,
    })?;
    let picture = file.pictures.first().ok_or(Oleaut32Case::CorruptJpeg)?;
    let rows = picture.pixels.as_ref().map_err(|_| Oleaut32Case::CorruptJpeg)?;
    let mut bgr = Vec::new();
    for y in 0..picture.size.height {
        if picture.format == Format::Gray8 {
            bgr.extend(rows.row(y).iter().flat_map(|&gray| [gray; 3]));
        } else {
            bgr.extend_from_slice(rows.row(y));
        }
    }
    Ok(Image { width: picture.size.width, height: picture.size.height, bgr })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Image, decode};

    /// 絵の大きさから決まる画素のバイト数。
    fn bytes(image: &Image) -> usize {
        [image.width, image.height, 3].map(|side| usize::try_from(side).unwrap()).into_iter().try_fold(1, usize::checked_mul).unwrap()
    }

    /// guest/olepicture.rc の RCDATA (16 ビットの語の並び) の JPEG。
    fn fixtures() -> Vec<Vec<u8>> {
        let rc = include_str!("../../../../../../guest/olepicture.rc");
        let mut images = Vec::new();
        for block in rc.split("BEGIN").skip(1) {
            let body = block.split("END").next().unwrap();
            let mut bytes = Vec::new();
            for word in body.split(',') {
                let word = word.trim();
                if word.is_empty() {
                    continue;
                }
                let value = u16::from_str_radix(word.trim_start_matches("0x"), 16).unwrap();
                bytes.extend_from_slice(&value.to_le_bytes());
            }
            images.push(bytes);
        }
        images
    }

    #[test]
    fn every_measured_jpeg_decodes() {
        let images = fixtures();
        assert_eq!(images.len(), 7);
        for image in images {
            let decoded = decode(&image).unwrap();
            assert_eq!(decoded.bgr.len(), bytes(&decoded));
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]
        /// 壊したデータは扱わない使い方として拒むか復号し、落ちない。
        #[test]
        fn broken_jpegs_are_refused_or_decoded(pick in 0usize..7, edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>(), 0u8..3), 1..5)) {
            let mut image = fixtures().swap_remove(pick);
            for (at, value, kind) in edits {
                let at = at.index(image.len().max(1));
                match kind {
                    0 => image[at] = value,
                    1 => image.truncate(at),
                    _ => image.insert(at, value),
                }
                if image.is_empty() {
                    break;
                }
            }
            if let Ok(decoded) = decode(&image) {
                prop_assert_eq!(decoded.bgr.len(), bytes(&decoded));
            }
        }
    }
}
