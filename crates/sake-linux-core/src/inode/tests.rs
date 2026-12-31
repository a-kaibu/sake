use proptest::prelude::*;

use super::*;
use crate::little::read;

/// 欄を書いた後の並び。書かない所は 0xAA のまま。
fn written(fields: &[Field]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (at, field) in fields {
        let at = usize::try_from(*at).unwrap();
        let end = at.saturating_add(field.len());
        if bytes.len() < end {
            bytes.resize(end, 0xAA);
        }
        bytes[at..end].copy_from_slice(field);
    }
    bytes
}

fn stamp() -> impl Strategy<Value = Stamp> {
    (any::<i64>(), 0..1_000_000_000_u32).prop_map(|(seconds, nanos)| Stamp { seconds, nanos })
}

fn attributes() -> impl Strategy<Value = Attributes> {
    let numbers = (any::<u32>(), any::<u64>(), 0..0x1_0000_u32, prop_oneof![0..4_u32, any::<u32>()], any::<u32>(), any::<u32>());
    let sizes = (prop_oneof![0..10_000_u64, 0x7FFF_FFF0..0x8000_0010_u64, any::<u64>()], any::<u32>(), any::<u64>(), any::<u32>());
    (numbers, sizes, stamp(), stamp(), stamp(), proptest::option::of(stamp())).prop_map(|((device, number, mode, links, user, group), (size, block, blocks, special), accessed, modified, changed, born)| Attributes { device, number, mode, links, user, group, size, block, blocks, accessed, modified, changed, born, special })
}

/// 下の `width` バイトの数。
fn low_bytes(value: u64, width: u32) -> u64 {
    value & match width {
        2 => 0xFFFF,
        4 => 0xFFFF_FFFF,
        _ => u64::MAX,
    }
}

/// 並びの欄: 場所・幅・値。
fn expect(bytes: &[u8], fields: &[(usize, u32, u64)]) -> Result<(), TestCaseError> {
    for &(at, width, value) in fields {
        prop_assert_eq!(read(bytes, at, usize::try_from(width).unwrap()), low_bytes(value, width), "場所 {}", at);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn layouts_can_be_read_back(a in attributes()) {
        let seconds = [a.accessed, a.modified, a.changed].map(|time| (time.seconds.cast_unsigned(), u64::from(time.nanos)));
        let shared = [(a.device.into(), a.number), (a.mode.into(), a.links.into())];

        let long = written(&a.fields(Layout::Long).unwrap());
        prop_assert_eq!(long.len(), 128);
        expect(&long, &[(0, 8, shared[0].0), (8, 8, shared[0].1), (16, 4, shared[1].0), (20, 4, shared[1].1), (24, 4, a.user.into()), (28, 4, a.group.into()), (32, 8, a.special.into()), (48, 8, a.size), (56, 8, a.block.into()), (64, 8, a.blocks)])?;
        for (index, &(second, nano)) in seconds.iter().enumerate() {
            let at = index.saturating_mul(16).saturating_add(72);
            expect(&long, &[(at, 8, second), (at.saturating_add(8), 8, nano)])?;
        }

        let x64 = written(&a.fields(Layout::X64).unwrap());
        prop_assert_eq!(x64.len(), 144);
        expect(&x64, &[(0, 8, a.device.into()), (8, 8, a.number), (16, 8, a.links.into()), (24, 4, a.mode.into()), (28, 4, a.user.into()), (32, 4, a.group.into()), (40, 8, a.special.into()), (48, 8, a.size), (56, 8, a.block.into()), (64, 8, a.blocks)])?;
        for (index, &(second, nano)) in seconds.iter().enumerate() {
            let at = index.saturating_mul(16).saturating_add(72);
            expect(&x64, &[(at, 8, second), (at.saturating_add(8), 8, nano)])?;
        }

        let wide = written(&a.fields(Layout::Wide).unwrap());
        prop_assert_eq!(wide.len(), 96);
        expect(&wide, &[(0, 8, a.device.into()), (12, 4, a.number), (16, 4, a.mode.into()), (20, 4, a.links.into()), (24, 4, a.user.into()), (28, 4, a.group.into()), (32, 4, a.special.into()), (44, 8, a.size), (52, 4, a.block.into()), (56, 8, a.blocks), (88, 8, a.number)])?;
        // (間の空きは書かない)
        expect(&wide, &[(8, 4, 0xAAAA_AAAA), (40, 4, 0xAAAA_AAAA)])?;
        for (index, &(second, nano)) in seconds.iter().enumerate() {
            let at = index.saturating_mul(8).saturating_add(64);
            expect(&wide, &[(at, 4, second), (at.saturating_add(4), 4, nano)])?;
        }

        match a.fields(Layout::Narrow) {
            Ok(fields) => {
                prop_assert!(a.size <= 0x7FFF_FFFF && a.links <= 0xFFFF);
                let narrow = written(&fields);
                prop_assert_eq!(narrow.len(), 64);
                expect(&narrow, &[(0, 4, a.device.into()), (4, 4, a.number), (8, 2, a.mode.into()), (10, 2, a.links.into()), (12, 2, a.user.into()), (14, 2, a.group.into()), (16, 4, a.special.into()), (20, 4, a.size), (24, 4, a.block.into()), (28, 4, a.blocks)])?;
            }
            Err(errno) => {
                prop_assert!(a.size > 0x7FFF_FFFF || a.links > 0xFFFF);
                prop_assert_eq!(errno, Errno::Overflow);
            }
        }
    }

    #[test]
    fn statx_can_be_read_back(a in attributes(), mask in any::<u32>()) {
        let bytes = a.extended(mask);
        prop_assert_eq!(bytes.len(), 256);
        let born = a.born.filter(|_| mask & BORN != 0);
        expect(&bytes, &[(0, 4, u64::from(if born.is_some() { BASIC | BORN } else { BASIC })), (4, 4, a.block.into()), (16, 4, a.links.into()), (20, 4, a.user.into()), (24, 4, a.group.into()), (28, 4, a.mode.into()), (32, 8, a.number), (40, 8, a.size), (48, 8, a.blocks), (128, 4, u64::from(a.special >> 8)), (132, 4, u64::from(a.special & 0xFF)), (140, 4, a.device.into())])?;
        let times = [a.accessed, born.unwrap_or_default(), a.changed, a.modified];
        for (index, time) in times.iter().enumerate() {
            let at = index.saturating_mul(16).saturating_add(64);
            expect(&bytes, &[(at, 8, time.seconds.cast_unsigned()), (at.saturating_add(8), 8, time.nanos.into())])?;
        }
    }
}
