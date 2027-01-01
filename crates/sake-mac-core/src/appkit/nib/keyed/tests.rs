//! 正解は本物の `ibtool` の記録: 同じ `.xib` を macOS 10.9 向け (`*.keyed.txt`) と今の向け (`*.nib.txt`) に建てた中身
//! (komodaru/kikizake の `mac/objc/golden`)。

use proptest::prelude::*;
use sake_nib::{Archive, Interface, Reference, Value};

use super::{archive, read};
use crate::plist;

#[path = "../../../../../sake-nib/src/tests/writing.rs"]
mod writing;

#[path = "../../../../../sake-nib/src/tests/record.rs"]
mod record;

mod text;

/// 番号の振り方はどちらの形でも自由なので、現れた順に振り直した画面の書き表し。
fn shown(archive: &Archive) -> String {
    let debug = format!("{:?}", Interface::read(archive).expect("interface"));
    let mut seen: Vec<&str> = Vec::new();
    let mut out = String::new();
    let mut parts = debug.split("Reference(");
    out.push_str(parts.next().expect("head"));
    for part in parts {
        let (number, tail) = part.split_once(')').expect("number");
        let at = seen.iter().position(|held| *held == number).unwrap_or_else(|| {
            seen.push(number);
            seen.len().saturating_sub(1)
        });
        out.push_str(&format!("Reference({at}){tail}"));
    }
    out
}

const RECORDS: [(&str, &str); 2] = [
    (include_str!("../../../../../sake-nib/testdata/appkit-nib.keyed.txt"), include_str!("../../../../../sake-nib/testdata/appkit-nib.nib.txt")),
    (include_str!("../../../../../sake-nib/testdata/appkit-appmain.keyed.txt"), include_str!("../../../../../sake-nib/testdata/appkit-appmain.nib.txt")),
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    #[test]
    fn both_forms_of_a_nib_hold_the_same_screen(which in 0..RECORDS.len()) {
        let (keyed, plain) = RECORDS[which];
        let keyed = archive(&text::list(keyed)).expect("keyed");
        let plain = read(&record::read(plain).bytes()).expect("NIBArchive");
        // (macOS 10.9 向けの形はチェックボックスの絵を持たず、本物の macOS 26 も絵の無いボタンとして読む:
        // `appkit-nib.keyed.stdout` の `image - alternate -`)
        prop_assert_eq!(shown(&keyed), shown(&plain).replace("style: Check", "style: Push"));
    }

    #[test]
    fn a_list_that_is_not_a_keyed_archive_is_refused(bytes in proptest::collection::vec(any::<u8>(), 0..64), number in any::<i64>()) {
        prop_assert!(archive(&plist::Value::Integer(number)).is_none());
        let mut list = b"bplist00".to_vec();
        list.extend(bytes);
        prop_assert!(read(&list).is_none());
    }
}
