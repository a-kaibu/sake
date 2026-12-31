use proptest::prelude::*;

use super::*;
use crate::checksum::image_sum;

/// 印の版が受けられる像。表は位置 0x200 から。
const START: usize = 0x200;

pub(super) fn image(lengths: &[u32], size_change: i32, extra: usize, version: (u8, u8)) -> Vec<u8> {
    let mut file = vec![0; START];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C] = 0x80;
    file[0x80..0x84].copy_from_slice(b"PE\0\0");
    file[0x98..0x9A].copy_from_slice(&0x10Bu16.to_le_bytes());
    file[0x9A] = version.0;
    file[0x9B] = version.1;
    for length in lengths {
        let at = file.len();
        file.extend_from_slice(&length.to_le_bytes());
        file.extend_from_slice(&0x0002_0200u32.to_le_bytes());
        let body = usize::try_from((*length).clamp(8, 0x40)).unwrap();
        file.resize(at.saturating_add(body.next_multiple_of(8)), 0x5A);
    }
    let size = i64::try_from(file.len().saturating_sub(START)).unwrap().saturating_add(i64::from(size_change));
    let size = u32::try_from(size.max(0)).unwrap();
    let place = 0x98usize.saturating_add(128);
    file[place..][..4].copy_from_slice(&u32::try_from(START).unwrap().to_le_bytes());
    file[place..][4..8].copy_from_slice(&size.to_le_bytes());
    file.resize(file.len().saturating_add(extra), 0x77);
    file
}

/// 遅くても明らかな歩き方: 位置を一つずつ調べて、次の項目の始まりを探す。
fn walked(file: &[u8], size: usize) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = START;
    while at < START.saturating_add(size) && at < file.len() && starts.len() < 64 {
        let mut bytes = [0; 4];
        for (into, from) in bytes.iter_mut().zip(&file[at..]) {
            *into = *from;
        }
        let length = u32::from_le_bytes(bytes);
        starts.push(at);
        if length == 0 || length > 0x1_0000 {
            break;
        }
        at = at.saturating_add(usize::try_from(length).unwrap()).next_multiple_of(8);
    }
    starts
}

fn lengths() -> impl Strategy<Value = Vec<u32>> {
    prop::collection::vec(prop_oneof![8u32..32, 1u32..8, Just(0), Just(0x1000)], 0..5)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn images_need_a_new_enough_linker(major: u8, minor: u8) {
        let file = image(&[12], 0, 0, (major, minor));
        prop_assert_eq!(Image::open(&file).is_some(), major >= 3 || minor >= 5);
    }

    #[test]
    fn walks_agree_with_the_model(lengths in lengths(), change in prop_oneof![Just(0i32), -12i32..12], extra in prop_oneof![Just(0usize), 1usize..16], index in 0u32..8) {
        let file = image(&lengths, change, extra, (14, 0));
        let opened = Image::open(&file).unwrap();
        let size = usize::try_from(u32::from_le_bytes(file[0x11C..0x120].try_into().unwrap())).unwrap();
        let end = START.saturating_add(size);
        let starts = walked(&file, size);
        let found = opened.entry(index);
        if file.len() == end {
            let place = usize::try_from(index).unwrap();
            // 長さ 0 の項目より先の番号は、その項目を指し続ける。
            let at = starts.get(place).copied().or_else(|| starts.last().copied().filter(|at| file[*at..].iter().take(4).all(|byte| *byte == 0)));
            if let Some(found) = found {
                prop_assert_eq!(Some(found.at), at.or(Some(START)));
                prop_assert!(found.at.saturating_add(COPIED) <= end);
                prop_assert!(found.at.saturating_add(usize::try_from(found.length).unwrap()) <= end);
            }
        } else {
            prop_assert_eq!(found, None);
        }
        let listed = opened.enumerate(Wanted::Any);
        match listed {
            Enumerated::Trailing => prop_assert!(size >= 8 && file.len() > end),
            Enumerated::Counted(list) => {
                if size >= 8 {
                    prop_assert!(file.len() <= end);
                    prop_assert_eq!(list.len(), starts.len());
                } else {
                    prop_assert!(list.is_empty());
                }
            }
            Enumerated::Broken(_) => {
                let damaged = starts.iter().any(|at| end.saturating_sub(*at) < 8 || file[*at..].iter().take(4).all(|byte| *byte == 0));
                prop_assert!(size >= 8 && (end > file.len() || damaged));
            }
            Enumerated::Refused => prop_assert!(false),
        }
    }

    #[test]
    fn added_entries_are_listed_and_removed(lengths in prop::collection::vec(9u32..32, 0..4), body in prop::collection::vec(any::<u8>(), 4..24)) {
        let file = image(&lengths, 0, 0, (14, 0));
        let mut certificate = u32::try_from(body.len().saturating_add(8)).unwrap().to_le_bytes().to_vec();
        certificate.extend_from_slice(&0x0002_0200u32.to_le_bytes());
        certificate.extend_from_slice(&body);
        let added = Image::open(&file).unwrap().add(&certificate).unwrap();
        prop_assert!(added.done);
        prop_assert_eq!(added.index, u32::try_from(lengths.len()).unwrap());
        let after = Image::open(&added.file).unwrap();
        prop_assert_eq!(after.enumerate(Wanted::Any), Enumerated::Counted((0..=added.index).collect()));
        let entry = after.entry(added.index).unwrap();
        prop_assert_eq!(&added.file[entry.at..][..certificate.len()], &certificate[..]);
        let sum = image_sum(&added.file, 0x80).unwrap().wrapping_add(u32::try_from(added.file.len()).unwrap());
        prop_assert_eq!(u32::from_le_bytes(added.file[0xD8..0xDC].try_into().unwrap()), sum);
        // 8 バイトより長い項目は外せる。
        if certificate.len() > COPIED {
            let Removed::Done(removed) = after.remove(added.index).unwrap() else { panic!("外せない") };
            let kept = Image::open(&removed).unwrap();
            let count = added.index;
            if count == 0 {
                prop_assert_eq!(kept.size, 0);
                prop_assert_eq!(removed.len(), START);
            } else {
                prop_assert_eq!(kept.enumerate(Wanted::Any), Enumerated::Counted((0..count).collect()));
            }
        }
    }

    #[test]
    fn refusals_only_rewrite_the_checksum(lengths in lengths(), index in 0u32..8) {
        let file = image(&lengths, 0, 0, (14, 0));
        let opened = Image::open(&file).unwrap();
        if let Ok(Removed::Refused(Some(rewritten))) = opened.remove(index) {
            prop_assert_eq!(&rewritten[..0xD8], &file[..0xD8]);
            prop_assert_eq!(&rewritten[0xDC..], &file[0xDC..]);
        }
    }

    #[test]
    fn wanted_types_split_the_values(value: u32) {
        let wanted = Wanted::of(value);
        match value & 0xFFFF {
            low @ 0..=4 => prop_assert_eq!(wanted, Ok(Wanted::Only(u16::try_from(low).unwrap()))),
            0xFF => prop_assert_eq!(wanted, Ok(Wanted::Any)),
            5..=0xFD => prop_assert_eq!(wanted, Err(Unmeasured::Type)),
            _ => prop_assert_eq!(wanted, Ok(Wanted::Refused)),
        }
    }
}

#[test]
fn a_zero_length_entry_is_removed_without_packing() {
    let file = image(&[0, 12], 0, 0, (14, 0));
    let Removed::Kept(kept) = Image::open(&file).unwrap().remove(0).unwrap() else { panic!("詰めた") };
    assert_eq!(kept.len(), file.len());
}
