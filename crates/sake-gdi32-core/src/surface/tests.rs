//! 画素の規則の性質試験: 行の帯の位置は単純な模型 (向き・行の幅) と同じ、色の変換は表せる色で往復する、最も近い色は全ての色より
//! 遠くない、三項の ROP は名前のある ROP の式と同じ。

use proptest::prelude::*;
use sake_geom::{Point, Size};

use super::{Depth, Layout, Operands, Quad, Rgb, from_raw, rop3, to_raw, uses_pattern, uses_source};
use crate::halftone::Channels;

/// kikizake GDI.ROP3.TRUTH / NOSRC。全 256 番号で 8 通りの入力を各ビットに並べる。
#[test]
fn exhaustive_rop3_truth_table() {
    for code in 0u8..=255 {
        let truth = u32::from_le_bytes([code; 4]);
        assert_eq!(rop3(code, Operands { pattern: 0xf0f0_f0f0, source: 0xcccc_cccc, destination: 0xaaaa_aaaa }), truth);
        let changes = |bit| (0..8).any(|i| (truth >> i) & 1u32 != (truth >> (i ^ bit)) & 1u32);
        assert_eq!(uses_source(code), changes(2));
        assert_eq!(uses_pattern(code), changes(4));
    }
}

/// 1bpp/4bpp の DIB は、バイトの上位ビットから画素を詰め、隣の画素と行の詰め物を変えない。
#[test]
fn indexed_pixels_start_at_the_high_bits_of_each_byte() {
    for (bits, width, positions, values, packed) in [
        (1, 9, [0, 7, 8], [1, 1, 1], [0x81, 0x80]),
        (4, 3, [0, 1, 2], [0xA, 0xB, 0xC], [0xAB, 0xC0]),
    ] {
        let depth = Depth::from_bits(bits).unwrap();
        let layout = Layout::new(Size { width, height: -1 }, depth).unwrap();
        assert_eq!(layout.stride(), 4);
        let row = layout.band(0..1).unwrap();
        let mut bytes = [0, 0, 0x55, 0x55];
        for (x, value) in positions.into_iter().zip(values) {
            row.put(&mut bytes, Point { x, y: 0 }, value).unwrap();
        }
        let [first, next] = packed;
        assert_eq!(bytes, [first, next, 0x55, 0x55]);
        for (x, value) in positions.into_iter().zip(values) {
            assert_eq!(row.get(&bytes, Point { x, y: 0 }), Some(value));
        }
    }
}

fn depth() -> impl Strategy<Value = Depth> {
    prop_oneof![Just(Depth::Indexed8), Just(Depth::Rgb555), Just(Depth::Rgb24), Just(Depth::Rgb32)]
}

pub(crate) fn rgb() -> impl Strategy<Value = Rgb> {
    any::<[u8; 3]>().prop_map(|[red, green, blue]| Rgb { red, green, blue })
}

