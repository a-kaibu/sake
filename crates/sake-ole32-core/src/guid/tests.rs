//! GUID の文字列の読み書きを、書式の仕様をそのまま書いた素朴な模型と突き合わせる。

use proptest::prelude::*;

use super::{BRACED_LEN, Braced, Clsid, PLAIN_LEN, Width, braced, plain_block, plain_id, plain_text, text_bytes, text_of};

/// メモリの並びの GUID の、部品ごとの値。
fn parts(id: &Clsid) -> (u32, u16, u16, [u8; 8]) {
    let [a0, a1, a2, a3, b0, b1, c0, c1, rest @ ..] = *id;
    (u32::from_le_bytes([a0, a1, a2, a3]), u16::from_le_bytes([b0, b1]), u16::from_le_bytes([c0, c1]), rest)
}

/// 模型の書き方 (`{8-4-4-4-12}` の大文字)。
fn model_text(id: &Clsid) -> String {
    let (first, second, third, [d0, d1, d2, d3, d4, d5, d6, d7]) = parts(id);
    format!("{{{first:08X}-{second:04X}-{third:04X}-{d0:02X}{d1:02X}-{d2:02X}{d3:02X}{d4:02X}{d5:02X}{d6:02X}{d7:02X}}}")
}

/// 単位が十六進の桁なら値。
fn hex(unit: Option<&u16>) -> Option<u32> {
    unit.and_then(|unit| char::from_u32(u32::from(*unit))).filter(char::is_ascii_hexdigit).and_then(|c| c.to_digit(16))
}

/// 模型の読み方: 部品を順に読み、揃わなかった部品の手前までを書く。
fn model_braced(text: &[u16]) -> Braced {
    let mut id = [0u8; 16];
    let dash = |at: usize| text.get(at) == Some(&u16::from(b'-'));
    let value = |start: usize, len: usize| {
        (start..start.wrapping_add(len)).try_fold(0u32, |value, at| hex(text.get(at)).map(|digit| value.wrapping_mul(16).wrapping_add(digit)))
    };
    let first = (1..9).map_while(|at| hex(text.get(at))).collect::<Vec<_>>();
    let data1 = first.iter().fold(0u32, |value, digit| value.wrapping_mul(16).wrapping_add(*digit));
    for (slot, byte) in id.iter_mut().zip(data1.to_le_bytes()) {
        *slot = byte;
    }
    if first.len() != 8 || !dash(9) {
        return Braced { id, written: 4, whole: false };
    }
    // (始まり, 桁, 後の `-`, バイトの位置)
    for (start, len, dashed, at) in
        [(10, 4, true, 4), (15, 4, true, 6), (20, 2, false, 8), (22, 2, true, 9), (25, 2, false, 10), (27, 2, false, 11), (29, 2, false, 12), (31, 2, false, 13), (33, 2, false, 14), (35, 2, false, 15)]
    {
        let Some(read) = value(start, len).filter(|_| !dashed || dash(start.wrapping_add(len))) else {
            return Braced { id, written: at, whole: false };
        };
        for (slot, byte) in id.iter_mut().skip(at).take(len / 2).zip(read.to_le_bytes()) {
            *slot = byte;
        }
    }
    Braced { id, written: 16, whole: text.len() == 38 && text.get(37) == Some(&u16::from(b'}')) }
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 正しい文字列の何文字かを崩して、長さも変えた列。
fn damaged() -> impl Strategy<Value = Vec<u16>> {
    let unit = prop_oneof![Just(u16::from(b'-')), Just(u16::from(b'}')), Just(u16::from(b'{')), Just(u16::from(b'g')), Just(u16::from(b'a')), Just(u16::from(b'7')), Just(0x0130), any::<u16>()];
    (any::<Clsid>(), proptest::collection::vec((0..BRACED_LEN, unit), 0..4), prop_oneof![Just(BRACED_LEN), 0..BRACED_LEN + 3]).prop_map(|(id, damage, len)| {
        let mut text = units(&model_text(&id));
        for (at, unit) in damage {
            if let Some(slot) = text.get_mut(at) {
                *slot = unit;
            }
        }
        text.resize(len, u16::from(b'0'));
        text
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書き方は模型と同じで、波括弧の有無のどちらからも元に戻る (大文字と小文字は区別しない)。
    #[test]
    fn text_reads_back(id in any::<Clsid>()) {
        let text = text_of(&id);
        let model = units(&model_text(&id));
        prop_assert_eq!(text.strip_suffix(&[0]), Some(model.as_slice()));
        prop_assert_eq!(braced(&model), Braced { id, written: 16, whole: true });
        let lower = model_text(&id).to_ascii_lowercase();
        let inner = lower.trim_start_matches('{').trim_end_matches('}');
        let plain = plain_text(&id);
        prop_assert_eq!(plain.strip_suffix(&[0]), Some(inner.as_bytes()));
        prop_assert_eq!(plain_id(&units(inner)), Some(id));
        prop_assert_eq!(plain_id(&units(&inner.to_ascii_uppercase())), Some(id));
    }

    /// 崩れた文字列の書く分と正しさは模型と同じ。
    #[test]
    fn damaged_text_reads_like_the_model(text in damaged()) {
        prop_assert_eq!(braced(&text), model_braced(&text));
        let inner = text.get(1..text.len().saturating_sub(1)).unwrap_or(&[]);
        let mut wrapped = vec![u16::from(b'{')];
        wrapped.extend_from_slice(inner);
        wrapped.push(u16::from(b'}'));
        let model = model_braced(&wrapped);
        prop_assert_eq!(plain_id(inner), (inner.len() == PLAIN_LEN && model.whole).then_some(model.id));
    }
}

proptest! {
    /// ゲストへ書くバイトは、文字列の単位を下位から並べたもの。
    #[test]
    fn the_bytes_are_the_text_in_little_endian(id in any::<Clsid>()) {
        let bytes = text_bytes(&id);
        let text = text_of(&id);
        prop_assert_eq!(bytes.len(), text.len().saturating_mul(2));
        for (pair, unit) in bytes.as_chunks::<2>().0.iter().zip(text) {
            prop_assert_eq!(*pair, unit.to_le_bytes());
        }
    }

    /// A のブロックは文字列そのもので、W のブロックは各バイトに 0 を続けたもの。
    #[test]
    fn a_wide_block_interleaves_zeros(id in any::<Clsid>()) {
        let narrow = plain_block(&id, Width::Narrow);
        prop_assert_eq!(&narrow, &plain_text(&id).to_vec());
        let wide = plain_block(&id, Width::Wide);
        let pairs: Vec<u8> = narrow.iter().flat_map(|unit| [*unit, 0]).collect();
        prop_assert_eq!(wide, pairs);
    }
}
