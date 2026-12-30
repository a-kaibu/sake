//! `negotiate` の性質。

use sake_winapi::word::Word;
use super::{HIGHEST, Negotiated, negotiate};
use proptest::prelude::*;

proptest! {
    /// 受けるのは Windows で測った版だけで、使う版は頼んだ版と 2.2 の低い方 (主の版 0 は扱えず 2.2 と書く)。
    #[test]
    fn the_version_in_use_is_the_lower_one(requested in prop_oneof![any::<u16>(), prop::sample::select(vec![0, 0x0101, 0x0002, 0x0202, 0x0303])]) {
        let measured = [0x0000, 0x0101, 0x0002, 0x0202, 0x0303].contains(&requested);
        prop_assert_eq!(negotiate(requested).is_some(), measured);
        if let Some(negotiated) = negotiate(requested) {
            let [major, minor] = requested.to_le_bytes();
            let [top_major, top_minor] = HIGHEST.to_le_bytes();
            let lower = (major, minor) <= (top_major, top_minor);
            prop_assert_eq!(negotiated.supported, major != 0);
            prop_assert_eq!(negotiated.version, if major != 0 && lower { requested } else { HIGHEST });
        }
    }

    /// 版・最高の版・説明は先頭に、状態は 261 に、最大数は 390 に書き、番地は 32 ビットで折り返す。
    #[test]
    fn wsadata_is_written_at_its_offsets(data: u32, version: u16, max_sockets: u16, max_udp: u16) {
        let negotiated = Negotiated { version, max_sockets, max_udp, supported: true };
        let [(head_at, head), (status_at, status), (limits_at, limits)] = negotiated.writes(data, Word::Narrow);
        let [(wide_head, versions), (description_at, _), (wide_status, _)] = negotiated.writes(data, Word::Wide);
        prop_assert_eq!([wide_head, description_at, wide_status], [data, data.wrapping_add(16), data.wrapping_add(273)]);
        prop_assert_eq!(versions.len(), 8);
        prop_assert_eq!([head_at, status_at, limits_at], [data, data.wrapping_add(261), data.wrapping_add(390)]);
        let start = [version.to_le_bytes(), HIGHEST.to_le_bytes()].concat();
        prop_assert_eq!(head.get(..4), Some(start.as_slice()));
        prop_assert_eq!(head.get(4..), Some(&b"WinSock 2.0\0"[..]));
        prop_assert_eq!(status, b"Running\0".to_vec());
        prop_assert_eq!(limits, [max_sockets.to_le_bytes(), max_udp.to_le_bytes()].concat());
    }
}
