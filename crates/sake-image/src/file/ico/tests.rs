//! ICO の読み方の試験。

use super::order::{Shape, Source};
use super::{crowded, named, read};
use crate::Format;
use crate::file::{Fault, Picture, Reads, Rows, Unread};

/// 目録と絵を並べたファイル。絵は (辺, 中身)。
fn icon(images: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut file = vec![0, 0, 1, 0];
    file.extend_from_slice(&u16::try_from(images.len()).unwrap().to_le_bytes());
    let mut start = images.len().saturating_mul(16).saturating_add(6);
    for (side, body) in images {
        file.extend_from_slice(&[*side, *side, 0, 0, 1, 0, 32, 0]);
        file.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        file.extend_from_slice(&u32::try_from(start).unwrap().to_le_bytes());
        start = start.saturating_add(body.len());
    }
    for (_, body) in images {
        file.extend_from_slice(body);
    }
    file
}

/// 2×2 の DIB。画素は下の行から。
fn dib(bits: u16, compression: u32, rest: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    for value in [40_u32, 2, 4] {
        body.extend_from_slice(&value.to_le_bytes());
    }
    body.extend_from_slice(&[1, 0]);
    body.extend_from_slice(&bits.to_le_bytes());
    body.extend_from_slice(&compression.to_le_bytes());
    body.resize(40, 0);
    body.extend_from_slice(rest);
    body
}

#[test]
fn only_icons_and_cursors_are_read_as_icons() {
    assert!(named(&[0, 0, 1, 0]) && named(&[0, 0, 2, 0]));
    assert!(!named(&[0, 0, 3, 0]) && !named(&[1, 0, 1, 0]) && !named(&[0, 0, 1]));
}

#[test]
fn icons_are_decoded_to_bgra() {
    // 下の行の左と上の行の右に透明の印。
    let mask = [0x80, 0, 0, 0, 0x40, 0, 0, 0];
    let pixels = [1_u8, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0];
    let file = icon(&[(2, dib(32, 0, &[pixels.as_slice(), &mask].concat()))]);
    let pictures = read(&file).unwrap();
    assert_eq!((pictures[0].format, pictures[0].resolution), (Format::Bgra32, [96.0; 2]));
    let rows = pictures[0].pixels.as_ref().unwrap();
    assert_eq!(rows.row(0), [7, 8, 9, 255, 0, 0, 0, 0]);
    assert_eq!(rows.row(1), [0, 0, 0, 0, 4, 5, 6, 255]);
    // 0x0003 は青の 24。
    let high = icon(&[(2, dib(16, 0, &[3, 0, 6, 0, 9, 0, 12, 0, 0, 0, 0, 0, 0, 0, 0, 0]))]);
    assert_eq!(read(&high).unwrap()[0].pixels.as_ref().unwrap().row(1), [24, 0, 0, 255, 49, 0, 0, 255]);
}

#[test]
fn broken_icons_answer_as_windows() {
    let good = dib(32, 0, &[0; 24]);
    let cases = [
        (icon(&[]), Unread::Fault(Fault::Header)),
        (icon(&[(2, good.clone())])[..12].to_vec(), Unread::Fault(Fault::Pixels)),
        (icon(&[(2, good[..55].to_vec())]), Unread::Fault(Fault::Pixels)),
        (icon(&[(2, dib(32, 1, &[0; 16]))]), Unread::Fault(Fault::Pixels)),
        (icon(&[(2, dib(2, 0, &[0; 16]))]), Unread::Fault(Fault::Header)),
        (icon(&[(2, dib(24, 0, &[0; 16]))]), Unread::Unmeasured),
        (icon(&[(2, dib(32, 3, &[0; 16]))]), Unread::Unmeasured),
        (icon(&[(3, good.clone())]), Unread::Unmeasured),
    ];
    for (file, expected) in cases {
        assert_eq!(read(&file), Err(expected), "{file:?}");
    }
    assert_eq!(read(&icon(&[(2, vec![0x99; 40]), (2, good)])).unwrap().len(), 1);
}

#[test]
fn smaller_png_frames_cannot_be_copied() {
    let frame = |width, height, source| {
        let size = crate::Size { width, height };
        let picture = Picture { size, format: Format::Bgra32, resolution: [96.0; 2], palette: None, pixels: Ok(Rows::new(Vec::new())), reads: Reads::Once };
        (picture, Shape { size, source })
    };
    let copied = |frames| crowded(frames).map(|pictures| pictures.iter().map(|picture| picture.pixels.is_ok()).collect::<Vec<_>>());
    let dib = Source::Dib(32);
    assert_eq!(copied(vec![frame(8, 8, dib), frame(4, 4, Source::Png), frame(4, 4, dib)]), Ok(vec![true, false, true]));
    assert_eq!(copied(vec![frame(4, 4, Source::Png), frame(8, 8, Source::Png), frame(4, 4, Source::Png)]), Ok(vec![true, true, true]));
    assert_eq!(copied(vec![frame(8, 8, dib), frame(8, 4, Source::Png)]), Err(Unread::Unmeasured));
}
