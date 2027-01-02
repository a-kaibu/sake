use proptest::prelude::*;

use super::*;
use crate::jpeg_write::{Fault, Header, Pixels, Sampling, Writer, file};

/// 測ったプログラム (wicqtab) の画素: 線形合同法の乱数。
fn noise(length: u32) -> Vec<u8> {
    let mut seed = 1_u32;
    (0..length)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            seed.to_le_bytes()[2]
        })
        .collect()
}

fn header(pixels: Pixels, quality: Option<f32>) -> Header {
    let quality = quality.and_then(Quality::from_fraction).unwrap_or_default();
    Header { width: 16, height: 16, pixels, jfif: Some([0, 0]), quality, sampling: Sampling::Quarter }
}

/// 順の番号に 1 を足した値の表。`first` は初めの値の差し替え。
fn counted(first: &[i32]) -> [i32; 64] {
    let mut values = [0; 64];
    for (value, number) in values.iter_mut().zip(1..) {
        *value = number;
    }
    for (value, &from) in values.iter_mut().zip(first) {
        *value = from;
    }
    values
}

/// 直流の表の 24 バイト: 初めの数 `counts` と、値 `values`。
fn dc_bytes(counts: &[u8], values: impl Iterator<Item = u8>) -> Vec<u8> {
    let mut out = counts.to_vec();
    out.resize(12, 0);
    out.extend(values);
    out.resize(24, 0);
    out
}

/// 交流の表の 178 バイト: 附属書 K の明るさの数と、値を順に並べたもの。
fn ac_bytes(last: u8) -> Vec<u8> {
    let mut out = vec![0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, last];
    for run in 0..16_u8 {
        out.extend((0..11_u8).filter(|&size| size != 0 || run == 0 || run == 15).map(|size| (run << 4) | size));
    }
    out.resize(178, 0);
    out
}

fn reproduced(pixels: Pixels, quality: Option<f32>, custom: &Custom, length: usize, check: u32) {
    let written = file(&header(pixels, quality), custom, &noise(pixels.bytes().saturating_mul(256))).unwrap();
    assert_eq!((written.len(), zlib_rs::crc32::crc32(0, &written)), (length, check), "{quality:?}");
}

#[test]
fn given_values_are_clamped_and_scaled_only_by_a_given_quality() {
    let clamped = [0, 300, -1, 70_000];
    let inputs: [(&[i32], Option<f32>, usize, u32); 7] = [
        (&[], None, 805, 0x99a8_b7b7),
        (&[], Some(0.5), 760, 0xdbba_4f07),
        (&clamped, None, 799, 0x72e9_c1c2),
        (&clamped, Some(1.0), 1128, 0xdf7e_abaa),
        (&[], Some(0.25), 720, 0x5921_3f61),
        (&[], Some(0.9), 896, 0x1313_b2cb),
        (&[], Some(0.0), 641, 0x9b4d_d423),
    ];
    for (first, quality, length, check) in inputs {
        let quant = Quant::new(&counted(first), quality.and_then(Quality::from_fraction));
        let custom = Custom { luma: Chosen { quant: Some(quant), ..Chosen::default() }, ..Custom::default() };
        reproduced(Pixels::Bgr, quality, &custom, length, check);
    }
    let chroma = Chosen { quant: Some(Quant::new(&counted(&[]), None)), ..Chosen::default() };
    reproduced(Pixels::Bgr, None, &Custom { chroma, ..Custom::default() }, 843, 0xbcc6_bc63);
}

#[test]
fn given_huffman_tables_are_written_as_windows_writes_them() {
    let dc = || Coding::dc(&dc_bytes(&[0, 2, 3, 1, 1, 1, 1, 1, 1, 1], (0..12).rev()));
    let ac = |last| Coding::ac(&ac_bytes(last));
    let luma = |dc, ac| Custom { luma: Chosen { quant: None, dc, ac }, ..Custom::default() };
    let chroma = |dc, ac| Custom { chroma: Chosen { quant: None, dc, ac }, ..Custom::default() };
    reproduced(Pixels::Bgr, None, &luma(dc(), None), 857, 0xa494_4be3);
    reproduced(Pixels::Bgr, None, &chroma(dc(), None), 856, 0xbacd_168f);
    reproduced(Pixels::Bgr, None, &luma(None, ac(0x7d)), 868, 0x4345_69ec);
    reproduced(Pixels::Bgr, None, &chroma(None, ac(0x7d)), 864, 0x4263_16fd);
    reproduced(Pixels::Gray, None, &luma(None, ac(0x7d)), 533, 0x3e93_c061);
    reproduced(Pixels::Bgr, None, &luma(None, ac(0x10)), 759, 0xda6b_f8c0);
    // 灰色の絵は色差の表を使わないので、libjpeg が受けない値があっても書ける。
    let unused = chroma(Coding::dc(&dc_bytes(&[0, 2, 3], [200].into_iter())), None);
    reproduced(Pixels::Gray, None, &unused, 527, 0x98e2_6ddc);
}