fn palette() -> impl Strategy<Value = Vec<Quad>> {
    prop::collection::vec(any::<[u8; 4]>().prop_map(Quad::from_bytes), 1..20)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

    /// 帯の中の画素 (x, y) は、DIB の先頭から (行 × 行の幅 + x × 画素のバイト数) にある。
    /// 行は上から下なら y、下から上なら 高さ - 1 - y。書いた値は同じ位置から読める。
    #[test]
    fn bands_follow_the_row_order(width in 1i32..20, rows in 1i32..12, top_down: bool, depth in depth(), cut in any::<(u8, u8)>(), x in 0u32..20, raw: u32) {
        let height = if top_down { rows.wrapping_neg() } else { rows };
        let layout = Layout::new(Size { width, height }, depth).unwrap();
        let bpp = u32::try_from(depth.bytes()).unwrap();
        prop_assert_eq!(layout.stride() % 4, 0);
        prop_assert!(layout.stride() >= layout.width().wrapping_mul(bpp));
        prop_assert!(layout.stride() < layout.width().wrapping_mul(bpp).wrapping_add(4));
        let rows = layout.height();
        let top = u32::from(cut.0).checked_rem(rows).unwrap();
        let bottom = top.wrapping_add(1).wrapping_add(u32::from(cut.1).checked_rem(rows.wrapping_sub(top)).unwrap());
        let band = layout.band(top..bottom).unwrap();
        let mut bytes = vec![0u8; usize::try_from(band.len).unwrap()];
        let x = x.checked_rem(layout.width()).unwrap();
        for y in top..bottom {
            let row = if top_down { y } else { rows.wrapping_sub(1).wrapping_sub(y) };
            let absolute = row.wrapping_mul(layout.stride()).wrapping_add(x.wrapping_mul(bpp));
            let inside = usize::try_from(absolute.wrapping_sub(band.offset)).unwrap();
            band.put(&mut bytes, Point { x, y }, raw).unwrap();
            let mask = if bpp == 4 { u32::MAX } else { (1u32 << bpp.wrapping_mul(8)).wrapping_sub(1) };
            prop_assert_eq!(band.get(&bytes, Point { x, y }), Some(raw & mask));
            let mut word = [0u8; 4];
            word[..depth.bytes()].copy_from_slice(&bytes[inside..inside.wrapping_add(depth.bytes())]);
            prop_assert_eq!(u32::from_le_bytes(word), raw & mask);
        }
        let under = band.get(&bytes, Point { x, y: bottom });
        prop_assert!(under.is_none());
        let beside = band.get(&bytes, Point { x: layout.width(), y: top });
        prop_assert!(beside.is_none());
        prop_assert!(layout.band(top..rows.wrapping_add(1)).is_none());
    }

    /// 行の読み書きは、画素ごとの読み書きと同じ値・同じバイト。帯の外の列と行、空の列、足りないバイト列は拒む。
    #[test]
    fn rows_are_their_pixels(width in 1i32..40, rows in 1i32..8, top_down: bool, depth in prop::sample::select(vec![Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565, Depth::Rgb24, Depth::Rgb32]), y: u8, cut in any::<(u8, u8)>(), one_row: bool, fill in prop::collection::vec(any::<u8>(), 1280), raws in prop::collection::vec(any::<u32>(), 40)) {
        let layout = Layout::new(Size { width, height: if top_down { rows.wrapping_neg() } else { rows } }, depth).unwrap();
        let y = u32::from(y).checked_rem(layout.height()).unwrap();
        let left = u32::from(cut.0).checked_rem(layout.width()).unwrap();
        let right = left.wrapping_add(1).wrapping_add(u32::from(cut.1).checked_rem(layout.width().wrapping_sub(left)).unwrap());
        let band = if one_row { layout.span(y, left..right) } else { layout.band(0..layout.height()) }.unwrap();
        let mut bytes = fill[..usize::try_from(band.len).unwrap()].to_vec();
        let mut row = vec![7; 3];
        band.read_row(&bytes, y, left..right, &mut row).unwrap();
        prop_assert_eq!(&row, &(left..right).map(|x| band.get(&bytes, Point { x, y }).unwrap()).collect::<Vec<_>>());
        let raws = &raws[..row.len()];
        let mut each = bytes.clone();
        for (x, raw) in (left..right).zip(raws) {
            band.put(&mut each, Point { x, y }, *raw).unwrap();
        }
        band.write_row(&mut bytes, Point { x: left, y }, raws).unwrap();
        prop_assert_eq!(&bytes, &each);
        prop_assert!(band.read_row(&bytes, y, left..left, &mut row).is_none());
        let empty = band.write_row(&mut bytes, Point { x: left, y }, &[]);
        prop_assert!(empty.is_none());
        prop_assert!(band.read_row(&bytes, layout.height(), left..right, &mut row).is_none());
        prop_assert!(band.read_row(&bytes, y, left..layout.width().wrapping_add(9), &mut row).is_none());
        let below = band.write_row(&mut bytes, Point { x: left, y: layout.height() }, raws);
        prop_assert!(below.is_none());
        prop_assert!(band.read_row(&[], y, left..right, &mut row).is_none());
        prop_assert_eq!(bytes, each);
    }

    /// 一行の列 `left..right` の帯は、その列の画素のバイトだけを持ち (行の他の画素を含まない)、
    /// 行の全体の帯と同じ位置の同じ値を読み書きする。列の外の画素は帯の外。
    #[test]
    fn a_span_holds_only_its_columns(width in 1i32..20, rows in 1i32..12, top_down: bool, depth in depth(), y: u8, cut in any::<(u8, u8)>(), row_bytes in prop::collection::vec(any::<u8>(), 80)) {
        let height = if top_down { rows.wrapping_neg() } else { rows };
        let layout = Layout::new(Size { width, height }, depth).unwrap();
        let bpp = u32::try_from(depth.bytes()).unwrap();
        let y = u32::from(y).checked_rem(layout.height()).unwrap();
        let left = u32::from(cut.0).checked_rem(layout.width()).unwrap();
        let right = left.wrapping_add(1).wrapping_add(u32::from(cut.1).checked_rem(layout.width().wrapping_sub(left)).unwrap());
        let row = layout.band(y..y.wrapping_add(1)).unwrap();
        let span = layout.span(y, left..right).unwrap();
        prop_assert_eq!(span.len, right.wrapping_sub(left).wrapping_mul(bpp));
        prop_assert_eq!(span.offset, row.offset.wrapping_add(left.wrapping_mul(bpp)));
        let whole = &row_bytes[..usize::try_from(row.len).unwrap()];
        let start = usize::try_from(left.wrapping_mul(bpp)).unwrap();
        let part = &whole[start..start.wrapping_add(usize::try_from(span.len).unwrap())];
        for x in 0..layout.width() {
            let inside = (left..right).contains(&x);
            prop_assert_eq!(span.get(part, Point { x, y }), if inside { row.get(whole, Point { x, y }) } else { None }, "x {}", x);
        }
        prop_assert!(layout.span(y, left..left).is_none());
        prop_assert!(layout.span(y, left..layout.width().wrapping_add(1)).is_none());
    }

    /// 表せる色は往復で変わらず、どの色も一度丸めた後は変わらない。
    #[test]
    fn colors_round_trip(color in rgb(), depth in depth(), palette in palette()) {
        let raw = to_raw(color, depth, &palette).unwrap();
        let back = from_raw(raw, depth, &palette).unwrap();
        prop_assert_eq!(to_raw(back, depth, &palette), Some(raw));
        if matches!(depth, Depth::Rgb24 | Depth::Rgb32) {
            prop_assert_eq!(back, color);
        }
    }

    /// 最も近い色は、色表のどの色よりも遠くない (同じ距離なら小さい番号)。
    #[test]
    fn the_nearest_color_is_nearest(color in rgb(), palette in palette()) {
        let distance = |quad: &Quad| {
            let d = |a: u8, b: u8| i64::from(a.abs_diff(b)).wrapping_mul(i64::from(a.abs_diff(b)));
            d(color.red, quad.red).wrapping_add(d(color.green, quad.green)).wrapping_add(d(color.blue, quad.blue))
        };
        let index = usize::try_from(color.nearest(&palette).unwrap()).unwrap();
        for (other, quad) in palette.iter().enumerate() {
            prop_assert!(distance(&palette[index]) < distance(quad) || (distance(&palette[index]) == distance(quad) && index <= other));
        }
    }

    /// 名前のある ROP は、その式と同じ。番号が転送元・ブラシを使うかは、その値を変えて結果が
    /// 変わるかと同じ (ビットごとの演算なので、全て 0 と全て 1 で全ての場合を尽くす)。
    #[test]
    fn rop3_matches_the_named_operations(p: u32, s: u32, d: u32, code: u8) {
        let named: [(u8, u32); 11] = [
            (0xCC, s), (0xEE, s | d), (0x88, s & d), (0x66, s ^ d), (0x33, !s), (0xF0, p),
            (0x5A, p ^ d), (0x55, !d), (0x00, 0), (0xFF, u32::MAX), (0xE2, d ^ (s & (p ^ d))),
        ];
        for (name, value) in named {
            prop_assert_eq!(rop3(name, Operands { pattern: p, source: s, destination: d }), value);
        }
        let all = [0u32, u32::MAX];
        prop_assert_eq!(uses_source(code), all.iter().any(|&a| all.iter().any(|&b| rop3(code, Operands { pattern: a, source: 0, destination: b }) != rop3(code, Operands { pattern: a, source: u32::MAX, destination: b }))));
        prop_assert_eq!(uses_pattern(code), all.iter().any(|&a| all.iter().any(|&b| rop3(code, Operands { pattern: 0, source: a, destination: b }) != rop3(code, Operands { pattern: u32::MAX, source: a, destination: b }))));
    }

    /// BI_RGB の 1・4・8・16・24・32bpp を毎回確かめる。1・4bpp は画素をバイトに詰め、
    /// 16bpp の 5-6-5 はビット数だけでなく BI_BITFIELDS のマスクを必要とする。
    /// 色表の 4 バイトは並びのまま戻り、生の色の幅の外のビットは見ない。
    #[test]
    fn depths_name_their_bits(bits: u16, quad: [u8; 4], raw: u32, high: u32) {
        // Win32 GDI: Bitmap Header Types / BITMAPINFOHEADER (dd183376).
        let formats = [
            (1, Depth::Indexed1, 0, true), (4, Depth::Indexed4, 0, true),
            (8, Depth::Indexed8, 1, false), (16, Depth::Rgb555, 2, false),
            (24, Depth::Rgb24, 3, false), (32, Depth::Rgb32, 4, false),
        ];
        let expected = formats.iter().find_map(|&(count, depth, _, _)| (count == bits).then_some(depth));
        prop_assert_eq!(Depth::from_bits(bits), expected);
        for (bits, depth, bytes, packed) in formats {
            prop_assert_eq!(Depth::from_bits(bits), Some(depth));
            prop_assert_eq!((depth.bits(), depth.bytes(), depth.packed()), (bits, bytes, packed));
        }
        prop_assert_eq!((Depth::Rgb565.bits(), Depth::Rgb565.bytes(), Depth::Rgb565.packed()), (16, 2, false));
        prop_assert_eq!(Quad::from_bytes(quad).bytes(), quad);
        prop_assert_eq!(from_raw(raw, Depth::Rgb32, &[]), from_raw((raw & 0x00FF_FFFF) | (high << 24), Depth::Rgb32, &[]));
        prop_assert_eq!(from_raw(raw & 0x7FFF, Depth::Rgb555, &[]), from_raw((raw & 0x7FFF) | 0x8000, Depth::Rgb555, &[]));
    }
    /// BITMAPINFOHEADER の大きさ: 幅は正、高さは 0 でなく (負なら上から下)、全体が 32 ビットに収まる。
    #[test]
    fn layouts_refuse_what_they_cannot_hold(width in -4i32..40, height in -40i32..40, depth in depth()) {
        match Layout::new(Size { width, height }, depth) {
            Some(layout) => {
                prop_assert!(width > 0 && height != 0);
                prop_assert_eq!((layout.width(), layout.height(), layout.depth()), (width.unsigned_abs(), height.unsigned_abs(), depth));
                prop_assert_eq!(layout.bytes(), layout.stride().wrapping_mul(layout.height()));
                let bounds = layout.bounds();
                prop_assert_eq!((bounds.left, bounds.top, bounds.right, bounds.bottom), (0, 0, i64::from(width), i64::from(height.unsigned_abs())));
                let first = layout.band(0..1).unwrap();
                prop_assert_eq!(first.offset, if height < 0 { 0 } else { layout.stride().wrapping_mul(layout.height().wrapping_sub(1)) });
            }
            None => prop_assert!(width <= 0 || height == 0),
        }
        let huge = Layout::new(Size { width: i32::MAX, height: i32::MAX }, depth);
        prop_assert!(huge.is_none());
    }

    /// 色マスクは色表の番号の形式に無く、ある形式は白を幅いっぱいの画素にする。網かけの桁は 16 ビットの二つの形式だけが粗い。
    #[test]
    fn masks_and_channels_follow_the_depth(depth in prop::sample::select(vec![Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565, Depth::Rgb24, Depth::Rgb32])) {
        let indexed = matches!(depth, Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8);
        prop_assert_eq!(depth.masks().is_none(), indexed);
        let white = Rgb { red: 0xFF, green: 0xFF, blue: 0xFF };
        if let Some(masks) = depth.masks() {
            let all = match depth {
                Depth::Rgb555 => 0x7FFF,
                Depth::Rgb565 => 0xFFFF,
                Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb24 | Depth::Rgb32 => 0x00FF_FFFF,
            };
            prop_assert_eq!(masks.pack(white.into()), all);
        }
        let expected = match depth {
            Depth::Rgb555 => Channels::Rgb555,
            Depth::Rgb565 => Channels::Rgb565,
            Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 | Depth::Rgb24 | Depth::Rgb32 => Channels::Full,
        };
        prop_assert_eq!(depth.channels(), expected);
    }

    /// 借りた並びは上から下で、行の幅は渡したまま。全体が 32 ビットに収まらなければ作らない。
    #[test]
    fn borrowed_layouts_keep_the_given_stride(width: u32, height: u32, stride: u32, depth in depth()) {
        let size = Size { width, height };
        match Layout::borrowed(size, depth, stride) {
            Some(layout) => {
                prop_assert_eq!((layout.width(), layout.height(), layout.stride(), layout.top_down()), (width, height, stride, true));
                prop_assert_eq!(u64::from(layout.bytes()), u64::from(stride).wrapping_mul(u64::from(height)));
            }
            None => prop_assert!(u64::from(stride).wrapping_mul(u64::from(height)) > u64::from(u32::MAX)),
        }
    }
}

proptest! {
    /// 帯の先頭の番地は、画素の先頭の番地に帯の位置を足したもの。
    #[test]
    fn a_band_starts_at_its_offset(bits: u32, rows in 1i32..12, y in 0u32..12) {
        let layout = Layout::new(Size { width: 8, height: rows }, Depth::Rgb32).unwrap();
        if let Some(band) = layout.span(y, 0..8) {
            let wide = u64::from(bits).wrapping_add(u64::from(band.offset));
            prop_assert_eq!(band.address(bits), u32::try_from(wide).ok());
            let range = band.range().unwrap();
            prop_assert_eq!((range.start, range.len()), (usize::try_from(band.offset).unwrap(), usize::try_from(band.len).unwrap()));
        }
    }
}
