//! 日本語版 Windows (808、ACP 932) で測った FormatMessageA・FormatMessageW の答えとの照合。
//! 値は guest/formatmsg.c を 808 で動かした出力 (SHA-256 b7c0cf2d355733bac5822d086076b807928a029c07253e1c50fa5b37d878b48d) から写した。

use super::{Chosen, Ending, Found, Language, Laid, Measured, Placed, Uncut, Width, ended, find, language_of, Slot, lay_narrow, lay_wide, request_of, slot, speaks};
use crate::codepage::{CodePage, Encoded, cp932};
use proptest::prelude::*;

/// 番号、A 版の長さ (バイト)、W 版の文 (CRLF まで)。
const MEASURED: [(u32, u32, &[u16]); 17] = [
    (0, 0x20, &[0x3053, 0x306e, 0x64cd, 0x4f5c, 0x3092, 0x6b63, 0x3057, 0x304f, 0x7d42, 0x4e86, 0x3057, 0x307e, 0x3057, 0x305f, 0x3002, 0x000d, 0x000a]),
    (2, 0x26, &[0x6307, 0x5b9a, 0x3055, 0x308c, 0x305f, 0x30d5, 0x30a1, 0x30a4, 0x30eb, 0x304c, 0x898b, 0x3064, 0x304b, 0x308a, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (3, 0x22, &[0x6307, 0x5b9a, 0x3055, 0x308c, 0x305f, 0x30d1, 0x30b9, 0x304c, 0x898b, 0x3064, 0x304b, 0x308a, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (4, 0x22, &[0x30d5, 0x30a1, 0x30a4, 0x30eb, 0x3092, 0x958b, 0x304f, 0x3053, 0x3068, 0x304c, 0x3067, 0x304d, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (5, 0x1c, &[0x30a2, 0x30af, 0x30bb, 0x30b9, 0x304c, 0x62d2, 0x5426, 0x3055, 0x308c, 0x307e, 0x3057, 0x305f, 0x3002, 0x000d, 0x000a]),
    (6, 0x16, &[0x30cf, 0x30f3, 0x30c9, 0x30eb, 0x304c, 0x7121, 0x52b9, 0x3067, 0x3059, 0x3002, 0x000d, 0x000a]),
    (8, 0x39, &[0x3053, 0x306e, 0x30b3, 0x30de, 0x30f3, 0x30c9, 0x3092, 0x51e6, 0x7406, 0x3059, 0x308b, 0x306b, 0x306f, 0x30e1, 0x30e2, 0x30ea, 0x0020, 0x30ea, 0x30bd, 0x30fc, 0x30b9, 0x304c, 0x8db3, 0x308a, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (32, 0x44, &[0x30d7, 0x30ed, 0x30bb, 0x30b9, 0x306f, 0x30d5, 0x30a1, 0x30a4, 0x30eb, 0x306b, 0x30a2, 0x30af, 0x30bb, 0x30b9, 0x3067, 0x304d, 0x307e, 0x305b, 0x3093, 0x3002, 0x5225, 0x306e, 0x30d7, 0x30ed, 0x30bb, 0x30b9, 0x304c, 0x4f7f, 0x7528, 0x4e2d, 0x3067, 0x3059, 0x3002, 0x000d, 0x000a]),
    (80, 0x16, &[0x30d5, 0x30a1, 0x30a4, 0x30eb, 0x304c, 0x3042, 0x308a, 0x307e, 0x3059, 0x3002, 0x000d, 0x000a]),
    (87, 0x20, &[0x30d1, 0x30e9, 0x30e1, 0x30fc, 0x30bf, 0x30fc, 0x304c, 0x9593, 0x9055, 0x3063, 0x3066, 0x3044, 0x307e, 0x3059, 0x3002, 0x000d, 0x000a]),
    (112, 0x28, &[0x30c7, 0x30a3, 0x30b9, 0x30af, 0x306b, 0x5341, 0x5206, 0x306a, 0x7a7a, 0x304d, 0x9818, 0x57df, 0x304c, 0x3042, 0x308a, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (122, 0x35, &[0x30b7, 0x30b9, 0x30c6, 0x30e0, 0x0020, 0x30b3, 0x30fc, 0x30eb, 0x306b, 0x6e21, 0x3055, 0x308c, 0x308b, 0x30c7, 0x30fc, 0x30bf, 0x9818, 0x57df, 0x304c, 0x5c0f, 0x3055, 0x3059, 0x304e, 0x307e, 0x3059, 0x3002, 0x000d, 0x000a]),
    (126, 0x28, &[0x6307, 0x5b9a, 0x3055, 0x308c, 0x305f, 0x30e2, 0x30b8, 0x30e5, 0x30fc, 0x30eb, 0x304c, 0x898b, 0x3064, 0x304b, 0x308a, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (127, 0x2a, &[0x6307, 0x5b9a, 0x3055, 0x308c, 0x305f, 0x30d7, 0x30ed, 0x30b7, 0x30fc, 0x30b8, 0x30e3, 0x304c, 0x898b, 0x3064, 0x304b, 0x308a, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (183, 0x32, &[0x65e2, 0x306b, 0x5b58, 0x5728, 0x3059, 0x308b, 0x30d5, 0x30a1, 0x30a4, 0x30eb, 0x3092, 0x4f5c, 0x6210, 0x3059, 0x308b, 0x3053, 0x3068, 0x306f, 0x3067, 0x304d, 0x307e, 0x305b, 0x3093, 0x3002, 0x000d, 0x000a]),
    (998, 0x2d, &[0x30e1, 0x30e2, 0x30ea, 0x0020, 0x30ed, 0x30b1, 0x30fc, 0x30b7, 0x30e7, 0x30f3, 0x3078, 0x306e, 0x30a2, 0x30af, 0x30bb, 0x30b9, 0x304c, 0x7121, 0x52b9, 0x3067, 0x3059, 0x3002, 0x000d, 0x000a]),
    (1400, 0x21, &[0x30a6, 0x30a3, 0x30f3, 0x30c9, 0x30a6, 0x0020, 0x30cf, 0x30f3, 0x30c9, 0x30eb, 0x304c, 0x7121, 0x52b9, 0x3067, 0x3059, 0x3002, 0x000d, 0x000a]),
];

/// 808 の A 版の文 (CRLF まで) のうち、バイトまで写した三つ。
const NARROW: [(u32, &str); 3] = [
    (0, "82b182cc91808dec82f090b382b582ad8f4997b982b582dc82b582bd81420d0a"),
    (8, "82b182cc8352837d8393836882f08f88979d82b782e982c982cd83818382838a20838a835c815b835882aa91ab82e882dc82b982f181420d0a"),
    (1400, "8345834283938368834520836e83938368838b82aa96b38cf882c582b781420d0a"),
];

fn japanese(id: u32) -> Vec<u16> {
    match find(id, Language::Japanese) {
        Found::Text(text) => ended(text, Ending::Line),
        Found::Absent | Found::Unmeasured => Vec::new(),
    }
}

/// 932 のバイトにした文を置く。
fn in_932(text: &[u16], size: u32) -> Result<Laid, Uncut> {
    let mut bytes = Vec::new();
    for &unit in text {
        match cp932::encode(unit, false) {
            Encoded::One(byte) => bytes.push(byte),
            Encoded::Two(lead, trail) => bytes.extend([lead, trail]),
            Encoded::Default => panic!("932 に無い字 {unit:#x}"),
        }
    }
    let wide = u32::try_from(text.len()).map_err(|_| Uncut::TooLong)?;
    lay_narrow(bytes, Measured { len: wide, size })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        text.push_str(&format!("{byte:02x}"));
        text
    })
}

fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.chunks(2).map(|pair| u16::from_le_bytes([pair.first().copied().unwrap_or(0), pair.get(1).copied().unwrap_or(0)])).collect()
}

#[test]
fn the_japanese_texts_match_japanese_windows() {
    assert_eq!(language_of(0, CodePage::Japanese), Some(Chosen::Text(Language::Japanese)));
    assert_eq!(language_of(0x400, CodePage::Japanese), Some(Chosen::Text(Language::Japanese)));
    assert_eq!(language_of(0x411, CodePage::Japanese), Some(Chosen::Text(Language::Japanese)));
    assert_eq!(language_of(0x409, CodePage::Japanese), Some(Chosen::Text(Language::English)));
    assert!(request_of(0x3200).is_some() && request_of(0x1200).is_some() && request_of(0x3300).is_some());
    for (id, narrow, wide) in MEASURED {
        let text = japanese(id);
        let Ok(n) = u32::try_from(wide.len()) else { panic!("{id}") };
        let Ok(all) = lay_wide(&text, 512) else { panic!("{id}") };
        assert_eq!((units(&all.bytes).as_slice(), all.len, all.placed), (wide, n, Placed::All), "w {id}");
        // 長さちょうど・長さ - 1・8 単位: 大きさ - 1 単位まで。
        for size in [n, n - 1, 8] {
            let Ok(Laid { bytes, placed, .. }) = lay_wide(&text, size) else { panic!("{id}") };
            assert_eq!((units(&bytes).as_slice(), placed), (usize::try_from(size - 1).ok().and_then(|kept| wide.get(..kept)).unwrap_or_default(), Placed::Cut(size - 1)), "w {id} {size}");
        }
        let Ok(all) = in_932(&text, 512) else { panic!("{id}") };
        assert_eq!((all.len, all.placed), (narrow, Placed::All), "a {id}");
        // 長さちょうど・長さ - 1: 大きさ - 1 バイトまで。8: 何も置かない。
        for size in [narrow, narrow - 1] {
            let Ok(Laid { bytes, placed, .. }) = in_932(&text, size) else { panic!("{id}") };
            assert_eq!((bytes.as_slice(), placed), (usize::try_from(size - 1).ok().and_then(|kept| all.bytes.get(..kept)).unwrap_or_default(), Placed::Cut(size - 1)), "a {id} {size}");
        }
        let Ok(small) = in_932(&text, 8) else { panic!("{id}") };
        assert_eq!(small.placed, Placed::Nothing, "a {id} 8");
    }
    for (id, bytes) in NARROW {
        let Ok(all) = in_932(&japanese(id), 512) else { panic!("{id}") };
        assert_eq!(hex(&all.bytes), bytes, "{id}");
    }
    // 幅 0xFF: 終わりの CRLF が空白一つ (A 0x25 バイト、W 0x13 単位)。
    let Some(request) = request_of(0x32FF) else { panic!("0x32FF") };
    let Found::Text(text) = find(2, Language::Japanese) else { panic!("2") };
    let spaced = ended(text, request.ending);
    let narrow = in_932(&spaced, 512).map(|laid| laid.len).ok();
    let wide = lay_wide(&spaced, 512).map(|laid| laid.len).ok();
    assert_eq!((narrow, wide), (Some(0x25), Some(0x13)));
    assert_eq!(find(0xFFFF, Language::Japanese), Found::Absent);
}

proptest! {
    #[test]
    fn wide_texts_are_cut_to_whole_units(units in proptest::collection::vec(any::<u16>(), 0..40), size in 0u32..48) {
        let Ok(Laid { bytes, len, placed }) = lay_wide(&units, size) else { panic!("短い文") };
        let len = usize::try_from(len).unwrap_or(usize::MAX);
        let room = usize::try_from(size).unwrap_or(usize::MAX);
        let kept = match placed {
            Placed::Cut(_) => room.saturating_sub(1),
            Placed::All | Placed::Nothing => len,
        };
        prop_assert_eq!(len, units.len());
        prop_assert_eq!(matches!(placed, Placed::All), room > len);
        prop_assert_eq!(bytes, units.iter().take(kept).flat_map(|unit| unit.to_le_bytes()).collect::<Vec<_>>());
    }

    #[test]
    fn narrow_texts_are_cut_only_before_single_bytes(bytes in proptest::collection::vec(any::<u8>(), 0..40), size in 0u32..48) {
        let wide = 0;
        match lay_narrow(bytes.clone(), Measured { len: wide, size }) {
            Ok(laid) => {
                let room = usize::try_from(size).unwrap_or(usize::MAX);
                if let Placed::Cut(_) = laid.placed {
                    let next = bytes.get(room.saturating_sub(1)).copied();
                    prop_assert!(next.is_some_and(|byte| !crate::codepage::is_lead(byte)));
                    prop_assert_eq!(laid.bytes, bytes.iter().copied().take(room.saturating_sub(1)).collect::<Vec<_>>());
                } else {
                    prop_assert_eq!(laid.bytes, bytes);
                }
            }
            Err(refused) => prop_assert_eq!(refused, Uncut::InsideChar),
        }
    }

    #[test]
    fn blocks_hold_the_text_its_nul_and_the_asked_size(len in any::<u32>(), size in any::<u32>()) {
        for (width, api) in [(Width::Narrow, "FormatMessageA"), (Width::Wide, "FormatMessageW")] {
            prop_assert_eq!(width.api(), api);
            prop_assert_eq!(width.nul(), vec![0; usize::from(width == Width::Wide).saturating_add(1)]);
            let expected = u64::from(len).saturating_add(1).max(u64::from(size)).saturating_mul(u64::from(width.bytes()));
            prop_assert_eq!(width.block(Measured { len, size }), u32::try_from(expected).ok().filter(|_| len < u32::MAX));
        }
    }

    #[test]
    fn list_slots_step_by_one_word(list in any::<u32>(), count in any::<u32>(), wide in any::<bool>()) {
        let expected = u64::from(list).saturating_add(u64::from(count).saturating_mul(if wide { 8 } else { 4 }));
        prop_assert_eq!(slot(Slot { list, count, wide }), u32::try_from(expected).ok());
    }

    #[test]
    fn locales_speak_the_language_of_their_primary_id(sublanguage in 0u32..64) {
        prop_assert!(speaks((sublanguage << 10) | 0x11, CodePage::Japanese));
        prop_assert!(speaks((sublanguage << 10) | 0x09, CodePage::Western));
        prop_assert!(!speaks((sublanguage << 10) | 0x09, CodePage::Japanese));
    }
}
