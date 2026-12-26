//! 詰めた DIB の性質。色・番号・画素を決めてから DIB を組み立て、読むと元に戻ることを見る。

use super::{Coding, Header, Layout, Pixels, Refused, decode, header_of, unused_bits};
use crate::surface::tests::rgb;
use proptest::prelude::*;
use sake_raster::color::Rgb;

/// 組み立てる DIB の形。
#[derive(Clone, Copy, Debug)]
struct Shape {
    core: bool,
    width: u32,
    height: u32,
    bits: u32,
    compression: u32,
}

/// 見出し・色表・画素を並べた DIB。`top_down` なら高さを負にする。
fn assemble(shape: Shape, top_down: bool, used: u32, palette: &[Rgb], bits: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if shape.core {
        out.extend(12u32.to_le_bytes());
        out.extend(u16::try_from(shape.width).unwrap().to_le_bytes());
        out.extend(u16::try_from(shape.height).unwrap().to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(u16::try_from(shape.bits).unwrap().to_le_bytes());
    } else {
        let height = i32::try_from(shape.height).unwrap();
        out.extend(40u32.to_le_bytes());
        out.extend(shape.width.to_le_bytes());
        out.extend(if top_down { height.saturating_neg() } else { height }.to_le_bytes());
        out.extend(1u16.to_le_bytes());
        out.extend(u16::try_from(shape.bits).unwrap().to_le_bytes());
        out.extend(shape.compression.to_le_bytes());
        out.extend(u32::try_from(bits.len()).unwrap().to_le_bytes());
        out.extend([0; 8]);
        out.extend(used.to_le_bytes());
        out.extend([0; 4]);
    }
    for color in palette {
        out.extend([color.blue, color.green, color.red]);
        if !shape.core {
            out.push(0);
        }
    }
    out.extend(bits);
    out
}

fn read(bytes: &[u8]) -> Option<(Layout, Pixels)> {
    let Header::Layout(layout) = header_of(bytes) else { return None };
    Some((layout, decode(&layout, bytes)?))
}

fn count(value: u32) -> usize {
    usize::try_from(value).unwrap()
}

/// 一行の値を、下の位から詰めて 4 バイトの境へ揃える。`bits` が 8 未満なら左の画素が上の位。
fn pack_row(values: &[u32], bits: u32) -> Vec<u8> {
    let mut out = Vec::new();
    if bits < 8 {
        let per = count(8u32.div_euclid(bits));
        for chunk in values.chunks(per) {
            let shifts = (0..8).rev().step_by(count(bits)).map(|top: u32| top.saturating_add(1).saturating_sub(bits));
            let byte = chunk.iter().zip(shifts).fold(0u32, |byte, (value, shift)| byte | value << shift);
            out.push(byte.to_le_bytes()[0]);
        }
    } else {
        for value in values {
            out.extend(&value.to_le_bytes()[..count(bits.div_euclid(8))]);
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}

/// 上の行から並ぶ値を、下の行から詰めた画素にする。
fn pack(values: &[u32], width: u32, bits: u32) -> Vec<u8> {
    values.chunks(count(width)).rev().flat_map(|row| pack_row(row, bits)).collect()
}

/// 色表のある形: 色表と、上の行からの番号。
fn indexed() -> impl Strategy<Value = (Shape, Vec<Rgb>, Vec<u32>)> {
    (any::<bool>(), 1u32..12, 1u32..8, prop_oneof![Just(1u32), Just(4), Just(8)]).prop_flat_map(|(core, width, height, bits)| {
        let shape = Shape { core, width, height, bits, compression: 0 };
        let colors = count(1u32 << bits);
        (Just(shape), proptest::collection::vec(rgb(), colors), proptest::collection::vec(0..1u32 << bits, count(width.saturating_mul(height))))
    })
}

/// 符号の一区切り。
#[derive(Clone, Debug)]
enum Code {
    Run(u8, u8),
    Absolute(Vec<u8>),
    EndLine,
    Jump(u8, u8),
}

fn code() -> impl Strategy<Value = Code> {
    prop_oneof![
        3 => (1u8..9, any::<u8>()).prop_map(|(count, value)| Code::Run(count, value)),
        2 => proptest::collection::vec(any::<u8>(), 3..9).prop_map(Code::Absolute),
        1 => Just(Code::EndLine),
        1 => (0u8..4, 0u8..3).prop_map(|(dx, dy)| Code::Jump(dx, dy)),
    ]
}

/// 区切りの列の符号と、それを一画素ずつ書いた下の行からの番号の並び。
fn encode(codes: &[Code], nibbles: bool, width: usize, height: usize) -> (Vec<u8>, Vec<Option<u8>>) {
    let (mut bytes, mut model) = (Vec::new(), vec![None; width.saturating_mul(height)]);
    let (mut x, mut y) = (0usize, 0usize);
    let pick = |byte: u8, k: usize| match (nibbles, k.rem_euclid(2)) {
        (false, _) => byte,
        (true, 0) => byte >> 4,
        (true, _) => byte & 0xF,
    };
    let mut put = |x: usize, y: usize, value: u8| {
        if x < width && y < height {
            model[y.saturating_mul(width).saturating_add(x)] = Some(value);
        }
    };
    for code in codes {
        match code {
            Code::Run(count, value) => {
                bytes.extend([*count, *value]);
                for k in 0..usize::from(*count) {
                    put(x, y, pick(*value, k));
                    x = x.saturating_add(1);
                }
            }
            Code::Absolute(values) => {
                // 4 ビットは一つのバイトに二つの値を上の位から詰める。
                let mut packed: Vec<u8> = if nibbles {
                    values.chunks(2).map(|pair| (pair[0] & 0xF) << 4 | pair.get(1).map_or(0, |low| low & 0xF)).collect()
                } else {
                    values.clone()
                };
                packed.resize(packed.len().next_multiple_of(2), 0);
                bytes.extend([0, u8::try_from(values.len()).unwrap()]);
                bytes.extend(packed);
                for value in values {
                    put(x, y, if nibbles { value & 0xF } else { *value });
                    x = x.saturating_add(1);
                }
            }
            Code::EndLine => {
                bytes.extend([0, 0]);
                x = 0;
                y = y.saturating_add(1);
            }
            Code::Jump(dx, dy) => {
                bytes.extend([0, 2, *dx, *dy]);
                x = x.saturating_add(usize::from(*dx));
                y = y.saturating_add(usize::from(*dy));
            }
        }
    }
    bytes.extend([0, 1]);
    (bytes, model)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 色表のある DIB は、番号の色に読める。色表のバイト数は項目の数 × 項目の大きさで、画素はその後から始まる。
    #[test]
    fn indexed_dibs_read_back_their_palette_colors((shape, palette, values) in indexed()) {
        let bytes = assemble(shape, false, 0, &palette, &pack(&values, shape.width, shape.bits));
        let (layout, pixels) = read(&bytes).unwrap();
        let header = if shape.core { 12 } else { 40 };
        let entry = if shape.core { 3 } else { 4 };
        prop_assert_eq!(layout.palette_bytes(), (1u32 << shape.bits).saturating_mul(entry));
        prop_assert_eq!(layout.bits_at, layout.palette_bytes().saturating_add(header));
        let expected: Vec<Rgb> = values.iter().map(|&at| palette[count(at)]).collect();
        prop_assert_eq!(pixels, Pixels { colors: expected, spare: None });
        prop_assert_eq!(unused_bits(&layout, &bytes), Some(vec![false; values.len()]));
    }

    /// 24 ビットと 32 ビットの BI_RGB は色がそのまま読め、32 ビットは上の 8 ビットも残る。途中で切れた画素は読まない。
    #[test]
    fn direct_dibs_read_back_their_colors(width in 1u32..12, height in 1u32..8, deep in any::<bool>(), values in proptest::collection::vec(any::<u32>(), 96), cut in 1usize..4) {
        let values = &values[..count(width.saturating_mul(height))];
        let bits = if deep { 32 } else { 24 };
        let shape = Shape { core: false, width, height, bits, compression: 0 };
        let bytes = assemble(shape, false, 0, &[], &pack(values, width, bits));
        let (layout, pixels) = read(&bytes).unwrap();
        let colors: Vec<Rgb> = values.iter().map(|value| { let [blue, green, red, _] = value.to_le_bytes(); Rgb { red, green, blue } }).collect();
        let spare = deep.then(|| values.iter().map(|value| value.to_le_bytes()[3]).collect::<Vec<u8>>());
        let unused = if deep { values.iter().map(|value| value >> 24 != 0).collect() } else { vec![false; values.len()] };
        prop_assert_eq!(&pixels, &Pixels { colors, spare });
        prop_assert_eq!(unused_bits(&layout, &bytes), Some(unused));
        let short = &bytes[..bytes.len().saturating_sub(cut)];
        prop_assert_eq!(decode(&layout, short), None);
        prop_assert_eq!(unused_bits(&layout, short), None);
    }

    /// 行の順を二度裏返すと元に戻り、一度なら行が逆に並ぶ。
    #[test]
    fn flipping_reverses_the_rows(width in 1usize..8, rows in proptest::collection::vec(any::<u8>(), 0..8)) {
        let colors: Vec<Rgb> = rows.iter().flat_map(|&row| vec![Rgb { red: row, green: 0, blue: 0 }; width]).collect();
        let spare: Vec<u8> = rows.iter().flat_map(|&row| vec![row; width]).collect();
        let pixels = Pixels { colors, spare: Some(spare) };
        let flipped = pixels.clone().flipped(width);
        let tops: Vec<u8> = rows.iter().rev().flat_map(|&row| vec![row; width]).collect();
        prop_assert_eq!(flipped.colors.iter().map(|color| color.red).collect::<Vec<_>>(), tops.clone());
        prop_assert_eq!(flipped.spare.clone(), Some(tops));
        prop_assert_eq!(flipped.flipped(width), pixels);
    }

    /// 連長符号の DIB は、一画素ずつ書いた並びと同じに読め、書かれない画素は黒。
    #[test]
    fn rle_dibs_read_like_the_pixel_by_pixel_model(width in 1u32..16, height in 1u32..6, nibbles in any::<bool>(), codes in proptest::collection::vec(code(), 0..12), palette in proptest::collection::vec(rgb(), 256)) {
        let (bits, compression) = if nibbles { (4, 2) } else { (8, 1) };
        let (stream, model) = encode(&codes, nibbles, count(width), count(height));
        let shape = Shape { core: false, width, height, bits, compression };
        let bytes = assemble(shape, false, 0, &palette[..1 << bits], &stream);
        let (layout, pixels) = read(&bytes).unwrap();
        prop_assert_eq!(layout.coding, if nibbles { Coding::Rle4 } else { Coding::Rle8 });
        let black = Rgb { red: 0, green: 0, blue: 0 };
        let expected: Vec<Rgb> = model.chunks(count(width)).rev().flatten().map(|index| index.map_or(black, |at| palette[usize::from(at)])).collect();
        prop_assert_eq!(pixels, Pixels { colors: expected, spare: None });
    }

    /// 高さが負なら `TopDown`、大きさや planes が違えば理由を返す。どんな並びでも止まらない。
    #[test]
    fn headers_name_why_they_are_refused(width in 1u32..100, height in 1u32..100, size in any::<u32>(), planes in 2u16.., noise in proptest::collection::vec(any::<u8>(), 0..64)) {
        let shape = Shape { core: false, width, height, bits: 24, compression: 0 };
        let good = assemble(shape, false, 0, &[], &[]);
        prop_assert!(matches!(header_of(&assemble(shape, true, 0, &[], &[])), Header::TopDown(_)));
        let mut other_size = good.clone();
        other_size[..4].copy_from_slice(&size.to_le_bytes());
        prop_assume!(size != 40 && size != 12);
        prop_assert_eq!(header_of(&other_size), Header::Unmeasured(Refused::HeaderSize));
        let mut other_planes = good.clone();
        other_planes[12..14].copy_from_slice(&planes.to_le_bytes());
        prop_assert_eq!(header_of(&other_planes), Header::Unmeasured(Refused::Planes));
        prop_assert_eq!(header_of(&good[..16]), Header::Unmeasured(Refused::HeaderShort));
        if let Header::Layout(layout) | Header::TopDown(layout) = header_of(&noise) {
            let _ = (decode(&layout, &noise), unused_bits(&layout, &noise));
        }
    }
}
