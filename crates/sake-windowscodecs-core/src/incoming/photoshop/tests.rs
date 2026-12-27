use proptest::prelude::*;

use super::super::measured::{Measured, lines};
use super::plan;

/// 実機の Windows で測った読みの並び。一行に一つのファイルで、`名前 塊 読み HRESULT`。
const WINDOWS: &str = include_str!("windows.txt");

/// `data` を番号 `id` の項目一つに持つ塊。
fn segment(id: u16, data: &[u8]) -> Vec<u8> {
    let mut body = b"Photoshop 3.0\0".to_vec();
    body.extend_from_slice(b"8BIM");
    body.extend_from_slice(&id.to_be_bytes());
    body.extend_from_slice(&[0, 0]);
    body.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
    body.extend_from_slice(data);
    body.resize(body.len().saturating_add(data.len() & 1), 0);
    let mut whole = vec![0xff, 0xed];
    whole.extend_from_slice(&u16::try_from(body.len().saturating_add(2)).unwrap_or(0).to_be_bytes());
    whole.extend(body);
    whole
}

#[test]
fn every_measured_segment_is_read_as_on_windows() {
    let mut measured = 0_u32;
    for Measured { name, data, reads: expected, failure } in lines(WINDOWS) {
        let found = plan(&data).map(|plan| (plan.reads.iter().map(|read| (read.at, read.len)).collect::<Vec<_>>(), plan.failure));
        assert_eq!(found, Some((expected, failure)), "{name}");
        measured = measured.saturating_add(1);
    }
    assert!(measured > 45, "{measured}");
}

#[test]
fn fields_may_fail() {
    let soft = |id, data: &[u8]| {
        let found = plan(&segment(id, data)).map(|plan| plan.reads.iter().map(|read| read.resume.is_some()).collect::<Vec<_>>());
        found.unwrap_or_default()
    };
    // 本文、項目の見出しと大きさ、先頭の後: 解像度は名前の長さから、IPTC は記録から断らない。
    assert_eq!(soft(0x03ed, &[0; 16]).iter().position(|&soft| soft), Some(4));
    assert_eq!(soft(0x0404, &[0x1c, 2, 120, 0, 0]).iter().position(|&soft| soft), Some(8));
    assert_eq!(soft(0x03e8, &[0; 16]).iter().position(|&soft| soft), None);
}

#[test]
fn unmeasured_shapes_are_refused() {
    // 長さを持つバイトが 2 つの IPTC の記録と、名前が塊を越える項目。
    assert_eq!(plan(&segment(0x0404, &[0x1c, 2, 120, 0x80, 2, 0, 1, b'a'])), None);
    let mut named = segment(0x03e8, b"");
    if let Some(name) = named.get_mut(24) {
        *name = 200;
    }
    assert_eq!(plan(&named), None);
}

proptest! {
    #[test]
    fn reads_stay_inside_the_segment(id in prop_oneof![Just(0x03ed_u16), Just(0x0404), Just(0x0425), Just(0x03e8)], data in proptest::collection::vec(any::<u8>(), 0..40), cut in 0_usize..20, broken in 0_usize..60, byte in any::<u8>()) {
        let mut whole = segment(id, &data);
        if let Some(at) = whole.get_mut(broken) {
            *at = byte;
        }
        whole.truncate(whole.len().saturating_sub(cut));
        if let Some(found) = plan(&whole) {
            let size = u64::try_from(whole.len()).unwrap_or(0);
            prop_assert!(found.reads.iter().all(|read| u64::from(read.at).saturating_add(u64::from(read.len)) <= size));
        }
    }
}
