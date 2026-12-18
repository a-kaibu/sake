//! 縦断シナリオ: コードページ 932 (`guest/cp932.c`)。変換の表の全体 (1 バイト、先頭のバイトと続きの
//! バイトの全ての組、UTF-16 の全ての一文字)、変換できない列の置き換えと読み直し、フラグの効き目、
//! 関数の約束 (大きさを問う、足りない入れ物、終わりの 0、引数の誤りの順) が Windows 実機
//! (`guest/cp932.golden`) と同じになる。ゲストは 40 万回ほど変換の関数を呼ぶので、ホストの振る舞いを
//! 変える試験は他の縦断シナリオ (標準出力への書き込みは同じ道) に任せ、既定のホストで一度だけ動かす
//! (Windows の CI では実ホストの sake も同じ golden と比べる)。
//!
//! 変換の性質: 任意のバイト列はフラグ無しで必ず変換でき、MB_ERR_INVALID_CHARS で変換できる列は
//! フラグ無しと同じ結果になる。WC_NO_BEST_FIT_CHARS で既定の文字にならない一文字は、元の一文字へ
//! 戻る。
//!
//! WHATWG の Shift_JIS (encoding_rs) との違い: 変換できる列の読み方は全て同じで、違うのは変換できない
//! 列の置き換え (Windows は U+30FB・U+F8F0..U+F8F3、WHATWG は U+FFFD) と、UTF-16 から 932 への変換の
//! 4 つの点 (下の `WHATWG_ENCODES_BUT_WINDOWS_DEFAULTS` と私用領域) だけである。

#[cfg(test)]
#[path = "common/scenario.rs"]
mod scenario;

#[cfg(test)]
mod cp932 {
    use proptest::prelude::*;
    use sake::host::fake::Behavior;
    use sake::win::kernel32::codepage::cp932::{Encoded, Invalid, decode, encode, is_lead};
    use sake_testkit::{CP932, CP932_EXIT, CP932_GOLDEN};

    fn matches_windows(behavior: Behavior) -> Result<(), String> {
        super::scenario::matches_windows(CP932, CP932_GOLDEN, CP932_EXIT, behavior)
    }

    #[test]
    fn the_default_host_matches_windows() {
        assert_eq!(matches_windows(Behavior::default()), Ok(()));
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// フラグ無しの変換は失敗せず、一つのバイトから二つ以上の文字を作らない。MB_ERR_INVALID_CHARS で
        /// 変換できればフラグ無しと同じ。
        #[test]
        fn any_bytes_decode_and_strict_agrees_when_it_succeeds(bytes in proptest::collection::vec(any::<u8>(), 0..64)) {
            let loose = decode(&bytes, Invalid::Replace);
            prop_assert!(loose.as_ref().is_ok_and(|units| units.len() <= bytes.len()), "{:?}", loose);
            if let Ok(strict) = decode(&bytes, Invalid::Fail) {
                prop_assert_eq!(Ok(strict), loose);
            }
        }
    }

    /// 一文字の変換の結果のバイト列。
    fn bytes_of(encoded: Encoded) -> Option<Vec<u8>> {
        match encoded {
            Encoded::One(byte) => Some(vec![byte]),
            Encoded::Two(lead, trail) => Some(vec![lead, trail]),
            Encoded::Default => None,
        }
    }

    /// 変換できる 1 バイトと 2 バイトの全ての列。
    fn sequences() -> impl Iterator<Item = Vec<u8>> {
        let singles = (0..=u8::MAX).filter(|byte| !is_lead(*byte)).map(|byte| vec![byte]);
        let pairs = (0..=u8::MAX).filter(|lead| is_lead(*lead)).flat_map(|lead| (0..=u8::MAX).map(move |trail| vec![lead, trail]));
        singles.chain(pairs)
    }

    /// 変換できない 1 バイト (A0・FD..FF) のフラグ無しの置き換え。Windows はこの 4 文字を同じバイトへ
    /// 戻すので、MB_ERR_INVALID_CHARS 付きでは戻らない。
    const REPLACED_SINGLES: [u16; 4] = [0xF8F0, 0xF8F1, 0xF8F2, 0xF8F3];

