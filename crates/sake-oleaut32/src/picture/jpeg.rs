//! OleLoadPicture の JPEG の復号。
//!
//! 受ける形は [`sake_oleaut32_core::jpeg`] で確かめ、画素は WIC と同じ読み手 (sake-image) が出す。

use crate::cases::Oleaut32Case;
use sake_image::{File, Format, Unread};
use sake_oleaut32_core::jpeg::{Refused, accepted};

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

/// 形を拒む理由を、止める使い方にする。
///
/// # 契約
/// - 後: 同じ名前の使い方 @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 列挙はどの値でも (写すだけ)
const fn case(refused: Refused) -> Oleaut32Case {
    match refused {
        Refused::ArithmeticTable => Oleaut32Case::ArithmeticTable,
        Refused::ChromaNot1x1 => Oleaut32Case::ChromaNot1x1,
        Refused::ChromaWidthAtMost2 => Oleaut32Case::ChromaWidthAtMost2,
        Refused::ComponentCountOther => Oleaut32Case::ComponentCountOther,
        Refused::DataNotStartingWithSoi => Oleaut32Case::DataNotStartingWithSoi,
        Refused::DnlMarker => Oleaut32Case::DnlMarker,
        Refused::GrayNot1x1 => Oleaut32Case::GrayNot1x1,
        Refused::JfifUnitsNotZero => Oleaut32Case::JfifUnitsNotZero,
        Refused::JpegNotEndingWithEoi => Oleaut32Case::JpegNotEndingWithEoi,
        Refused::JpegWithoutJfif => Oleaut32Case::JpegWithoutJfif,
        Refused::JpegWithoutSof => Oleaut32Case::JpegWithoutSof,
        Refused::JpegZeroSize => Oleaut32Case::JpegZeroSize,
        Refused::JpgMarker => Oleaut32Case::JpgMarker,
        Refused::LumaFactorOther => Oleaut32Case::LumaFactorOther,
        Refused::MarkerLengthBelow2 => Oleaut32Case::MarkerLengthBelow2,
        Refused::NonBaselineScan => Oleaut32Case::NonBaselineScan,
        Refused::NonInterleavedScan => Oleaut32Case::NonInterleavedScan,
        Refused::NotAtMarker => Oleaut32Case::NotAtMarker,
        Refused::OtherSofKind => Oleaut32Case::OtherSofKind,
        Refused::SamplePrecisionNot8 => Oleaut32Case::SamplePrecisionNot8,
        Refused::SamplingFactorOutside1To4 => Oleaut32Case::SamplingFactorOutside1To4,
        Refused::ScanComponentOrder => Oleaut32Case::ScanComponentOrder,
        Refused::SecondSof => Oleaut32Case::SecondSof,
        Refused::SosBeforeSof => Oleaut32Case::SosBeforeSof,
        Refused::StandaloneMarkerInHeader => Oleaut32Case::StandaloneMarkerInHeader,
        Refused::TruncatedJpeg => Oleaut32Case::TruncatedJpeg,
        Refused::TruncatedSof => Oleaut32Case::TruncatedSof,
        Refused::TruncatedSos => Oleaut32Case::TruncatedSos,
        Refused::ZeroAfterMarker => Oleaut32Case::ZeroAfterMarker,
    }
}

/// JPEG を復号する。
///
/// # 契約
/// - 拒む: 測っていない形 ([`accepted`])、解読できない表か圧縮のデータ、番地に収まらない大きさなら理由
/// - 後: 上から下の B G R の画素 (灰色は B=G=R) @test(sake::guests olepicture::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読めなければ拒む)
pub fn decode(data: &[u8]) -> Result<Image, Oleaut32Case> {
    accepted(data).map_err(case)?;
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
        let rc = include_str!("../../../../guest/olepicture.rc");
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
