use sake_winapi::word::Word;
use proptest::prelude::*;
use sake_comctl32_core::sysart::Art;
use sake_winapi::guest::Va;

use super::{After, GROUPS, Subject, art_of_items, art_of_name, error_after, request, writes};
use crate::itemlist::Kind;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

proptest! {
    /// 項目が一つでコンピューター・ネットワーク・文書のどれかなら、その絵。二つ以上はフォルダー。
    #[test]
    fn more_than_one_item_is_a_folder(kinds in prop::collection::vec(prop::sample::select(vec![Kind::Whole, Kind::Computer, Kind::Drive, Kind::Name, Kind::Network]), 0..5)) {
        let art = art_of_items(&kinds);
        prop_assert_eq!(art.is_none(), kinds.is_empty());
        if kinds.len() > 1 {
            prop_assert_eq!(art, Some(Art::Folder));
        }
    }

    /// 拡張子の大文字と小文字・前の名前とディレクトリは絵を変えず、ディレクトリの属性は名前を見ない。
    #[test]
    fn only_the_extension_and_the_directory_bit_matter(group in 0..GROUPS.len(), pick in 0usize..4, stem in "[a-z. ]{0,8}", dir in "[a-z.]{0,6}", upper: bool, attributes: u32) {
        let (art, known) = GROUPS[group];
        let extension = known[pick.checked_rem(known.len()).unwrap()];
        let extension = if upper { extension.to_ascii_uppercase() } else { extension.to_owned() };
        let name = wide(&format!("{dir}\\{stem}.{extension}"));
        prop_assert_eq!(art_of_name(&name, attributes & !0x10), art);
        prop_assert_eq!(art_of_name(&name, attributes | 0x10), Art::Folder);
        let plain = stem.replace('.', "");
        prop_assert_eq!(art_of_name(&wide(&format!("{dir}.{extension}\\{plain}")), 0x80), Art::File);
    }

    /// 旗の下のビットは大きさだけを選ぶ。
    #[test]
    fn the_small_flag_only_changes_the_side(flags: u32) {
        let (large, small) = (request(flags & !1), request(flags | 1));
        prop_assert_eq!(large.map(|asked| asked.subject), small.map(|asked| asked.subject));
        prop_assert!(large.is_none_or(|asked| asked.side == 32) && small.is_none_or(|asked| asked.side == 16));
    }

    /// 文書のフォルダーの 0x12A は一度だけで、名前と一覧はいつも 0。
    #[test]
    fn documents_report_the_error_once(asks in prop::collection::vec((0usize..3, 0usize..17), 0..20)) {
        let mut documents = false;
        let mut seen = 0_u32;
        for (subject, art) in asks {
            let subject = [Subject::List, Subject::Items, Subject::Name][subject];
            let art = Art::at(art).unwrap();
            match error_after(subject, art, &mut documents) {
                Some(After::Success) => prop_assert!(subject != Subject::Items),
                Some(After::TooManyPosts) => { prop_assert!(subject == Subject::Items && art == Art::Documents); seen = seen.saturating_add(1); }
                None => prop_assert_eq!(subject, Subject::Items),
            }
        }
        prop_assert!(seen <= 1);
    }

    /// 書き込みは SHFILEINFOW の中で重ならず、番号を二番目の欄に書く。
    #[test]
    fn writes_stay_inside_the_structure(info in 0u32..0x8000_0000, index: u32) {
        let [(head, bytes), (name, first), (kind, second)] = writes(Va::new(info), index, Word::Narrow);
        let (head, name, kind) = (head.get(), name.get(), kind.get());
        prop_assert_eq!(&bytes[4..8], &index.to_le_bytes()[..]);
        prop_assert!(head == info && name == head.saturating_add(12) && kind == name.saturating_add(520));
        prop_assert_eq!((first.len(), second.len()), (2, 2));
        prop_assert!(kind.saturating_add(2) <= info.saturating_add(692));
    }
}

#[test]
fn items_name_their_art() {
    assert_eq!(art_of_items(&[]), None);
    assert_eq!(art_of_items(&[Kind::Computer]), Some(Art::Computer));
    assert_eq!(art_of_items(&[Kind::Network]), Some(Art::Network));
    assert_eq!(art_of_items(&[Kind::Whole]), Some(Art::Documents));
    assert_eq!(art_of_items(&[Kind::Computer, Kind::Drive]), Some(Art::Folder));
    assert_eq!(art_of_name(&wide("name."), 0x80), Art::File);
    assert_eq!(art_of_name(&wide(".txt"), 0x80), Art::Text);
}