    /// WC_NO_BEST_FIT_CHARS で既定の文字にならない UTF-16 の一文字は、フラグ無しの変換で同じ一文字へ
    /// 戻り、MB_ERR_INVALID_CHARS 付きでも戻る (`REPLACED_SINGLES` を除く)。似た文字への置き換え
    /// (既定の変換) の結果も、一文字になる列である。
    #[test]
    fn every_strict_encoding_decodes_back() {
        for unit in 0..=u16::MAX {
            if let Some(bytes) = bytes_of(encode(unit, false)) {
                assert_eq!(decode(&bytes, Invalid::Replace), Ok(vec![unit]), "U+{unit:04X} → {bytes:02x?}");
                let strict = decode(&bytes, Invalid::Fail).is_ok();
                assert_eq!(strict, !REPLACED_SINGLES.contains(&unit), "U+{unit:04X} → {bytes:02x?}");
            }
            if let Some(bytes) = bytes_of(encode(unit, true)) {
                assert!(decode(&bytes, Invalid::Replace).is_ok_and(|units| units.len() == 1), "U+{unit:04X} → {bytes:02x?}");
            }
        }
    }

    /// WHATWG の符号化器は 932 へ変換するが、Windows は (WC_NO_BEST_FIT_CHARS で) 既定の文字にする一文字。
    const WHATWG_ENCODES_BUT_WINDOWS_DEFAULTS: [Known; 3] = [
        Known { unit: 0x00A5, whatwg: b"\x5c", best_fit: Some(b"\x5c") },
        Known { unit: 0x203E, whatwg: b"\x7e", best_fit: None },
        Known { unit: 0x2212, whatwg: b"\x81\x7c", best_fit: None },
    ];

    /// WHATWG と違う一文字。
    struct Known {
        unit: u16,
        /// WHATWG の符号化器のバイト。
        whatwg: &'static [u8],
        /// Windows の既定の変換 (似た文字への置き換え) のバイト。
        best_fit: Option<&'static [u8]>,
    }

    /// 変換できる列の読み方は WHATWG と全て同じ。変換できない列は、WHATWG が U+FFFD にするところを
    /// Windows は別の文字にする。
    #[test]
    fn decoding_agrees_with_whatwg_except_for_the_replacement() {
        for bytes in sequences() {
            let (whatwg, malformed) = encoding_rs::SHIFT_JIS.decode_without_bom_handling(&bytes);
            let whatwg: Vec<u16> = whatwg.encode_utf16().collect();
            match decode(&bytes, Invalid::Fail) {
                Ok(units) => assert_eq!((units, malformed), (whatwg, false), "{bytes:02x?}"),
                Err(_) => {
                    assert!(malformed, "{bytes:02x?}: WHATWG は変換できる");
                    let windows = decode(&bytes, Invalid::Replace).unwrap_or_default();
                    assert!(windows.iter().all(|unit| *unit != 0xFFFD), "{bytes:02x?}: Windows は U+FFFD にしない");
                    assert!(windows.iter().any(|unit| [0x30FB, 0xF8F0, 0xF8F1, 0xF8F2, 0xF8F3].contains(unit)), "{bytes:02x?}: {windows:04x?}");
                }
            }
        }
    }

    /// UTF-16 から 932 への変換で WHATWG と違うのは、`WHATWG_ENCODES_BUT_WINDOWS_DEFAULTS` の 3 文字と、
    /// Windows だけが変換する私用領域 (U+E000..U+E757 は F040..F9FC の外字、U+F8F0..U+F8F3 は A0・FD..FF)。
    #[test]
    fn encoding_agrees_with_whatwg_except_for_the_known_points() {
        let mut only_windows = Vec::new();
        for unit in 0..=u16::MAX {
            let windows = bytes_of(encode(unit, false));
            let whatwg = String::from_utf16(&[unit]).ok().and_then(|text| {
                let (bytes, _, unmappable) = encoding_rs::SHIFT_JIS.encode(&text);
                (!unmappable).then(|| bytes.into_owned())
            });
            match (windows, whatwg) {
                (left, right) if left == right => {}
                (None, Some(bytes)) => {
                    let known = WHATWG_ENCODES_BUT_WINDOWS_DEFAULTS.iter().find(|known| known.unit == unit && known.whatwg == bytes.as_slice());
                    let Some(Known { best_fit, .. }) = known else { panic!("U+{unit:04X} → WHATWG {bytes:02x?}") };
                    assert_eq!(bytes_of(encode(unit, true)), best_fit.map(<[u8]>::to_vec), "U+{unit:04X} の似た文字");
                }
                (Some(_), None) => only_windows.push(unit),
                (left, right) => panic!("U+{unit:04X}: Windows {left:02x?}、WHATWG {right:02x?}"),
            }
        }
        let expected: Vec<u16> = (0xE000..=0xE757).chain(0xF8F0..=0xF8F3).collect();
        assert_eq!(only_windows, expected);
    }
}
