//! ITEMIDLIST の項目 (`kind_of`・`append_item`) の性質。Windows 実機との照合は guest/shfolder.c の縦断試験。

use super::{Kind, append_item, kind_of};

/// 種類のバイトは 1 から 6 だけを受け、印の無い項目は道筋を変えずに拒み、道筋の無い項目は何も足さない。
#[kani::proof]
#[kani::unwind(5)]
fn shell_item_kinds() {
    let byte: u8 = kani::any();
    assert_eq!(kind_of(byte).is_some(), (1..=6).contains(&byte));
    if let Some(kind) = kind_of(byte) {
        assert_eq!(kind.byte(), byte);
    }
    let item: [u8; 3] = kani::any();
    let mut path = Vec::new();
    let answer = append_item(&mut path, &item);
    if item[0] != b's' || item[1] != b'k' || kind_of(item[2]).is_none() {
        assert!(answer.is_none() && path.is_empty());
    } else {
        assert!(answer.is_some());
        assert_eq!(path.is_empty(), matches!(kind_of(item[2]), Some(Kind::Whole | Kind::Computer | Kind::Name | Kind::Network | Kind::Virtual)));
    }
}
