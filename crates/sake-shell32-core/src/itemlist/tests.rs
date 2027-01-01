use proptest::prelude::*;

use sake_winapi::error::WinError;
use sake_winapi::word::Word;
use super::{Shown, append_item, encode, first_located, items, kind_in, kind_of, split_csidl, item_at, Located};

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
        prop_assert!(items(Shown::Root).is_empty() && items(Shown::Virtual(2)).len() == 2);
        prop_assert_eq!(read(&encode(&items(Shown::Virtual(2))).unwrap()), Vec::<u8>::new());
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

proptest! {
    /// 項目の種類は、印と種類のバイトだけで決まる。
    #[test]
    fn a_kind_needs_the_mark(item in prop::collection::vec(prop::sample::select(vec![b's', b'k', 0, 1, 2, 5, 6]), 0..5)) {
        let expected = if item.starts_with(b"sk") { item.get(2).and_then(|&byte| kind_of(byte)) } else { None };
        prop_assert_eq!(kind_in(&item), expected);
    }
}

#[test]
fn an_item_names_its_kind() {
    for shown in [Shown::Whole("C:\\x"), Shown::Computer, Shown::Network] {
        let bytes = encode(&items(shown)).unwrap();
        assert_eq!(kind_in(&bytes[2..]), Some(items(shown)[0].0));
    }
    assert_eq!(kind_in(b"xx\x01"), None);
    assert_eq!(kind_in(b"sk"), None);
}

proptest! {
    /// 最後のエラーは、作る指定が先、次に初めての問い合わせ。幅で違うのはネットワークの初めての問い合わせだけ。
    #[test]
    fn only_the_network_folder_differs_by_width(creating: bool, first: bool, network: bool, desktop: bool) {
        let located = Located { creating, first, network, desktop };
        let [narrow, wide] = [Word::Narrow, Word::Wide].map(|word| located.error(word));
        prop_assert_eq!(narrow == wide, creating || !first || !network || desktop);
        prop_assert_eq!(narrow == WinError::SUCCESS, first && !desktop && !(creating && network));
        prop_assert_eq!(narrow == WinError::MOD_NOT_FOUND, !creating && first && desktop);
    }
}
