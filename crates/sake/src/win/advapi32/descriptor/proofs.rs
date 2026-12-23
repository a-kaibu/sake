//! セキュリティ記述子の頭の読み書きと欄の証明 (`Head`・`marked`・`padded`)。ゲストのメモリの読み書きは guest/acls.c の縦断試験。

use super::{Head, List, SELF_RELATIVE, marked, padded};

/// どの 20 バイトでも、読んだ頭を書くと元のバイトに戻る。
#[kani::proof]
#[kani::unwind(21)]
fn descriptor_heads() {
    let bytes: [u8; 20] = kani::any();
    let head = Head::read(bytes);
    assert_eq!(head.bytes(), bytes);
    assert_eq!(List::Dacl.present() | List::Dacl.defaulted() | List::Sacl.present() | List::Sacl.defaulted(), 0x3C);
}

/// どの頭でも、一覧を置くと読み戻せて他の欄と旗を変えず、無くすと旗だけが消える。
#[kani::proof]
#[kani::unwind(5)]
fn descriptor_fields() {
    let head = Head { revision: kani::any(), extra: kani::any(), control: kani::any(), owner: kani::any(), group: kani::any(), sacl: kani::any(), dacl: kani::any() };
    let at: u32 = kani::any();
    let acl: u32 = kani::any();
    let defaulted: bool = kani::any();
    let (list, other) = if kani::any() { (List::Dacl, List::Sacl) } else { (List::Sacl, List::Dacl) };
    let relative = head.control & SELF_RELATIVE != 0;
    assert_eq!(head.target(at, 0), 0);
    assert!(acl == 0 || head.target(at, acl) == if relative { at.wrapping_add(acl) } else { acl });
    let with = head.with_list(list, Some(acl), defaulted);
    assert_eq!(with.list(at, list), Some(head.target(at, acl)));
    assert_eq!(with.control & list.defaulted() != 0, defaulted);
    assert_eq!(with.list(at, other), head.list(at, other));
    let changed = list.present() | list.defaulted();
    assert_eq!(with.control & !changed, head.control & !changed);
    assert_eq!((with.owner, with.group), (head.owner, head.group));
    let without = head.with_list(list, None, defaulted);
    assert_eq!(without, Head { control: head.control & !list.present(), ..head });
    let bit: u16 = kani::any();
    assert_eq!(marked(head.control, bit, defaulted) & bit, if defaulted { bit } else { 0 });
    let size: u16 = kani::any();
    let sum = padded(20, u32::from(size));
    assert!(sum % 4 == 0 && sum >= 20 + u32::from(size) && sum < 24 + u32::from(size));
}
