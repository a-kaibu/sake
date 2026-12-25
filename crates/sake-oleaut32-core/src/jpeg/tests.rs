use proptest::prelude::*;

use super::{Refused, accepted};

/// 組み立てる JPEG の中身。
#[derive(Clone, Debug)]
struct Made {
    /// JFIF の解像度の単位 (無ければ APP0 を入れない)。
    jfif: Option<u8>,
    /// SOF の印の番号。
    sof: u8,
    /// 標本の精度。
    precision: u8,
    /// 幅。
    width: u16,
    /// 高さ。
    height: u16,
    /// 成分の番号と標本化の倍率 (横, 縦)。
    components: Vec<(u8, u8, u8)>,
    /// scan の成分の番号。
    scan: Vec<u8>,
    /// scan の Ss・Se・AhAl。
    tail: [u8; 3],
    /// 圧縮のデータの後の印。
    end: u8,
}

/// 長さを付けた印。
fn marker(out: &mut Vec<u8>, code: u8, body: &[u8]) {
    out.extend([0xFF, code]);
    out.extend(u16::try_from(body.len().checked_add(2).unwrap()).unwrap().to_be_bytes());
    out.extend_from_slice(body);
}

impl Made {
    fn bytes(&self, comment: &[u8], fill: usize) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8];
        if let Some(units) = self.jfif {
            marker(&mut out, 0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, units, 0, 1, 0, 1, 0, 0]);
        }
        marker(&mut out, 0xFE, comment);
        out.extend(std::iter::repeat_n(0xFF, fill));
        let mut frame = vec![self.precision];
        frame.extend(self.height.to_be_bytes());
        frame.extend(self.width.to_be_bytes());
        frame.push(u8::try_from(self.components.len()).unwrap());
        for &(id, h, v) in &self.components {
            frame.extend([id, h.wrapping_mul(16).wrapping_add(v), 0]);
        }
        marker(&mut out, self.sof, &frame);
        let mut scan = vec![u8::try_from(self.scan.len()).unwrap()];
        for &id in &self.scan {
            scan.extend([id, 0]);
        }
        scan.extend(self.tail);
        marker(&mut out, 0xDA, &scan);
        // 圧縮のデータ: 詰め物とやり直しの印を含む。
        out.extend([0x12, 0xFF, 0x00, 0x34, 0xFF, 0xD3, 0x56, 0xFF, self.end]);
        out
    }

    /// 組み立てた値から決まる答え。見出しを読む順に拒む。
    fn answer(&self) -> Result<(), Refused> {
        if self.jfif.is_some_and(|units| units != 0) {
            return Err(Refused::JfifUnitsNotZero);
        }
        if self.sof != 0xC0 {
            return Err(Refused::OtherSofKind);
        }
        if self.precision != 8 {
            return Err(Refused::SamplePrecisionNot8);
        }
        if self.width == 0 || self.height == 0 {
            return Err(Refused::JpegZeroSize);
        }
        if ![1, 3].contains(&self.components.len()) {
            return Err(Refused::ComponentCountOther);
        }
        if self.components.iter().any(|&(_, h, v)| h == 0 || h > 4 || v == 0 || v > 4) {
            return Err(Refused::SamplingFactorOutside1To4);
        }
        if self.scan.len() != self.components.len() {
            return Err(Refused::NonInterleavedScan);
        }
        if self.scan.iter().zip(&self.components).any(|(&id, component)| id != component.0) {
            return Err(Refused::ScanComponentOrder);
        }
        if self.tail != [0, 63, 0] {
            return Err(Refused::NonBaselineScan);
        }
        if self.jfif.is_none() {
            return Err(Refused::JpegWithoutJfif);
        }
        let factors: Vec<(u8, u8)> = self.components.iter().map(|&(_, h, v)| (h, v)).collect();
        match factors[..] {
            [(1, 1)] => {}
            [_] => return Err(Refused::GrayNot1x1),
            [y, (1, 1), (1, 1)] => {
                if ![(1, 1), (2, 1), (2, 2)].contains(&y) {
                    return Err(Refused::LumaFactorOther);
                }
                // 横に半分の色差の幅は幅の半分の切り上げ。
                if y.0 == 2 && self.width.div_ceil(2) <= 2 {
                    return Err(Refused::ChromaWidthAtMost2);
                }
            }
            _ => return Err(Refused::ChromaNot1x1),
        }
        if self.end == 0xD9 { Ok(()) } else { Err(Refused::JpegNotEndingWithEoi) }
    }
}

