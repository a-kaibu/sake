use proptest::prelude::*;

use super::*;

/// 書く字。`bits` は列ごとの、上の行から並ぶ灯り。
#[derive(Clone, Debug)]
struct Glyph {
    width: u16,
    bits: Vec<bool>,
}

/// 書く資源。
#[derive(Clone, Debug)]
struct Written {
    height: u16,
    first: u8,
    glyphs: Vec<Glyph>,
    face: Vec<u8>,
    words: [u16; 8],
    weight: u16,
    bytes: [u8; 4],
    charset: u8,
}

/// 灯りの数が幅 × 高さの字。
fn glyph(height: u16) -> impl Strategy<Value = Glyph> {
    (0u16..20).prop_flat_map(move |width| proptest::collection::vec(any::<bool>(), usize::from(width.saturating_mul(height))).prop_map(move |bits| Glyph { width, bits }))
}

/// 任意の書く資源。
fn written() -> impl Strategy<Value = Written> {
    (1u16..12).prop_flat_map(|height| {
        (0u8..200, proptest::collection::vec(glyph(height), 1..5), proptest::collection::vec(1u8..=255, 0..8), proptest::array::uniform8(0u16..=300), any::<[u8; 4]>(), any::<u8>(), 0u16..1000)
            .prop_map(move |(first, glyphs, face, words, bytes, charset, weight)| Written { height, first, glyphs, face, words, weight, bytes, charset })
    })
}

/// `out` の位置 `at` から `bytes` を書く。
fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    for (place, byte) in out.iter_mut().skip(at).zip(bytes) {
        *place = *byte;
    }
}

/// `source` の字の像のバイト: 8 画素の列ごとに、上の行から。
fn image(glyph: &Glyph, height: u16) -> Vec<u8> {
    let width = usize::from(glyph.width);
    (0..width.div_ceil(8))
        .flat_map(|strip| (0..usize::from(height)).map(move |line| (strip, line)))
        .map(|(strip, line)| {
            (0..8usize).fold(0u8, |byte, bit| {
                let column = strip.saturating_mul(8).saturating_add(bit);
                let lit = column < width && glyph.bits.get(line.saturating_mul(width).saturating_add(column)).is_some_and(|on| *on);
                if lit { byte | 0x80u8 >> bit } else { byte }
            })
        })
        .collect()
}

/// 形に従って並べた資源。
fn resource(source: &Written) -> Vec<u8> {
    let table = 118usize.saturating_add(source.glyphs.len().saturating_mul(4));
    let name = table;
    let mut images = name.saturating_add(source.face.len()).saturating_add(1);
    let mut out = vec![0u8; images];
    put(&mut out, 0, &0x200u16.to_le_bytes());
    for (at, value) in [68, 70, 72, 74, 76, 78, 91, 93].into_iter().zip(source.words) {
        put(&mut out, at, &value.to_le_bytes());
    }
    put(&mut out, 83, &source.weight.to_le_bytes());
    put(&mut out, 80, &source.bytes[..3]);
    put(&mut out, 85, &[source.charset]);
    put(&mut out, 88, &source.height.to_le_bytes());
    put(&mut out, 90, &source.bytes[3..]);
    let count = u8::try_from(source.glyphs.len()).unwrap_or(1);
    put(&mut out, 95, &[source.first, source.first.saturating_add(count.saturating_sub(1)), 0, count.saturating_sub(1)]);
    put(&mut out, 105, &u32::try_from(name).unwrap_or(0).to_le_bytes());
    put(&mut out, name, &source.face);
    for (row, glyph) in source.glyphs.iter().enumerate() {
        let entry = 118usize.saturating_add(row.saturating_mul(4));
        put(&mut out, entry, &glyph.width.to_le_bytes());
        put(&mut out, entry.saturating_add(2), &u16::try_from(images).unwrap_or(0).to_le_bytes());
        let bytes = image(glyph, source.height);
        images = images.saturating_add(bytes.len());
        out.extend(bytes);
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_resource_reads_back_what_was_written(source in written()) {
        let bytes = resource(&source);
        let got = parse(&bytes);
        let [_, vertical, horizontal, ascent, internal, external, average, maximum] = source.words.map(i64::from);
        let height = i64::from(source.height);
        let count = u8::try_from(source.glyphs.len()).unwrap_or(1);
        let [italic, underline, struck, family] = source.bytes;
        let letters = source.glyphs.iter().map(|glyph| {
            let width = usize::from(glyph.width);
            let mut lit = Vec::new();
            for column in 0..width {
                for line in 0..usize::from(source.height) {
                    if glyph.bits.get(line.saturating_mul(width).saturating_add(column)).is_some_and(|on| *on) {
                        lit.push((i64::try_from(column).unwrap_or(0), i64::try_from(line).unwrap_or(0)));
                    }
                }
            }
            Letter { width: glyph.width, lit }
        }).collect();
        let last = source.first.saturating_add(count.saturating_sub(1));
        let expected = Fnt {
            face: source.face.clone(),
            longs: [height, ascent, height.saturating_sub(ascent), internal, external, average, maximum, i64::from(source.weight), 0, horizontal, vertical],
            tail: [source.first, last, source.first, last, italic, underline, struck, family, source.charset],
            letters,
        };
        prop_assert_eq!(got, Some(expected));
        // 切れた資源は読めないか、同じに読める。
        let whole = parse(&bytes);
        for len in 0..bytes.len() {
            let cut = parse(bytes.get(..len).unwrap_or_default());
            prop_assert!(cut.is_none() || cut == whole, "{len}");
        }
    }

    #[test]
    fn another_version_or_a_stroked_font_is_refused(source in written(), version in prop_oneof![Just(0x200u16), any::<u16>()], kind in any::<u16>()) {
        let mut bytes = resource(&source);
        put(&mut bytes, 0, &version.to_le_bytes());
        put(&mut bytes, 66, &kind.to_le_bytes());
        prop_assert_eq!(parse(&bytes).is_some(), version == 0x200 && kind & 1 == 0);
    }

    #[test]
    fn a_bitmap_starts_below_the_ascent(ascent in any::<i64>(), top in any::<i8>()) {
        prop_assert_eq!(top_row(ascent, Corner { left: 0, top }), i64::try_from(i128::from(ascent).saturating_sub(i128::from(top))).ok());
    }
}
