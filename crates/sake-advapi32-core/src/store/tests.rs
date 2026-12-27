//! 資格情報の置き場の性質。

use proptest::prelude::*;

use super::{Draft, Kind, Named, Persist, Refusal, Store, WILDCARD_MATCH};

/// 旗の無い問い。
fn named(target: &[u16], kind: u32) -> Named<'_> {
    Named { target: Some(target), kind, flags: 0 }
}

/// UTF-16 の単位の並び。
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// 名前 `target` の、種類 `kind` の書く資格情報。
fn draft(target: &str, kind: u32, user: &str) -> Draft {
    Draft { kind, persist: 1, target: Some(wide(target)), user: Some(wide(user)), ..Draft::default() }
}

/// 汎用の名前。
fn name() -> impl Strategy<Value = String> {
    "[a-z]{1,8}(:[a-z0-9]{1,4})?"
}

proptest! {
    /// 書いた資格情報は、大文字と小文字を変えた名前で同じ中身が読める。
    #[test]
    fn every_written_credential_reads_back(target in name(), blob in proptest::collection::vec(any::<u8>(), 0..64), persist in 1_u32..=3, now in any::<u64>()) {
        let mut store = Store::default();
        let written = Draft { persist, blob: blob.clone(), ..draft(&target, 1, "someone") };
        prop_assert_eq!(store.write(written, 0, now), Ok(()));
        let found = store.read(named(&wide(&target.to_ascii_uppercase()), 1)).map(|found| found.stored.clone());
        let found = found.map(|stored| (stored.kind, Some(stored.persist), stored.blob, stored.written, stored.target));
        prop_assert_eq!(found, Ok((Kind::Generic, Persist::from_number(persist), blob, now, wide(&target))));
    }

    /// 旗 1 の書き込みは前の blob を残し、前の無いときは断る。
    #[test]
    fn preserving_keeps_the_blob(target in name(), blob in proptest::collection::vec(any::<u8>(), 1..32)) {
        let mut store = Store::default();
        prop_assert_eq!(store.write(draft(&target, 1, "a"), 1, 1), Err(Refusal::NotFound));
        prop_assert_eq!(store.write(Draft { blob: blob.clone(), ..draft(&target, 1, "a") }, 0, 2), Ok(()));
        prop_assert_eq!(store.write(draft(&target, 1, "b"), 1, 3), Ok(()));
        let kept = store.read(named(&wide(&target), 1)).map(|found| (found.stored.blob.clone(), found.stored.user.clone()));
        prop_assert_eq!(kept, Ok((blob, Some(wide("b")))));
    }

    /// 断る書き込みは置き場を変えない。
    #[test]
    fn a_refused_write_changes_nothing(target in name(), kind in 0_u32..9, persist in 0_u32..5, flags in 0_u32..4, size in 0_usize..2600) {
        let mut store = Store::default();
        prop_assert_eq!(store.write(draft(&target, 1, "a"), 0, 1), Ok(()));
        let before = store.clone();
        let written = Draft { persist, blob: vec![0; size], ..draft(&target, kind, "domain\\name") };
        if store.write(written, flags, 2).is_err() {
            prop_assert_eq!(store, before);
        }
    }

    /// 消した資格情報は読めず、他の資格情報は残る。
    #[test]
    fn a_deleted_credential_is_gone(first in name(), second in name()) {
        prop_assume!(first != second);
        let mut store = Store::default();
        prop_assert_eq!(store.write(draft(&first, 1, "a"), 0, 1), Ok(()));
        prop_assert_eq!(store.write(draft(&second, 1, "b"), 0, 2), Ok(()));
        prop_assert_eq!(store.delete(named(&wide(&first), 1)), Ok(()));
        prop_assert_eq!(store.delete(named(&wide(&first), 1)), Err(Refusal::NotFound));
        prop_assert!(store.read(named(&wide(&second), 1)).is_ok());
    }

    /// 並べるのは絞り込みに合うものだけで、合うものを全て含む。
    #[test]
    fn enumeration_follows_the_filter(names in proptest::collection::btree_set("[ab]{1,4}", 1..8), prefix in "[ab]{0,3}") {
        let mut store = Store::default();
        for name in &names {
            prop_assert_eq!(store.write(draft(name, 1, "a"), 0, 1), Ok(()));
        }
        let filter = wide(&format!("{prefix}*"));
        let listed = store.enumerate(Some(&filter), 0).map(|found| found.len());
        let fitting = names.iter().filter(|name| name.starts_with(&prefix)).count();
        prop_assert_eq!(listed, if fitting == 0 { Err(Refusal::NotFound) } else { Ok(fitting) });
    }

    /// 残る資格情報は、書いた順によらず LOCAL_MACHINE が ENTERPRISE より先に並ぶ。
    #[test]
    fn local_credentials_are_listed_before_roaming_ones(persists in proptest::collection::vec(1_u32..=3, 1..8)) {
        let mut store = Store::default();
        for (at, persist) in persists.iter().enumerate() {
            prop_assert_eq!(store.write(Draft { persist: *persist, ..draft(&format!("n{at}"), 1, "a") }, 0, 1), Ok(()));
        }
        let listed = store.enumerate(None, 0).map(|found| found.iter().map(|found| found.stored.persist).collect::<Vec<_>>());
        let mut wanted: Vec<Persist> = persists.iter().filter_map(|persist| Persist::from_number(*persist)).collect();
        wanted.sort_by_key(|persist| [Persist::Session, Persist::LocalMachine, Persist::Enterprise].iter().position(|order| order == persist));
        prop_assert_eq!(listed, Ok(wanted));
    }

    /// domain の名前の問いは、同じ名前、最初の `.` の前、`*.` の形、`*Session` の順に選ぶ。
    #[test]
    fn domain_reads_prefer_the_closest_name(host in "[a-z]{1,6}", zone in "[a-z]{1,6}") {
        let asked = format!("{host}.{zone}.test");
        let forms = [asked.clone(), host.clone(), format!("*.{zone}.test"), "*Session".to_owned()];
        let mut store = Store::default();
        for form in &forms {
            prop_assert_eq!(store.write(draft(form, 2, "domain\\name"), 0, 1), Ok(()));
        }
        for (index, form) in forms.iter().enumerate() {
            let found = store.domain(Some(&wide(&asked)), 0).map(|found| found.iter().map(|one| (one.stored.target.clone(), one.flags)).collect::<Vec<_>>());
            let flags = if index >= 2 { WILDCARD_MATCH } else { 0 };
            prop_assert_eq!(found, Ok(vec![(wide(form), flags)]));
            prop_assert_eq!(store.delete(named(&wide(form), 2)), Ok(()));
        }
        prop_assert_eq!(store.domain(Some(&wide(&asked)), 0).map(|found| found.len()), Err(Refusal::NotFound));
    }

    /// domain の対象の名前は、`*` を全体か先頭の `*.` か `*Session` にだけ持つ。
    #[test]
    fn domain_names_hold_their_shape(head in "[a-z]{1,5}", tail in "[a-z]{1,5}") {
        let mut store = Store::default();
        for good in ["*".to_owned(), "*Session".to_owned(), format!("*.{head}"), format!("{head}\\{tail}")] {
            prop_assert_eq!(store.write(draft(&good, 2, "a"), 0, 1), Ok(()));
        }
        for bad in [format!("{head}*"), format!("*{head}"), format!("{head}.*"), format!("{head}:{tail}"), format!("\\{head}"), format!("{head}\\")] {
            prop_assert_eq!(store.write(draft(&bad, 2, "a"), 0, 1), Err(Refusal::Parameter));
        }
    }

    /// domain のパスワードの利用者の名前は、区切りの両側が要る。
    #[test]
    fn user_names_need_both_sides(left in "[a-z]{1,5}", right in "[a-z]{1,5}") {
        let mut store = Store::default();
        for good in [left.clone(), format!("{left}\\{right}"), format!("{left}@{right}")] {
            prop_assert_eq!(store.write(draft("host", 2, &good), 0, 1), Ok(()));
        }
        for bad in [String::new(), " ".to_owned(), format!("{left}\\"), format!("\\{right}"), format!("{left}@"), format!("@{right}"), format!("{left}\\{right}\\{left}")] {
            prop_assert_eq!(store.write(draft("host", 2, &bad), 0, 1), Err(Refusal::UserName));
        }
    }

    /// domain のパスワードの blob は読み出しで返さず、他の種類は返す。
    #[test]
    fn domain_passwords_are_not_returned(kind in 1_u32..=2) {
        let mut store = Store::default();
        prop_assert_eq!(store.write(Draft { blob: vec![1, 2], ..draft("host", kind, "name") }, 0, 1), Ok(()));
        let returned = store.read(named(&wide("host"), kind)).map(|found| found.stored.returned_blob().to_vec());
        prop_assert_eq!(returned, Ok(if kind == 2 { vec![] } else { vec![1, 2] }));
    }

    /// 全部を並べるときの名前は種類の前置きと対象の名前。
    #[test]
    fn listed_names_carry_the_namespace(target in name()) {
        let mut store = Store::default();
        prop_assert_eq!(store.write(draft(&target, 1, "a"), 0, 1), Ok(()));
        let listed = store.enumerate(None, 1).map(|found| found.iter().map(|one| one.stored.listed_name(true)).collect::<Vec<_>>());
        prop_assert_eq!(listed, Ok(vec![wide(&format!("LegacyGeneric:target={target}"))]));
    }

    /// 汎用と domain の見えるパスワードは同じ名前を置き換え合い、他の種類の組はそれぞれ残る。
    #[test]
    fn kinds_share_a_slot_only_for_visible_passwords(first in 1_u32..=5, second in 1_u32..=5, target in "[a-z]{1,6}") {
        prop_assume!(first != second);
        let mut store = Store::default();
        let user = "@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        prop_assert_eq!(store.write(draft(&target, first, user), 0, 1), Ok(()));
        prop_assert_eq!(store.write(draft(&target, second, user), 0, 2), Ok(()));
        let shared = first.min(second) == 1 && first.max(second) == 4;
        prop_assert_eq!(store.enumerate(None, 0).map(|found| found.len()), Ok(if shared { 1 } else { 2 }));
        prop_assert_eq!(store.read(named(&wide(&target), first)).map(|_| ()), if shared { Err(Refusal::NotFound) } else { Ok(()) });
    }

    /// domain の証明書は PIN を受けず、何も変えない。
    #[test]
    fn a_certificate_pin_needs_a_card(half in 1_usize..8) {
        let mut store = Store::default();
        let written = Draft { blob: vec![0; half.saturating_mul(2)], ..draft("host", 3, "@@BAAAAAAAAAAAAAAAAAAAAAAAAAAA") };
        prop_assert_eq!(store.write(written, 0, 1), Err(Refusal::NoCertificate));
        prop_assert_eq!(store, Store::default());
    }

    /// 名前の部分は 63 単位まで、使えない字を持たない。
    #[test]
    fn labels_and_marks_are_checked(head in "[a-z]{1,5}", mark in "[\"*+,/:;<=>?|]", over in 64_usize..80) {
        let mut store = Store::default();
        let long = "h".repeat(over);
        for bad in [long.clone(), format!("{head}{mark}x"), format!("{head} x")] {
            prop_assert_eq!(store.write(draft(&bad, 2, "a"), 0, 1), Err(Refusal::Parameter));
        }
        for bad in [format!("{head}{mark}x"), format!("{long}\\x"), format!("x@{long}"), format!("x@{head} y")] {
            prop_assert_eq!(store.write(draft("host", 2, &bad), 0, 1), Err(Refusal::UserName));
        }
        prop_assert_eq!(store.domain(Some(&wide(&format!(".{head}"))), 0).map(|found| found.len()), Err(Refusal::Parameter));
    }

    /// 置く利用者の名前は、分野の末尾の点だけを除く。
    #[test]
    fn stored_users_lose_the_domain_dot(left in "[a-z]{1,5}", right in "[a-z]{1,5}") {
        let mut store = Store::default();
        let cases = [
            (format!("{left}.\\{right}."), format!("{left}\\{right}.")),
            (format!("{left}@{right}."), format!("{left}@{right}")),
            (format!("{left}."), format!("{left}.")),
        ];
        for (written, stored) in cases {
            prop_assert_eq!(store.write(draft("host", 2, &written), 0, 1), Ok(()));
            prop_assert_eq!(store.read(named(&wide("host"), 2)).map(|found| found.stored.user.clone()), Ok(Some(wide(&stored))));
        }
    }
}
