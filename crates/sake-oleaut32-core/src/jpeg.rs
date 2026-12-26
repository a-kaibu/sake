//! OleLoadPicture が受ける JPEG の形。
//!
//! Windows 実機 (guest/olepicture.golden) で測った形だけを受ける: SOF0 (8 ビット、Huffman、baseline) の、全ての成分を一つの scan に
//! 入れた JPEG。成分は三つ (Y の標本化が 1x1・2x1・2x2 で Cb・Cr が 1x1) か一つ (灰色) で、色差を拡大する場合は縮めた幅が 3 以上
//! (libjpeg-turbo は幅 2 以下を滑らかに拡大しない。Windows では測っていない)。JFIF の解像度の単位は 0 (縦横の比だけ)。他は理由を
//! 付けて拒む。

use sake_num::{Absent, OrAbsent};

/// 扱わない形の理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 算術符号の表 (DAC)。
    ArithmeticTable,
    /// 色差の倍率が 1x1 でない JPEG。
    ChromaNot1x1,
    /// 色差の縮めた幅が 2 以下の JPEG (libjpeg-turbo は滑らかに拡大しない)。
    ChromaWidthAtMost2,
    /// 成分の数が 1・3 以外の JPEG。
    ComponentCountOther,
    /// SOI で始まらないデータ。
    DataNotStartingWithSoi,
    /// DNL の印。
    DnlMarker,
    /// 1x1 でない倍率の灰色の JPEG。
    GrayNot1x1,
    /// JFIF の解像度の単位が 0 (縦横の比だけ) でない JPEG。
    JfifUnitsNotZero,
    /// 圧縮のデータの後が EOI でない JPEG。
    JpegNotEndingWithEoi,
    /// JFIF の APP0 の無い JPEG。
    JpegWithoutJfif,
    /// SOF の無い JPEG。
    JpegWithoutSof,
    /// 幅か高さが 0 の JPEG (DNL の高さ)。
    JpegZeroSize,
    /// JPG の印。
    JpgMarker,
    /// Y の倍率が 1x1・2x1・2x2 以外の JPEG。
    LumaFactorOther,
    /// 長さが 2 未満の印。
    MarkerLengthBelow2,
    /// baseline でない scan (Ss・Se・Ah・Al)。
    NonBaselineScan,
    /// 成分ごとに分かれた scan。
    NonInterleavedScan,
    /// 印でない位置。
    NotAtMarker,
    /// SOF0 以外の SOF (拡張・プログレッシブ・可逆・算術)。
    OtherSofKind,
    /// 8 ビット以外の標本の精度。
    SamplePrecisionNot8,
    /// 1..=4 の外の標本化の倍率。
    SamplingFactorOutside1To4,
    /// SOF と違う順か番号の scan の成分。
    ScanComponentOrder,
    /// 二つ目の SOF。
    SecondSof,
    /// SOF の前の SOS。
    SosBeforeSof,
    /// 見出しの中の SOI・EOI・TEM・RST。
    StandaloneMarkerInHeader,
    /// 途中で切れた JPEG。
    TruncatedJpeg,
    /// 途中で切れた SOF。
    TruncatedSof,
    /// 途中で切れた SOS。
    TruncatedSos,
    /// 印の後の 0。
    ZeroAfterMarker,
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
fn word(data: &[u8], at: usize) -> Result<u16, Refused> {
    let bytes = data.get(at..).and_then(|rest| rest.first_chunk::<2>()).ok_or(Refused::TruncatedJpeg)?;
    Ok(u16::from_be_bytes(*bytes))
}

