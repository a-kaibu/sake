use proptest::prelude::*;

use super::{Shown, append_item, encode, first_located, items, split_csidl, item_at};

/// ITEMIDLIST のバイトを項目ごとに読んで道筋にする。
fn read(mut bytes: &[u8]) -> Vec<u8> {
    let mut path = Vec::new();
    loop {
        let (size, rest) = bytes.split_first_chunk::<2>().unwrap();
        let size = usize::from(u16::from_le_bytes(*size));
        if size == 0 {
            return path;
        }
        let (item, rest) = rest.split_at(size.checked_sub(2).unwrap());
        append_item(&mut path, item).unwrap();
        bytes = rest;
    }
}

proptest! {
    #[test]
    fn a_listed_folder_reads_back_as_its_path(parts in prop::collection::vec("[A-Za-z ]{1,12}", 0..8)) {
        let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
        let listed = items(Shown::Under(&parts));
        prop_assert_eq!(listed.len(), parts.len().saturating_add(2));
        let path = read(&encode(&listed).unwrap());
        prop_assert_eq!(String::from_utf8(path).unwrap(), format!("C:\\{}", parts.join("\\")));
        prop_assert_eq!(read(&encode(&items(Shown::Computer)).unwrap()), Vec::<u8>::new());
        prop_assert_eq!(read(&encode(&items(Shown::Whole("C:\\a"))).unwrap()), b"C:\\a".to_vec());
    }

    #[test]
    fn a_csidl_splits_into_number_and_flags(csidl in any::<u32>()) {
        let (number, flags) = split_csidl(csidl);
        prop_assert_eq!((number & flags, number | flags), (0, csidl));
        prop_assert!(number <= 0xFF);
    }

    #[test]
    fn a_number_is_first_only_once(numbers in prop::collection::vec(0..64_u32, 1..20)) {
        let mut seen = 0;
        let mut asked = Vec::new();
        for number in numbers {
            prop_assert_eq!(first_located(&mut seen, number), !asked.contains(&number));
            asked.push(number);
        }
        prop_assert!(first_located(&mut seen, 64) && first_located(&mut seen, 64));
    }

    #[test]
    fn items_step_by_their_size(at in any::<u32>(), size in 2..u16::MAX) {
        let item = item_at(at, size);
        prop_assert_eq!(item.body.wrapping_sub(at), 2);
        prop_assert_eq!(item.next.wrapping_sub(at), u32::from(size));
        prop_assert_eq!(item.len, usize::from(size.checked_sub(2).unwrap()));
    }
}