#[test]
fn a_table_is_refused_when_its_codes_do_not_fit() {
    let values = || 0..12_u8;
    assert_eq!(Coding::dc(&dc_bytes(&[3], values())), None);
    assert_eq!(Coding::dc(&dc_bytes(&[2, 2, 2, 2, 1, 1, 1, 1], values())), None);
    assert_eq!(Coding::dc(dc_bytes(&[0, 2, 3], values()).split_at(23).0), None);
    assert_eq!(Coding::dc(&dc_bytes(&[0, 0, 0, 13], values())), None);
    assert_eq!(Coding::ac(ac_bytes(0x7d).split_at(177).0), None);
    assert_eq!(Coding::ac(&ac_bytes(0x7e)), None);
}

#[test]
fn a_table_libjpeg_does_not_take_fails_the_picture() {
    // 測った順: 長さ 2 まで・長さ 2・長さ 1 で全ての符号を使う表、空の表、15 を超える値。
    let bad = [
        dc_bytes(&[1, 2], 0..3),
        dc_bytes(&[0, 4], 0..4),
        dc_bytes(&[2], 0..2),
        dc_bytes(&[], 0..0),
        dc_bytes(&[0, 2, 3, 1, 1, 1, 1, 1, 1, 1], (0..11).chain([16])),
    ];
    for bytes in bad {
        let custom = Custom { luma: Chosen { dc: Coding::dc(&bytes), ..Chosen::default() }, ..Custom::default() };
        assert_eq!(Writer::new(&header(Pixels::Bgr, None), &custom).map(|_| ()), Err(Fault::Table), "{bytes:?}");
    }
}

#[test]
fn a_value_without_a_code_writes_nothing() {
    // 黒い 16x32 の絵 (wicenchuf): 直流の値の差の区分は表の 0 と 1 を超える。
    let short = Custom { luma: Chosen { dc: Coding::dc(&dc_bytes(&[1, 1], 0..2)), ..Chosen::default() }, ..Custom::default() };
    let header = Header { height: 32, ..header(Pixels::Bgr, None) };
    let written = file(&header, &short, &vec![0; 48 * 32]).unwrap();
    assert_eq!((written.len(), zlib_rs::crc32::crc32(0, &written)), (623, 0x47e2_a663));
}

proptest! {
    #[test]
    fn a_taken_table_has_as_many_values_as_its_counts(bytes in prop::collection::vec(0_u8..8, 178)) {
        for table in [Coding::dc(&bytes), Coding::ac(&bytes)].into_iter().flatten() {
            let total: usize = table.counts.iter().map(|&count| usize::from(count)).sum();
            prop_assert_eq!(total, table.values.len());
        }
    }

    #[test]
    fn a_given_quant_value_is_never_zero(values in prop::collection::vec(any::<i32>(), 64), fraction in prop::option::of(0.0_f32..=1.0)) {
        let natural: [i32; 64] = values.try_into().unwrap();
        let quant = Quant::new(&natural, fraction.and_then(Quality::from_fraction));
        prop_assert!(quant.steps().iter().all(|&value| value > 0));
    }
}

proptest! {
    /// 附属書 K の表は、数の和だけの値を持ち、そのまま使える。
    #[test]
    fn the_annex_tables_hold_as_many_values_as_their_counts(ac: bool, chroma: bool) {
        let class = if ac { Class::Ac } else { Class::Dc };
        let table = (if chroma { Quantizer::Chroma } else { Quantizer::Luma }).annex(class);
        let total: usize = table.counts.iter().map(|&count| usize::from(count)).sum();
        prop_assert_eq!(total, table.values.len());
    }
}