/// 印の中身 (長さの 2 バイトの後から、長さの終わりまで)。
///
/// # 契約
/// - 拒む: 長さが 2 未満かデータの外なら理由
/// - 後: 中身と、印の次の位置 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
fn segment(data: &[u8], at: usize) -> Result<(&[u8], usize), Refused> {
    let length = usize::from(word(data, at)?);
    if length < 2 {
        return Err(Refused::MarkerLengthBelow2);
    }
    let end = at.checked_add(length).ok_or(Refused::TruncatedJpeg)?;
    let body = data.get(at.wrapping_add(2)..end).ok_or(Refused::TruncatedJpeg)?;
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
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Refused>)]
    fn frame(&mut self, body: &[u8]) -> Result<(), Refused> {
        if self.size.is_some() {
            return Err(Refused::SecondSof);
        }
        if body.first() != Some(&PRECISION) {
            return Err(Refused::SamplePrecisionNot8);
        }
        let (height, width) = (word(body, 1)?, word(body, 3)?);
        if width == 0 || height == 0 {
            return Err(Refused::JpegZeroSize);
        }
        let count = *body.get(5).ok_or(Refused::TruncatedSof)?;
        if count != 1 && count != 3 {
            return Err(Refused::ComponentCountOther);
        }
        let table = body.get(6..6usize.wrapping_add(usize::from(count).wrapping_mul(3))).ok_or(Refused::TruncatedSof)?;
        for [id, factors, _] in table.as_chunks::<3>().0.iter().copied() {
            let (h, v) = (factors >> 4, factors & 15);
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) {
                return Err(Refused::SamplingFactorOutside1To4);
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
    fn scan(&self, body: &[u8]) -> Result<(), Refused> {
        if self.size.is_none() {
            return Err(Refused::SosBeforeSof);
        }
        let count = usize::from(*body.first().ok_or(Refused::TruncatedSos)?);
        if count != self.components.len() {
            return Err(Refused::NonInterleavedScan);
        }
        let table = body.get(1..1usize.wrapping_add(count.wrapping_mul(2))).ok_or(Refused::TruncatedSos)?;
        if self.components.iter().zip(table.as_chunks::<2>().0).any(|(component, &[id, _])| component.id != id) {
            return Err(Refused::ScanComponentOrder);
        }
        let tail = body.get(1usize.wrapping_add(count.wrapping_mul(2))..).ok_or(Refused::TruncatedSos)?;
        if tail != [0, 63, 0] {
            return Err(Refused::NonBaselineScan);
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
    fn measured(&self) -> Result<(), Refused> {
        if !self.jfif {
            return Err(Refused::JpegWithoutJfif);
        }
        let (width, _) = self.size.ok_or(Refused::JpegWithoutSof)?;
        match self.components.as_slice() {
            [gray] if (gray.h, gray.v) == (1, 1) => Ok(()),
            [_] => Err(Refused::GrayNot1x1),
            [y, cb, cr] if (cb.h, cb.v, cr.h, cr.v) == (1, 1, 1, 1) => match (y.h, y.v) {
                (1, 1) => Ok(()),
                (2, 1 | 2) if width > 4 => Ok(()),
                (2, 1 | 2) => Err(Refused::ChromaWidthAtMost2),
                _ => Err(Refused::LumaFactorOther),
            },
            _ => Err(Refused::ChromaNot1x1),
        }
    }
}

/// 圧縮のデータの後の初めの印が EOI か。`scan` は SOS の次の位置。
///
/// # 契約
/// - 後: 詰め物 (`FF 00`)、やり直しの印、埋め草の `FF` を除いた初めの印が `FF D9` なら真 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
fn ends_with_eoi(data: &[u8], scan: usize) -> bool {
    let coded = data.get(scan..).absent(Absent::PastEnd, &[]);
    coded.array_windows::<2>().find(|&&[sign, code]| sign == 0xff && !matches!(code, 0x00 | 0xd0..=0xd7 | 0xff)).is_some_and(|&[_, code]| code == 0xd9)
}

/// 見出しを読んで、測った形かを確かめる。
///
/// # 契約
/// - 拒む: SOI で始まらない、SOF0 以外の SOF、測っていない形 ([`Header::measured`])、圧縮のデータの後が EOI でないなら理由
/// - 後: 受けた JPEG @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
pub fn accepted(data: &[u8]) -> Result<(), Refused> {
    if data.get(..2) != Some(&[0xFF, 0xD8]) {
        return Err(Refused::DataNotStartingWithSoi);
    }
    let mut header = Header::default();
    let mut at = 2usize;
    loop {
        if data.get(at) != Some(&0xFF) {
            return Err(Refused::NotAtMarker);
        }
        let marker = *data.get(at.wrapping_add(1)).ok_or(Refused::TruncatedJpeg)?;
        at = at.wrapping_add(2);
        match marker {
            0xFF => at = at.wrapping_sub(1),
            0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7 => return Err(Refused::StandaloneMarkerInHeader),
            0xC0 => {
                let (body, next) = segment(data, at)?;
                header.frame(body)?;
                at = next;
            }
            0xC1..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return Err(Refused::OtherSofKind),
            0xC8 => return Err(Refused::JpgMarker),
            0xCC => return Err(Refused::ArithmeticTable),
            0xDC => return Err(Refused::DnlMarker),
            0xE0 => {
                let (body, next) = segment(data, at)?;
                if body.get(..5) == Some(b"JFIF\0") && !header.jfif {
                    if body.get(7) != Some(&0) {
                        return Err(Refused::JfifUnitsNotZero);
                    }
                    header.jfif = true;
                }
                at = next;
            }
            0xDA => {
                let (body, next) = segment(data, at)?;
                header.scan(body)?;
                header.measured()?;
                return if ends_with_eoi(data, next) { Ok(()) } else { Err(Refused::JpegNotEndingWithEoi) };
            }
            0x02..=0xBF | 0xC4 | 0xDB | 0xDD..=0xDF | 0xE1..=0xFE => {
                let (_, next) = segment(data, at)?;
                at = next;
            }
            0x00 => return Err(Refused::ZeroAfterMarker),
        }
    }
}

#[cfg(test)]
mod tests;
