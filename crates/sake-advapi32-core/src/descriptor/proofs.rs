//! セキュリティ記述子の頭の読み書きと欄の証明 (`Head`・`marked`・`padded`)。ゲストのメモリの読み書きは guest/acls.c の縦断試験。

use super::{At, Head, Length, List, Principal};

/// どの 20 バイトでも、読んだ頭を書くと元のバイトに戻る。
#[kani::proof]
#[kani::unwind(21)]
fn descriptor_heads() {
    let bytes: [u8; 20] = kani::any();
    assert_eq!(Head::read(bytes).bytes(), bytes);
}

/// どの頭。
fn head() -> Head {
    Head { revision: kani::any(), extra: kani::any(), control: kani::any(), owner: kani::any(), group: kani::any(), sacl: kani::any(), dacl: kani::any() }
}

/// どの頭でも、一覧を置くと読み戻せて他の欄と旗を変えず、無くすと旗だけが消える。
#[kani::proof]
#[kani::unwind(5)]
fn descriptor_fields() {
    let head = head();
    let at = At(kani::any());
    let acl: u32 = kani::any();
    let defaulted: bool = kani::any();
    let (list, other) = if kani::any() { (List::Dacl, List::Sacl) } else { (List::Sacl, List::Dacl) };
    let with = head.with_list(list, Some(acl), defaulted);
    let target = if acl == 0 || !head.relative() { acl } else { at.0.wrapping_add(acl) };
    assert_eq!(with.list(at, list), Some(target));
    assert_eq!(with.list_defaulted(list), defaulted);
    assert_eq!(with.list(at, other), head.list(at, other));
    assert_eq!(with.list_defaulted(other), head.list_defaulted(other));
    assert_eq!(with.relative(), head.relative());
    assert_eq!((with.owner, with.group), (head.owner, head.group));
    let without = head.with_list(list, None, defaulted);
    assert_eq!(without.list(at, list), None);
    assert_eq!(Head { control: head.control, ..without }, head);
}

/// どの頭でも、SID を置くと読み戻せて他の欄と旗を変えない。
#[kani::proof]
#[kani::unwind(5)]
fn descriptor_principals() {
    let head = head();
    let at = At(kani::any());
    let sid: u32 = kani::any();
    let defaulted: bool = kani::any();
    let (principal, other) = if kani::any() { (Principal::Owner, Principal::Group) } else { (Principal::Group, Principal::Owner) };
    let with = head.with_principal(principal, sid, defaulted);
    let target = if sid == 0 || !head.relative() { sid } else { at.0.wrapping_add(sid) };
    assert_eq!(with.principal(at, principal), target);
    assert_eq!(with.principal_defaulted(principal), defaulted);
    assert_eq!(with.principal(at, other), head.principal(at, other));
    assert_eq!(with.principal_defaulted(other), head.principal_defaulted(other));
    assert_eq!((with.sacl, with.dacl, with.relative()), (head.sacl, head.dacl, head.relative()));
}

/// どの大きさでも、長さは 4 の倍数に切り上げた分だけ増える。
#[kani::proof]
fn descriptor_lengths() {
    let size: u16 = kani::any();
    let Length(sum) = Length::HEAD.holding(u32::from(size));
    assert!(sum % 4 == 0 && sum >= 20 + u32::from(size) && sum < 24 + u32::from(size));
}