/// 多くは `usual`、たまに `other`。
fn mostly<T: std::fmt::Debug + Clone + 'static>(usual: T, other: impl Strategy<Value = T> + 'static) -> impl Strategy<Value = T> {
    prop_oneof![6 => Just(usual), 1 => other]
}

/// 受ける形の近くの JPEG。
fn made() -> impl Strategy<Value = Made> {
    let factor = prop_oneof![8 => Just(1u8), 3 => Just(2u8), 1 => 0u8..6];
    let factors = (factor.clone(), factor);
    let chroma = prop_oneof![8 => Just((1u8, 1u8)), 1 => factors.clone()];
    let count = prop_oneof![6 => Just(3usize), 2 => Just(1usize), 1 => 0usize..5];
    let components = (count, factors, proptest::collection::vec(chroma, 4)).prop_map(|(count, luma, chroma)| {
        std::iter::once(luma).chain(chroma).take(count).zip(1u8..).map(|((h, v), id)| (id, h, v)).collect::<Vec<_>>()
    });
    let jfif = mostly(Some(0), proptest::option::of(0u8..3));
    let sof = mostly(0xC0, prop_oneof![Just(0xC1u8), Just(0xC2), Just(0xCF)]);
    let size = || prop_oneof![1 => Just(0u16), 4 => 1u16..8, 1 => any::<u16>()];
    (jfif, sof, mostly(8u8, any::<u8>()), size(), size(), components)
        .prop_flat_map(|(jfif, sof, precision, width, height, components)| {
            let ids: Vec<u8> = components.iter().map(|component| component.0).collect();
            let scan = prop_oneof![8 => Just(ids.clone()), 1 => Just(ids.clone()).prop_shuffle(), 1 => proptest::collection::vec(1u8..5, 0..5)];
            let tail = mostly([0u8, 63, 0], (0u8..2, 62u8..64, 0u8..2).prop_map(|(ss, se, ah)| [ss, se, ah]));
            let end = mostly(0xD9u8, prop_oneof![Just(0xDAu8), Just(0xC4), Just(0xD8)]);
            (scan, tail, end).prop_map(move |(scan, tail, end)| Made { jfif, sof, precision, width, height, components: components.clone(), scan, tail, end })
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 組み立てた JPEG は、組み立てた値から決まる答えになる。
    #[test]
    fn made_jpegs_get_the_answer_of_their_values(made in made(), comment in proptest::collection::vec(any::<u8>(), 0..6), fill in 0usize..3) {
        prop_assert_eq!(accepted(&made.bytes(&comment, fill)), made.answer());
    }

    /// 切れた JPEG は拒み、乱れたバイトでも止まらない。
    #[test]
    fn cut_and_broken_jpegs_are_refused(made in made(), cut in any::<prop::sample::Index>(), noise in proptest::collection::vec(any::<u8>(), 0..64)) {
        let bytes = made.bytes(&[], 0);
        prop_assert!(accepted(&bytes[..cut.index(bytes.len())]).is_err());
        prop_assert!(noise.starts_with(&[0xFF, 0xD8]) || accepted(&noise).is_err());
        let mut started = vec![0xFF, 0xD8];
        started.extend(noise);
        prop_assert!(accepted(&started).is_err());
    }
}
