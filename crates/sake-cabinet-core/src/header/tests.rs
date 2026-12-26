use proptest::prelude::*;

use super::{HEADER, Header, Probe, probe};

/// 欄の値 `header` と版 (下, 上) を書いた見出し。他の欄は `rest` のまま。
fn written(header: Header, version: (u8, u8), rest: [u8; HEADER]) -> [u8; HEADER] {
    let mut bytes = rest;
    let fields: [(usize, &[u8]); 8] = [
        (0, b"MSCF"),
        (8, &header.size.to_le_bytes()),
        (24, &[version.0, version.1]),
        (26, &header.folders.to_le_bytes()),
        (28, &header.files.to_le_bytes()),
        (30, &header.flags.to_le_bytes()),
        (32, &header.set.to_le_bytes()),
        (34, &header.index.to_le_bytes()),
    ];
    for (at, field) in fields {
        for (target, value) in bytes.iter_mut().skip(at).zip(field) {
            *target = *value;
        }
    }
    bytes
}

fn header() -> impl Strategy<Value = Header> {
    let small = || prop_oneof![0u16..8, any::<u16>()];
    (any::<u32>(), small(), small(), small(), small(), small()).prop_map(|(size, folders, files, set, index, flags)| Header { size, folders, files, set, index, flags })
}

fn version() -> impl Strategy<Value = (u8, u8)> {
    prop_oneof![3 => Just((3u8, 1u8)), 2 => (0u8..5, 0u8..3), 1 => any::<(u8, u8)>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書いた欄がそのまま読める。版が違えばその版を答える。
    #[test]
    fn probe_reads_what_was_written(header in header(), version in version(), rest in any::<[u8; HEADER]>()) {
        let bytes = written(header, version, rest);
        let expected = if version == (3, 1) { Probe::Found(header) } else { Probe::Version(u16::from(version.1) << 8 | u16::from(version.0)) };
        prop_assert_eq!(probe(&bytes), expected);
    }

    /// 長さが違うか、印の一つが違えば書庫でない。
    #[test]
    fn short_or_unsigned_bytes_are_foreign(header in header(), version in version(), length in prop_oneof![0..HEADER, HEADER + 1..HEADER + 8], at in 0usize..4, change in 1u8..=255) {
        let mut bytes = written(header, version, [0; HEADER]).to_vec();
        let mut broken = bytes.clone();
        broken[at] ^= change;
        prop_assert_eq!(probe(&broken), Probe::Foreign);
        bytes.resize(length, 0);
        prop_assert_eq!(probe(&bytes), Probe::Foreign);
    }

    /// FDICABINETINFO の欄の位置と、旗の三つの桁の値。
    #[test]
    fn info_lays_out_the_fields(header in header()) {
        let info = header.info();
        let word = |at: usize| u32::from(u16::from_le_bytes([info[at], info[at.wrapping_add(1)]]));
        let long = |at: usize| word(at) | word(at.wrapping_add(2)) << 16;
        prop_assert_eq!(long(0), header.size);
        let words = [header.folders, header.files, header.set, header.index].map(u32::from);
        prop_assert_eq!([word(4), word(6), word(8), word(10)], words);
        let bit = |n: u32| u32::from(header.flags) >> n & 1;
        prop_assert_eq!([long(12), long(16), long(20)], [bit(2), bit(0), bit(1).wrapping_mul(2)]);
    }
}
